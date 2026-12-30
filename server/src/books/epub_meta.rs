//! Extract book metadata, cover, and table of contents with `rbook`.

use std::path::Path;

use rbook::Epub;

use crate::error::{AppError, Result};

/// One entry in the book's table of contents.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TocItem {
    /// Label shown to the reader.
    pub label: String,
    /// Target href inside the book.
    pub href: Option<String>,
    /// Nesting depth, starting at 0.
    pub depth: usize,
}

/// Metadata extracted from an EPUB at import time.
#[derive(Debug)]
pub struct ParsedBook {
    /// Book title, falling back to the file name.
    pub title: String,
    /// Author names in document order.
    pub authors: Vec<String>,
    /// Primary language tag.
    pub language: Option<String>,
    /// Publisher name.
    pub publisher: Option<String>,
    /// Description text.
    pub description: Option<String>,
    /// Publication date as written in the book.
    pub published_at: Option<String>,
    /// Cover image bytes and media type.
    pub cover: Option<(Vec<u8>, String)>,
    /// Table of contents, flattened in reading order.
    pub toc: Vec<TocItem>,
    /// Number of spine items.
    pub sections: usize,
}

/// Parse an EPUB file on disk.
///
/// # Errors
///
/// Returns a `400` error when the file is not a readable EPUB.
pub fn parse(path: &Path, fallback_title: &str) -> Result<ParsedBook> {
    let epub = Epub::open(path).map_err(|error| {
        AppError::bad_request("invalid_epub", format!("cannot read EPUB: {error}"))
    })?;
    let metadata = epub.metadata();

    let title = metadata
        .title()
        .map(|value| value.value().trim().to_owned())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| fallback_title.to_owned());

    let authors = metadata
        .creators()
        .map(|creator| creator.value().trim().to_owned())
        .filter(|value| !value.is_empty())
        .collect();

    let language = metadata
        .language()
        .map(|value| value.value().trim().to_owned())
        .filter(|value| !value.is_empty());

    let publisher = metadata
        .publishers()
        .next()
        .map(|value| value.value().trim().to_owned())
        .filter(|value| !value.is_empty());

    let description = metadata
        .description()
        .map(|value| value.value().trim().to_owned())
        .filter(|value| !value.is_empty());

    let published_at = metadata
        .published_entry()
        .map(|value| value.value().trim().to_owned())
        .filter(|value| !value.is_empty());

    let cover = epub
        .manifest()
        .cover_image()
        .and_then(|entry| {
            let media_type = entry.media_type().to_owned();
            entry.read_bytes().ok().map(|bytes| (bytes, media_type))
        })
        .filter(|(bytes, media_type)| {
            bytes.len() <= MAX_COVER_BYTES && media_type.starts_with("image/")
        });

    let toc: Vec<TocItem> = epub
        .toc()
        .iter()
        .flat_map(|root| {
            root.flatten()
                .map(|entry| TocItem {
                    label: entry.label().trim().to_owned(),
                    href: entry.href().map(|href| href.decode().into_owned()),
                    depth: entry.depth(),
                })
                .collect::<Vec<_>>()
        })
        .collect();

    Ok(ParsedBook {
        title,
        authors,
        language,
        publisher,
        description,
        published_at,
        cover,
        toc,
        sections: epub.spine().len(),
    })
}

/// Covers larger than this are skipped instead of stored.
const MAX_COVER_BYTES: usize = 8 * 1024 * 1024;

/// File extension for an image media type, or `None` when unsupported.
#[must_use]
pub fn cover_extension(media_type: &str) -> Option<&'static str> {
    match media_type {
        "image/jpeg" | "image/jpg" => Some("jpg"),
        "image/png" => Some("png"),
        "image/webp" => Some("webp"),
        "image/gif" => Some("gif"),
        "image/svg+xml" => Some("svg"),
        _ => None,
    }
}
