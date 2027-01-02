//! Reading session and statistics routes.

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;

use crate::db::change_log::{Change, Op};
use crate::db::write as db_write;
use crate::error::Result;
use crate::reading::{self, NewSession, Stats};
use crate::state::AppState;

/// Reading routes without their `/api` prefix.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/reading-sessions", post(record))
        .route("/stats", get(stats))
}

async fn record(
    State(state): State<AppState>,
    Json(session): Json<NewSession>,
) -> Result<StatusCode> {
    let conn = state.db.conn()?;
    let now = crate::state::now_ms();
    db_write::write(&conn, |tx| {
        let inserted = reading::record(tx, &session)?;
        let changes = if inserted {
            vec![Change::new("reading_session", &session.id, Op::Create, now)]
        } else {
            Vec::new()
        };
        Ok(((), changes))
    })?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
struct StatsParams {
    /// First day to include, `YYYY-MM-DD`.
    from: Option<String>,
    /// Last day to include, `YYYY-MM-DD`.
    to: Option<String>,
}

async fn stats(
    State(state): State<AppState>,
    Query(params): Query<StatsParams>,
) -> Result<Json<Stats>> {
    let conn = state.db.conn()?;
    Ok(Json(reading::stats(
        &conn,
        params.from.as_deref(),
        params.to.as_deref(),
    )?))
}
