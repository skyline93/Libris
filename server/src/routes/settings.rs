//! User settings routes.

use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};

use crate::error::Result;
use crate::settings::{self, Stored, Update};
use crate::state::AppState;

/// Settings routes without their `/api` prefix.
pub fn router() -> Router<AppState> {
    Router::new().route("/settings", get(read).put(save))
}

async fn read(State(state): State<AppState>) -> Result<Json<Stored>> {
    let conn = state.db.conn()?;
    Ok(Json(settings::get(&conn)?))
}

async fn save(State(state): State<AppState>, Json(update): Json<Update>) -> Result<Json<Stored>> {
    let conn = state.db.conn()?;
    Ok(Json(settings::save(&conn, &update)?))
}
