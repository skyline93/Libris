//! Collection routes.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, put};
use axum::{Json, Router};

use crate::books::collections::{self, NewCollection, RenameCollection};
use crate::db::change_log::{Change, Op};
use crate::db::write as db_write;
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
    let now = crate::state::now_ms();
    let collection = db_write::write(&conn, |tx| {
        let collection = collections::create(tx, &new)?;
        let change = Change::new("collection", &collection.id, Op::Create, now);
        Ok((collection, vec![change]))
    })?;
    Ok((StatusCode::CREATED, Json(collection)))
}

async fn rename(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<RenameCollection>,
) -> Result<Json<collections::Collection>> {
    let conn = state.db.conn()?;
    let now = crate::state::now_ms();
    let renamed = db_write::write(&conn, |tx| {
        let renamed = collections::rename(tx, &id, &body.name)?;
        let changes = if renamed.is_some() {
            vec![Change::new("collection", &id, Op::Update, now)]
        } else {
            Vec::new()
        };
        Ok((renamed, changes))
    })?;
    renamed
        .map(Json)
        .ok_or_else(|| AppError::not_found("collection not found"))
}

async fn remove(State(state): State<AppState>, Path(id): Path<String>) -> Result<StatusCode> {
    let conn = state.db.conn()?;
    let now = crate::state::now_ms();
    let removed = db_write::write(&conn, |tx| {
        let removed = collections::soft_delete(tx, &id)?;
        let changes = if removed {
            vec![Change::new("collection", &id, Op::Delete, now)]
        } else {
            Vec::new()
        };
        Ok((removed, changes))
    })?;
    if removed {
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
    let now = crate::state::now_ms();
    db_write::write(&conn, |tx| {
        collections::add_book(tx, &id, &book_id)?;
        let change = Change::new(
            "collection_item",
            format!("{id}:{book_id}"),
            Op::Create,
            now,
        );
        Ok(((), vec![change]))
    })?;
    Ok(StatusCode::NO_CONTENT)
}

async fn remove_book(
    State(state): State<AppState>,
    Path((id, book_id)): Path<(String, String)>,
) -> Result<StatusCode> {
    let conn = state.db.conn()?;
    let now = crate::state::now_ms();
    db_write::write(&conn, |tx| {
        let removed = collections::remove_book(tx, &id, &book_id)?;
        let changes = if removed {
            vec![Change::new(
                "collection_item",
                format!("{id}:{book_id}"),
                Op::Delete,
                now,
            )]
        } else {
            Vec::new()
        };
        Ok(((), changes))
    })?;
    Ok(StatusCode::NO_CONTENT)
}
