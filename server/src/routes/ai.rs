//! Assistant routes: grounded answers over server-sent events.

use std::convert::Infallible;

use axum::Json;
use axum::extract::State;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::routing::post;
use axum::{Router, response::IntoResponse};
use futures_util::StreamExt;
use futures_util::stream;

use crate::assistant::AskRequest;
use crate::assistant::grounded;
use crate::error::{AppError, Result};
use crate::state::AppState;

/// Assistant routes without the `/api` prefix.
pub fn router() -> Router<AppState> {
    Router::new().route("/ai/chat", post(chat))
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
