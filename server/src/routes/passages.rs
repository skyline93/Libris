//! Reading chapter text as passages, for retrieval and citation resolution.

use axum::Json;
use axum::extract::{Path, Query, State};
use serde::Deserialize;
use serde_json::json;

use crate::books::{passages, repo};
use crate::error::{AppError, Result};
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct SectionQuery {
    /// Zero-based spine position of the section.
    section: Option<i64>,
}

/// Every passage of one section, in reading order.
pub async fn list(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(params): Query<SectionQuery>,
) -> Result<Json<serde_json::Value>> {
    let section = params
        .section
        .ok_or_else(|| AppError::bad_request("missing_section", "a section index is required"))?;
    let conn = state.db.conn()?;
    if repo::get(&conn, &id)?.is_none() {
        return Err(AppError::not_found("book not found"));
    }
    let found = passages::for_section(&conn, &id, section)?;
    Ok(Json(json!({ "passages": found })))
}

/// One passage by id, so a citation can be checked against the stored text.
pub async fn get(
    State(state): State<AppState>,
    Path((id, passage_id)): Path<(String, String)>,
) -> Result<Json<passages::Passage>> {
    let conn = state.db.conn()?;
    passages::get(&conn, &id, &passage_id)?
        .map(Json)
        .ok_or_else(|| AppError::not_found("passage not found"))
}
