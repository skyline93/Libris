//! User settings routes.

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};

use crate::db::change_log::{Change, Op};
use crate::db::write as db_write;
use crate::error::Result;
use crate::settings::{self, Outcome, Stored, Update};
use crate::state::AppState;

/// Settings routes without their `/api` prefix.
pub fn router() -> Router<AppState> {
    Router::new().route("/settings", get(read).put(save))
}

async fn read(State(state): State<AppState>) -> Result<Json<Stored>> {
    let conn = state.db.conn()?;
    Ok(Json(settings::get(&conn)?))
}

async fn save(State(state): State<AppState>, Json(update): Json<Update>) -> Result<Response> {
    let conn = state.db.conn()?;
    let outcome = db_write::write(&conn, |tx| {
        let before = settings::get(tx)?;
        let outcome = settings::save(tx, &update)?;
        let changes = match &outcome {
            Outcome::Saved(stored) if before.updated_at != stored.updated_at => {
                vec![Change::new("settings", "1", Op::Update, stored.updated_at)]
            }
            _ => Vec::new(),
        };
        Ok((outcome, changes))
    })?;
    match outcome {
        Outcome::Saved(stored) => Ok(Json(stored).into_response()),
        Outcome::Stale(current) => Ok((
            StatusCode::CONFLICT,
            Json(serde_json::json!({
                "error": { "code": "stale_write", "message": "newer settings were already saved" },
                "settings": current,
            })),
        )
            .into_response()),
    }
}
