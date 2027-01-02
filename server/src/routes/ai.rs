//! Assistant routes: grounded answers over server-sent events.

use std::convert::Infallible;

use axum::Json;
use axum::extract::{Path, State};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::routing::{get, post};
use axum::{Router, response::IntoResponse};
use futures_util::StreamExt;
use futures_util::stream;

use crate::assistant::AskRequest;
use crate::assistant::grounded;
use crate::error::{AppError, Result};
use crate::kb::{self, BuildOptions, BuildReport, Estimate, MapReport};
use crate::state::AppState;
use crate::store::snapshot::SnapshotStore;

/// Assistant routes without the `/api` prefix.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/ai/chat", post(chat))
        .route("/ai/process", post(process))
        .route("/ai/storymap", post(storymap))
        .route("/ai/kb/{book}", get(kb_status))
        .route("/ai/kb/{book}/estimate", get(kb_estimate))
}

#[derive(Debug, serde::Deserialize)]
pub struct ProcessRequest {
    /// Book to process.
    pub book_id: String,
    /// Stop after this many passages.
    #[serde(default)]
    pub limit: Option<usize>,
    /// Re-extract passages even when they are already done.
    #[serde(default)]
    pub force: bool,
}

/// Build a knowledge layer synchronously and return what it produced.
///
/// A large book takes minutes; the request is meant for the CLI and for a
/// server operator, not for the reader's sidebar.
async fn process(
    State(state): State<AppState>,
    Json(request): Json<ProcessRequest>,
) -> Result<Json<BuildReport>> {
    enabled(&state)?;
    let options = BuildOptions {
        limit: request.limit,
        force: request.force,
    };
    Ok(Json(kb::build(&state, &request.book_id, &options).await?))
}

#[derive(Debug, serde::Deserialize)]
pub struct StoryMapRequest {
    /// Book to map.
    pub book_id: String,
}

/// Generate chapter maps and entity cards for the active version.
async fn storymap(
    State(state): State<AppState>,
    Json(request): Json<StoryMapRequest>,
) -> Result<Json<MapReport>> {
    enabled(&state)?;
    let store = SnapshotStore::new(&state.config.data_dir, state.db.clone());
    let version = store.active(&request.book_id)?;
    if !version.exists() {
        return Err(AppError::conflict(
            "no_knowledge_layer",
            "build the knowledge layer before mapping the book",
        ));
    }
    Ok(Json(
        kb::storymap::generate(&state, &request.book_id, version).await?,
    ))
}

/// Active knowledge-base version and its manifest.
async fn kb_status(
    State(state): State<AppState>,
    Path(book): Path<String>,
) -> Result<Json<serde_json::Value>> {
    enabled(&state)?;
    let store = SnapshotStore::new(&state.config.data_dir, state.db.clone());
    let active = store.active(&book)?;
    Ok(Json(serde_json::json!({
        "book_id": book,
        "kb_version": active.0,
        "manifest": store.manifest(&book, active)?,
    })))
}

/// What building this book would cost, before anything is spent.
async fn kb_estimate(
    State(state): State<AppState>,
    Path(book): Path<String>,
) -> Result<Json<Estimate>> {
    enabled(&state)?;
    Ok(Json(kb::estimate(&state, &book)?))
}

fn enabled(state: &AppState) -> Result<()> {
    if !state.config.features_ai {
        return Err(AppError::Request {
            status: axum::http::StatusCode::NOT_FOUND,
            code: "ai_disabled",
            message: "the assistant is not enabled on this server".to_owned(),
        });
    }
    if state.llm.is_none() {
        return Err(AppError::Request {
            status: axum::http::StatusCode::SERVICE_UNAVAILABLE,
            code: "ai_not_configured",
            message: "configure an inference endpoint to use the assistant".to_owned(),
        });
    }
    Ok(())
}

async fn chat(
    State(state): State<AppState>,
    Json(request): Json<AskRequest>,
) -> Result<impl IntoResponse> {
    if !state.config.features_ai {
        return Err(AppError::Request {
            status: axum::http::StatusCode::NOT_FOUND,
            code: "ai_disabled",
            message: "the assistant is not enabled on this server".to_owned(),
        });
    }
    if state.llm.is_none() {
        return Err(AppError::Request {
            status: axum::http::StatusCode::SERVICE_UNAVAILABLE,
            code: "ai_not_configured",
            message: "configure an inference endpoint to use the assistant".to_owned(),
        });
    }

    let status = stream::once(async {
        Ok::<_, Infallible>(
            Event::default()
                .event("status")
                .data(r#"{"state":"retrieving"}"#),
        )
    });
    let result = stream::once(async move {
        match grounded::answer(&state, request).await {
            Ok(answer) => {
                let data = serde_json::to_string(&answer)
                    .unwrap_or_else(|_| "{\"refusal\":null}".to_owned());
                Ok::<_, Infallible>(Event::default().event("answer").data(data))
            }
            Err(error) => {
                let (code, message) = match &error {
                    AppError::Request { code, message, .. } => (*code, message.clone()),
                    other => ("internal", other.to_string()),
                };
                let data = serde_json::json!({ "code": code, "message": message });
                Ok(Event::default().event("error").data(data.to_string()))
            }
        }
    })
    .map(|event| event);

    Ok(Sse::new(status.chain(result)).keep_alive(KeepAlive::default()))
}
