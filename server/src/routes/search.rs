//! Cross-book full-text search.

use axum::extract::{Query, State};
use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::search::{self, SearchHit};
use crate::state::AppState;

/// Search routes without their `/api` prefix.
pub fn router() -> Router<AppState> {
    Router::new().route("/search", get(search_books))
}

#[derive(Debug, Deserialize)]
struct SearchParams {
    /// Text to look for. Empty means no results.
    q: Option<String>,
    /// Maximum number of hits, clamped to 1..=50.
    limit: Option<usize>,
}

#[derive(Debug, Serialize)]
struct SearchResponse {
    /// Matching chapters, best first.
    hits: Vec<SearchHit>,
}

async fn search_books(
    State(state): State<AppState>,
    Query(params): Query<SearchParams>,
) -> Result<Json<SearchResponse>> {
    let query = params.q.unwrap_or_default();
    let query = query.trim();
    if query.is_empty() {
        return Ok(Json(SearchResponse { hits: Vec::new() }));
    }

    let limit = params.limit.unwrap_or(20).clamp(1, 50);
    let conn = state.db.conn()?;
    let hits = search::search(&conn, query, limit)?;
    Ok(Json(SearchResponse { hits }))
}
