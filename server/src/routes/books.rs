//! Book routes: listing, import, detail, file and cover download, deletion.

use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;
use tokio_util::io::ReaderStream;

use crate::books::{book_path, cover_path, import, repo};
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
    match repo::update(&conn, &id, &patch)? {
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

/// Stream the stored EPUB.
async fn file(State(state): State<AppState>, Path(id): Path<String>) -> Result<Response> {
    let conn = state.db.conn()?;
    let book = repo::get(&conn, &id)?.ok_or_else(|| AppError::not_found("book not found"))?;
    drop(conn);

    let path = book_path(&state.config.data_dir, &book.file_hash);
    let file = tokio::fs::File::open(&path)
        .await
        .map_err(|_| AppError::not_found("book file is missing"))?;
    let stream = ReaderStream::new(file);

    let headers = [
        (
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/epub+zip"),
        ),
        (
            header::CONTENT_LENGTH,
            HeaderValue::from_str(&book.file_size.to_string())
                .unwrap_or(HeaderValue::from_static("0")),
        ),
        (
            header::ETAG,
            HeaderValue::from_str(&format!("\"{}\"", book.file_hash))
                .unwrap_or(HeaderValue::from_static("\"0\"")),
        ),
        (
            header::CACHE_CONTROL,
            HeaderValue::from_static("private, max-age=31536000, immutable"),
        ),
    ];

    Ok((headers, Body::from_stream(stream)).into_response())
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
    if repo::soft_delete(&conn, &id)? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(AppError::not_found("book not found"))
    }
}
