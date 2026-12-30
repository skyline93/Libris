//! Reading progress routes.

use axum::Json;
use axum::Router;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;

use crate::books::progress::{self, Outcome, ProgressUpdate};
use crate::error::Result;
use crate::state::AppState;

/// Progress routes without their `/api/books/{id}/progress` prefix.
pub fn router() -> Router<AppState> {
    Router::new().route("/", get(read).put(write))
}

async fn read(State(state): State<AppState>, Path(id): Path<String>) -> Result<Response> {
    let conn = state.db.conn()?;
    match progress::get(&conn, &id)? {
        Some(progress) => Ok(Json(progress).into_response()),
        None => Ok(StatusCode::NO_CONTENT.into_response()),
    }
}

async fn write(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(update): Json<ProgressUpdate>,
) -> Result<Response> {
    let conn = state.db.conn()?;
    match progress::upsert(&conn, &id, update)? {
        Outcome::Saved(progress) => Ok(Json(progress).into_response()),
        Outcome::Stale(current) => Ok((
            StatusCode::CONFLICT,
            Json(serde_json::json!({
                "error": { "code": "stale_write", "message": "a newer progress was already saved" },
                "progress": current,
            })),
        )
            .into_response()),
    }
}
