//! Reading progress routes.

use axum::Json;
use axum::Router;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;

use crate::books::progress::{self, Outcome, ProgressUpdate};
use crate::db::change_log::{Change, Op};
use crate::db::write as db_write;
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
    let now = crate::state::now_ms();
    let outcome = db_write::write(&conn, |tx| {
        let before = progress::get(tx, &id)?;
        let status_before = progress::book_status(tx, &id)?;
        let outcome = progress::upsert(tx, &id, update)?;
        let mut changes = Vec::new();
        if let Outcome::Saved(saved) = &outcome
            && before
                .as_ref()
                .is_none_or(|row| row.updated_at != saved.updated_at)
        {
            changes.push(Change::new("progress", &id, Op::Update, now));
            if progress::book_status(tx, &id)? != status_before {
                changes.push(Change::new("book", &id, Op::Update, now));
            }
        }
        Ok((outcome, changes))
    })?;
    match outcome {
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
