//! Book routes: listing, import, detail, file and cover download, deletion.

use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio_util::io::ReaderStream;

use crate::books::{book_path, cover_path, import, repo};
use crate::db::change_log::{Change, Op};
use crate::db::write;
use crate::error::{AppError, Result};
use crate::state::AppState;

fn progress_router() -> Router<AppState> {
    crate::routes::progress::router()
}

/// Book routes without their `/api/books` prefix.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list).post(create))
        .route("/{id}", get(detail).patch(update).delete(remove))
        .route("/{id}/file", get(file))
        .route("/{id}/cover", get(cover))
        .route("/{id}/passages", get(crate::routes::passages::list))
        .route(
            "/{id}/passages/{passage_id}",
            get(crate::routes::passages::get),
        )
        .nest("/{id}/progress", progress_router())
}

#[derive(Debug, Deserialize)]
struct CreateParams {
    /// Title to use when the EPUB has none.
    filename: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ListParams {
    /// Ordering: recent, title, author or added.
    sort: Option<String>,
    /// Reading status to keep.
    status: Option<String>,
    /// Collection to keep.
    collection: Option<String>,
    /// Text to match against the title and authors.
    q: Option<String>,
}

/// List books, filtered and ordered.
async fn list(
    State(state): State<AppState>,
    Query(params): Query<ListParams>,
) -> Result<Json<serde_json::Value>> {
    let conn = state.db.conn()?;
    let books = repo::list(
        &conn,
        &repo::ListQuery {
            sort: params.sort,
            status: params.status,
            collection: params.collection,
            q: params.q,
        },
    )?;
    Ok(Json(serde_json::json!({ "books": books })))
}

/// Change a book's status, title or reader overrides.
async fn update(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(patch): Json<repo::BookPatch>,
) -> Result<Response> {
    let conn = state.db.conn()?;
    let now = crate::state::now_ms();
    let outcome = write::write(&conn, |tx| {
        let outcome = repo::update(tx, &id, &patch)?;
        let changes = if matches!(outcome, Some(repo::Outcome::Saved(_))) {
            vec![Change::new("book", &id, Op::Update, now)]
        } else {
            Vec::new()
        };
        Ok((outcome, changes))
    })?;
    match outcome {
        Some(repo::Outcome::Saved(book)) => Ok(Json(book).into_response()),
        Some(repo::Outcome::Stale(current)) => Ok((
            StatusCode::CONFLICT,
            Json(serde_json::json!({
                "error": { "code": "stale_write", "message": "a newer version was already saved" },
                "book": current,
            })),
        )
            .into_response()),
        None => Err(AppError::not_found("book not found")),
    }
}

/// Import an EPUB from the request body.
async fn create(
    State(state): State<AppState>,
    Query(params): Query<CreateParams>,
    body: Body,
) -> Result<Response> {
    let fallback = params
        .filename
        .as_deref()
        .and_then(|name| name.rsplit('/').next())
        .map(|name| name.trim_end_matches(".epub").to_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "Untitled".to_owned());

    let imported = import::import(&state, body, fallback).await?;
    let status = if imported.created {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((status, Json(imported.book)).into_response())
}

/// Fetch one book with its detail fields.
async fn detail(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<repo::BookDetail>> {
    let conn = state.db.conn()?;
    let book = repo::get(&conn, &id)?;
    book.map(Json)
        .ok_or_else(|| AppError::not_found("book not found"))
}

/// Stream the stored EPUB, honouring `If-None-Match` and a single byte range.
async fn file(
    State(state): State<AppState>,
    Path(id): Path<String>,
    request_headers: HeaderMap,
) -> Result<Response> {
    let conn = state.db.conn()?;
    let book = repo::get(&conn, &id)?.ok_or_else(|| AppError::not_found("book not found"))?;
    drop(conn);

    let path = book_path(&state.config.data_dir, &book.file_hash);
    let mut file = tokio::fs::File::open(&path)
        .await
        .map_err(|_| AppError::not_found("book file is missing"))?;
    let size = u64::try_from(book.file_size).unwrap_or(0);
    let etag = format!("\"{}\"", book.file_hash);
    let etag = HeaderValue::from_str(&etag).unwrap_or(HeaderValue::from_static("\"0\""));

    if matches_etag(&request_headers, &etag) {
        return Ok((
            StatusCode::NOT_MODIFIED,
            [
                (header::ETAG, etag),
                (header::ACCEPT_RANGES, HeaderValue::from_static("bytes")),
                (
                    header::CACHE_CONTROL,
                    HeaderValue::from_static("private, max-age=31536000, immutable"),
                ),
            ],
        )
            .into_response());
    }

    let range = request_headers
        .get(header::RANGE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| parse_range(value, size));

    match range {
        Some(Err(())) => Ok((
            StatusCode::RANGE_NOT_SATISFIABLE,
            [(
                header::CONTENT_RANGE,
                HeaderValue::from_str(&format!("bytes */{size}"))
                    .unwrap_or(HeaderValue::from_static("bytes */0")),
            )],
        )
            .into_response()),
        Some(Ok((start, end))) => {
            file.seek(std::io::SeekFrom::Start(start))
                .await
                .map_err(AppError::Io)?;
            let length = end - start + 1;
            let stream = ReaderStream::new(file.take(length));
            Ok((
                StatusCode::PARTIAL_CONTENT,
                [
                    (
                        header::CONTENT_TYPE,
                        HeaderValue::from_static("application/epub+zip"),
                    ),
                    (
                        header::CONTENT_LENGTH,
                        HeaderValue::from_str(&length.to_string())
                            .unwrap_or(HeaderValue::from_static("0")),
                    ),
                    (
                        header::CONTENT_RANGE,
                        HeaderValue::from_str(&format!("bytes {start}-{end}/{size}"))
                            .unwrap_or(HeaderValue::from_static("bytes */0")),
                    ),
                    (header::ACCEPT_RANGES, HeaderValue::from_static("bytes")),
                    (header::ETAG, etag),
                    (
                        header::CACHE_CONTROL,
                        HeaderValue::from_static("private, max-age=31536000, immutable"),
                    ),
                ],
                Body::from_stream(stream),
            )
                .into_response())
        }
        None => {
            let stream = ReaderStream::new(file);
            Ok((
                [
                    (
                        header::CONTENT_TYPE,
                        HeaderValue::from_static("application/epub+zip"),
                    ),
                    (
                        header::CONTENT_LENGTH,
                        HeaderValue::from_str(&size.to_string())
                            .unwrap_or(HeaderValue::from_static("0")),
                    ),
                    (header::ACCEPT_RANGES, HeaderValue::from_static("bytes")),
                    (header::ETAG, etag),
                    (
                        header::CACHE_CONTROL,
                        HeaderValue::from_static("private, max-age=31536000, immutable"),
                    ),
                ],
                Body::from_stream(stream),
            )
                .into_response())
        }
    }
}

/// Whether an `If-None-Match` header names this entity.
fn matches_etag(headers: &HeaderMap, etag: &HeaderValue) -> bool {
    let Some(value) = headers.get(header::IF_NONE_MATCH) else {
        return false;
    };
    let Ok(value) = value.to_str() else {
        return false;
    };
    value.split(',').any(|candidate| {
        let candidate = candidate.trim();
        candidate == "*" || candidate == etag.to_str().unwrap_or_default()
    })
}

/// Parse one `Range: bytes=...` value.
///
/// Returns `Some(Ok(range))` for a satisfiable range, `Some(Err(()))` for a
/// well-formed range outside the file, and `None` when the header is absent or
/// malformed, in which case the whole file is sent.
fn parse_range(value: &str, size: u64) -> Option<std::result::Result<(u64, u64), ()>> {
    let spec = value.trim().strip_prefix("bytes=")?;
    if spec.contains(',') || size == 0 {
        return None;
    }
    let (start, end) = spec.split_once('-')?;
    let (start, end) = match (start.trim(), end.trim()) {
        ("", "") => return None,
        ("", suffix) => {
            let suffix: u64 = suffix.parse().ok()?;
            if suffix == 0 {
                return Some(Err(()));
            }
            (size.saturating_sub(suffix), size - 1)
        }
        (start, "") => (start.parse().ok()?, size - 1),
        (start, end) => (start.parse().ok()?, end.parse().ok()?),
    };
    if start >= size || start > end {
        return Some(Err(()));
    }
    Some(Ok((start, end.min(size - 1))))
}

/// Serve the stored cover image.
async fn cover(State(state): State<AppState>, Path(id): Path<String>) -> Result<Response> {
    let conn = state.db.conn()?;
    let book = repo::get(&conn, &id)?.ok_or_else(|| AppError::not_found("book not found"))?;
    drop(conn);

    let ext = book
        .summary
        .cover_ext
        .ok_or_else(|| AppError::not_found("book has no cover"))?;
    let path = cover_path(&state.config.data_dir, &book.file_hash, &ext);
    let bytes = tokio::fs::read(&path)
        .await
        .map_err(|_| AppError::not_found("cover file is missing"))?;
    let etag = HeaderValue::from_str(&format!("\"{}-cover\"", book.file_hash))
        .unwrap_or(HeaderValue::from_static("\"0\""));

    Ok((
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static(media_type_for(&ext)),
            ),
            (header::ETAG, etag),
            (
                header::CACHE_CONTROL,
                HeaderValue::from_static("private, max-age=31536000, immutable"),
            ),
        ],
        bytes,
    )
        .into_response())
}

fn media_type_for(ext: &str) -> &'static str {
    match ext {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        _ => "application/octet-stream",
    }
}

