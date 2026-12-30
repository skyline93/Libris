//! Annotation routes: list by book, upsert by id, soft delete, and export.

use axum::Json;
use axum::Router;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use serde::Deserialize;

use crate::books::annotations::{self, Annotation, Outcome};
use crate::books::export::{self, Format};
use crate::books::repo;
use crate::error::{AppError, Result};
use crate::state::AppState;

/// Annotation routes without their `/api` prefix.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/books/{id}/annotations", get(list))
        .route(
            "/annotations/{id}",
            axum::routing::put(upsert).delete(remove),
        )
        .route("/books/{id}/export", get(export))
}

async fn list(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>> {
    let conn = state.db.conn()?;
    let rows = annotations::list(&conn, &id)?;
    Ok(Json(serde_json::json!({ "annotations": rows })))
}

async fn upsert(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(mut annotation): Json<Annotation>,
) -> Result<Response> {
    if annotation.id != id {
        return Err(AppError::bad_request(
            "id_mismatch",
            "body id does not match the path",
        ));
    }
    annotation.id = id;

    let conn = state.db.conn()?;
    match annotations::upsert(&conn, annotation)? {
        Outcome::Saved(stored) => Ok((StatusCode::OK, Json(stored)).into_response()),
        Outcome::Stale(current) => Ok((
            StatusCode::CONFLICT,
            Json(serde_json::json!({
                "error": { "code": "stale_write", "message": "a newer version was already saved" },
                "annotation": current,
            })),
        )
            .into_response()),
    }
}

async fn remove(State(state): State<AppState>, Path(id): Path<String>) -> Result<StatusCode> {
    let conn = state.db.conn()?;
    if annotations::soft_delete(&conn, &id)? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(AppError::not_found("annotation not found"))
    }
}

#[derive(Debug, Deserialize)]
struct ExportParams {
    #[serde(default = "default_format")]
    format: String,
}

fn default_format() -> String {
    "markdown".to_owned()
}

async fn export(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(params): Query<ExportParams>,
) -> Result<Response> {
    let format = Format::parse(&params.format)?;
    let conn = state.db.conn()?;
    let book = repo::get(&conn, &id)?.ok_or_else(|| AppError::not_found("book not found"))?;
    let rows = annotations::list(&conn, &id)?;
    let (body, content_type) = export::render(&book, &rows, format);

    let filename = format!("{}.{}", slug(&book.summary.title), extension(format));
    Ok((
        [
            (header::CONTENT_TYPE, HeaderValue::from_static(content_type)),
            (
                header::CONTENT_DISPOSITION,
                HeaderValue::from_str(&format!("attachment; filename=\"{filename}\""))
                    .unwrap_or_else(|_| HeaderValue::from_static("attachment")),
            ),
        ],
        body,
    )
        .into_response())
}

fn extension(format: Format) -> &'static str {
    match format {
        Format::Markdown => "md",
        Format::Json => "json",
    }
}

fn slug(title: &str) -> String {
    let slug: String = title
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect();
    slug.trim_matches('-').chars().take(60).collect()
}
