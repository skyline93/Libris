//! Import pipeline: stream an upload to disk, hash it, parse it, store it.

use std::path::{Path, PathBuf};

use axum::body::Bytes;
use futures_util::StreamExt;
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;

use crate::books::epub_text::SectionText;
use crate::books::{book_path, cover_path, epub_meta, epub_text, indexer, repo};
use crate::config::Config;
use crate::db::change_log::{Change, Op};
use crate::db::write;
use crate::error::{AppError, Result};

use crate::state::AppState;

/// Result of an import request.
#[derive(Debug)]
pub struct Imported {
    /// Stored book summary.
    pub book: repo::BookSummary,
    /// Whether the book was newly imported (`false` when already present).
    pub created: bool,
}

/// Import an EPUB from a request body.
///
/// The body is streamed to a temporary file while it is hashed, so the file
/// never has to fit in memory. Importing the same content twice returns the
/// existing book instead of storing a second copy.
///
/// # Errors
///
/// Returns a `413` when the body exceeds the configured limit, a `415` when the
/// content is not an EPUB, or an internal error when storage fails.
pub async fn import(
    state: &AppState,
    body: axum::body::Body,
    fallback_title: String,
) -> Result<Imported> {
    let config = &state.config;
    let tmp_dir = config.data_dir.join("tmp");
    tokio::fs::create_dir_all(&tmp_dir).await?;
    let tmp_path = tmp_dir.join(format!("{}.part", uuid::Uuid::now_v7()));

    let (hash, size) = write_and_hash(body, &tmp_path, config).await?;

    let sniff = sniff_epub(&tmp_path).await;
    if let Err(error) = sniff {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(error);
    }

    let conn = state.db.conn()?;
    if let Some(existing) = repo::find_by_hash(&conn, &hash)? {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Ok(Imported {
            book: existing,
            created: false,
        });
    }

    let path = book_path(&config.data_dir, &hash);
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    tokio::fs::rename(&tmp_path, &path).await?;

    let (parsed, cover_file, sections) =
        parse_in_background(&path, &fallback_title, &config.data_dir, &hash).await?;
    let cover_ext = parsed
        .cover
        .as_ref()
        .and_then(|(_, mime)| epub_meta::cover_extension(mime));

    let new_book = repo::NewBook {
        file_hash: &hash,
        file_size: i64::try_from(size).unwrap_or(i64::MAX),
        title: &parsed.title,
        authors: &parsed.authors,
        language: parsed.language.as_deref(),
        publisher: parsed.publisher.as_deref(),
        description: parsed.description.as_deref(),
        published_at: parsed.published_at.as_deref(),
        toc: &parsed.toc,
        cover_ext,
        section_count: i64::try_from(parsed.sections).unwrap_or(i64::MAX),
    };

    // The book row and its search index land together or not at all.
    let stored = write::write(&conn, |tx| {
        let book = repo::insert(tx, &new_book)?;
        indexer::index_book(tx, &book.id, &sections)?;
        repo::mark_indexed(tx, &book.id)?;
        let change = Change::new("book", &book.id, Op::Create, book.updated_at);
        Ok((book, vec![change]))
    });

    match stored {
        Ok(book) => {
            tracing::info!(hash, title = %parsed.title, size, "imported book");
            Ok(Imported {
                book,
                created: true,
            })
        }
        Err(error) => {
            let _ = tokio::fs::remove_file(&path).await;
            if let Some(cover) = cover_file {
                let _ = tokio::fs::remove_file(cover).await;
            }
            Err(error)
        }
    }
}

/// Import an EPUB that is already in memory.
///
/// # Errors
///
/// Returns the same errors as [`import`].
pub async fn import_bytes(
    state: &AppState,
    bytes: Vec<u8>,
    fallback_title: String,
) -> Result<Imported> {
    import(state, axum::body::Body::from(bytes), fallback_title).await
}

async fn write_and_hash(
    body: axum::body::Body,
    path: &Path,
    config: &Config,
) -> Result<(String, u64)> {
    let limit = config.max_upload_mb.saturating_mul(1024 * 1024);
    let mut file = tokio::fs::File::create(path).await?;
    let mut hasher = Sha256::new();
    let mut size: u64 = 0;
    let mut stream = body.into_data_stream();

    while let Some(chunk) = stream.next().await {
        let chunk: Bytes =
            chunk.map_err(|error| AppError::bad_request("body_error", error.to_string()))?;
        size = size.saturating_add(chunk.len() as u64);
        if size > limit {
            let _ = tokio::fs::remove_file(path).await;
            return Err(AppError::payload_too_large(config.max_upload_mb));
        }
        hasher.update(&chunk);
        file.write_all(&chunk).await?;
    }

    file.flush().await?;
    drop(file);

    let digest = hasher.finalize();
    Ok((hex(&digest), size))
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut out, byte| {
            let _ = write!(out, "{byte:02x}");
            out
        })
}

async fn sniff_epub(path: &Path) -> Result<()> {
    let path = path.to_owned();
    tokio::task::spawn_blocking(move || {
        let file = std::fs::File::open(&path)?;
        let mut archive = zip::ZipArchive::new(file)
            .map_err(|_| AppError::unsupported_media_type("the file is not a ZIP archive"))?;
        let mut entry = archive
            .by_name("mimetype")
            .map_err(|_| AppError::unsupported_media_type("the EPUB has no mimetype entry"))?;
        let mut kind = String::new();
        std::io::Read::read_to_string(&mut entry, &mut kind)?;
        if kind.trim() == "application/epub+zip" {
            Ok(())
        } else {
            Err(AppError::unsupported_media_type("the file is not an EPUB"))
        }
    })
    .await
    .map_err(|error| AppError::Config(format!("sniff task failed: {error}")))?
}

type ParsedAndCover = (epub_meta::ParsedBook, Option<PathBuf>, Vec<SectionText>);

async fn parse_in_background(
    path: &Path,
    fallback_title: &str,
    data_dir: &Path,
    hash: &str,
) -> Result<ParsedAndCover> {
    let path = path.to_owned();
    let fallback_title = fallback_title.to_owned();
    let data_dir = data_dir.to_owned();
    let hash = hash.to_owned();

    tokio::task::spawn_blocking(move || {
        let parsed = epub_meta::parse(&path, &fallback_title)?;
        let sections = epub_text::sections(&path)?;
        let cover_file = match &parsed.cover {
            Some((bytes, mime)) => {
                let ext = epub_meta::cover_extension(mime).ok_or_else(|| {
                    AppError::bad_request(
                        "unsupported_cover",
                        format!("unsupported cover type {mime}"),
                    )
                })?;
                let target = cover_path(&data_dir, &hash, ext);
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(&target, bytes)?;
                Some(target)
            }
            None => None,
        };
        Ok((parsed, cover_file, sections))
    })
    .await
    .map_err(|error| AppError::Config(format!("parse task failed: {error}")))?
}