/// Soft-delete a book.
async fn remove(State(state): State<AppState>, Path(id): Path<String>) -> Result<StatusCode> {
    let conn = state.db.conn()?;
    let now = crate::state::now_ms();
    let removed = write::write(&conn, |tx| {
        let removed = repo::soft_delete(tx, &id)?;
        let changes = if removed {
            vec![Change::new("book", &id, Op::Delete, now)]
        } else {
            Vec::new()
        };
        Ok((removed, changes))
    })?;
    if removed {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(AppError::not_found("book not found"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_byte_ranges() {
        assert_eq!(parse_range("bytes=0-9", 100), Some(Ok((0, 9))));
        assert_eq!(parse_range("bytes=90-", 100), Some(Ok((90, 99))));
        assert_eq!(parse_range("bytes=-10", 100), Some(Ok((90, 99))));
        assert_eq!(parse_range("bytes=95-200", 100), Some(Ok((95, 99))));
        assert_eq!(parse_range("bytes=100-", 100), Some(Err(())));
        assert_eq!(parse_range("bytes=5-4", 100), Some(Err(())));
        assert_eq!(parse_range("bytes=-0", 100), Some(Err(())));
    }

    #[test]
    fn ignores_malformed_or_multiple_ranges() {
        assert_eq!(parse_range("items=0-9", 100), None);
        assert_eq!(parse_range("bytes=0-1,4-5", 100), None);
        assert_eq!(parse_range("bytes=a-b", 100), None);
        assert_eq!(parse_range("bytes=", 100), None);
        assert_eq!(parse_range("bytes=0-9", 0), None);
    }

    #[test]
    fn matches_etags() {
        let mut headers = HeaderMap::new();
        let etag = HeaderValue::from_static("\"abc\"");
        assert!(!matches_etag(&headers, &etag));
        headers.insert(header::IF_NONE_MATCH, HeaderValue::from_static("\"abc\""));
        assert!(matches_etag(&headers, &etag));
        headers.insert(
            header::IF_NONE_MATCH,
            HeaderValue::from_static("\"other\", \"abc\""),
        );
        assert!(matches_etag(&headers, &etag));
        headers.insert(header::IF_NONE_MATCH, HeaderValue::from_static("*"));
        assert!(matches_etag(&headers, &etag));
        headers.insert(header::IF_NONE_MATCH, HeaderValue::from_static("\"other\""));
        assert!(!matches_etag(&headers, &etag));
    }
}
