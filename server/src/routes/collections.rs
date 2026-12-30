//! Collection routes.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, put};
use axum::{Json, Router};

use crate::books::collections::{self, NewCollection, RenameCollection};
use crate::error::{AppError, Result};
use crate::state::AppState;

/// Collection routes without their `/api/collections` prefix.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list).post(create))
        .route("/{id}", axum::routing::patch(rename).delete(remove))
        .route("/{id}/books/{book_id}", put(add_book).delete(remove_book))
}

async fn list(State(state): State<AppState>) -> Result<Json<serde_json::Value>> {
    let conn = state.db.conn()?;
    let collections = collections::list(&conn)?;
    Ok(Json(serde_json::json!({ "collections": collections })))
}

async fn create(
    State(state): State<AppState>,
    Json(new): Json<NewCollection>,
) -> Result<(StatusCode, Json<collections::Collection>)> {
    let conn = state.db.conn()?;
    let collection = collections::create(&conn, &new)?;
    Ok((StatusCode::CREATED, Json(collection)))
}

async fn rename(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<RenameCollection>,
) -> Result<Json<collections::Collection>> {
    let conn = state.db.conn()?;
    collections::rename(&conn, &id, &body.name)?
        .map(Json)
        .ok_or_else(|| AppError::not_found("collection not found"))
}

async fn remove(State(state): State<AppState>, Path(id): Path<String>) -> Result<StatusCode> {
    let conn = state.db.conn()?;
    if collections::soft_delete(&conn, &id)? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(AppError::not_found("collection not found"))
    }
}

async fn add_book(
    State(state): State<AppState>,
    Path((id, book_id)): Path<(String, String)>,
) -> Result<StatusCode> {
    let conn = state.db.conn()?;
    collections::add_book(&conn, &id, &book_id)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn remove_book(
    State(state): State<AppState>,
    Path((id, book_id)): Path<(String, String)>,
) -> Result<StatusCode> {
    let conn = state.db.conn()?;
    collections::remove_book(&conn, &id, &book_id)?;
    Ok(StatusCode::NO_CONTENT)
}
