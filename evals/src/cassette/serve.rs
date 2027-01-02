//! The OpenAI-compatible handlers of the cassette endpoint.

use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use serde_json::json;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use super::{Mode, Shared, book_id_in, key, mask_book_ids};

/// Build the OpenAI-compatible router.
pub fn router(shared: Arc<Shared>) -> Router {
    Router::new()
        .route("/v1/chat/completions", post(chat))
        .route("/v1/embeddings", post(embed))
        .with_state(shared)
}

async fn chat(State(shared): State<Arc<Shared>>, body: axum::Json<serde_json::Value>) -> Response {
    let prompt = body.0["messages"]
        .as_array()
        .map(|messages| {
            messages
                .iter()
                .map(|message| {
                    format!(
                        "{}: {}",
                        message["role"].as_str().unwrap_or_default(),
                        message["content"].as_str().unwrap_or_default()
                    )
                })
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default();
    let key = key(&prompt);

    match &shared.mode {
        Mode::Replay => {
            let content = shared
                .cassette
                .lock()
                .expect("cassette lock")
                .chats
                .get(&key)
                .cloned();
            let Some(content) = content else {
                return miss(&shared, &key);
            };
            let model = shared
                .cassette
                .lock()
                .expect("cassette lock")
                .chat_model
                .clone();
            let content = match book_id_in(&prompt) {
                Some(book) => content.replace("BOOK", &book),
                None => content,
            };
            axum::Json(json!({
                "model": model,
                "choices": [{ "message": { "role": "assistant", "content": content } }],
                "usage": { "prompt_tokens": 0, "completion_tokens": 0 }
            }))
            .into_response()
        }
        Mode::Record { upstream, path } => {
            let response = match shared
                .http
                .post(format!("{upstream}/chat/completions"))
                .json(&body.0)
                .send()
                .await
            {
                Ok(response) => response,
                Err(error) => return upstream_error(&error.to_string()),
            };
            let value: serde_json::Value = match response.json().await {
                Ok(value) => value,
                Err(error) => return upstream_error(&error.to_string()),
            };
            let content = value["choices"][0]["message"]["content"]
                .as_str()
                .unwrap_or_default()
                .to_owned();
            {
                let mut cassette = shared.cassette.lock().expect("cassette lock");
                cassette.chats.insert(key, mask_book_ids(&content));
                value["model"]
                    .as_str()
                    .unwrap_or_default()
                    .clone_into(&mut cassette.chat_model);
                if let Err(error) = cassette.save(path) {
                    eprintln!("{error}");
                }
            }
            axum::Json(value).into_response()
        }
    }
}

async fn embed(State(shared): State<Arc<Shared>>, body: axum::Json<serde_json::Value>) -> Response {
    let inputs = body.0["input"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|value| value.as_str().unwrap_or_default().to_owned())
        .collect::<Vec<_>>();
    let keys = inputs.iter().map(|text| key(text)).collect::<Vec<_>>();

    match &shared.mode {
        Mode::Replay => {
            let cassette = shared.cassette.lock().expect("cassette lock");
            let mut vectors = Vec::with_capacity(keys.len());
            for key in &keys {
                let Some(vector) = cassette.embeddings.get(key) else {
                    drop(cassette);
                    return miss(&shared, key);
                };
                vectors.push(vector.clone());
            }
            let model = cassette.embed_model.clone();
            drop(cassette);
            let data = vectors
                .into_iter()
                .enumerate()
                .map(|(index, embedding)| json!({ "index": index, "embedding": embedding }))
                .collect::<Vec<_>>();
            axum::Json(json!({ "model": model, "data": data, "usage": { "prompt_tokens": 0 } }))
                .into_response()
        }
        Mode::Record { upstream, path } => {
            let response = match shared
                .http
                .post(format!("{upstream}/embeddings"))
                .json(&body.0)
                .send()
                .await
            {
                Ok(response) => response,
                Err(error) => return upstream_error(&error.to_string()),
            };
            let value: serde_json::Value = match response.json().await {
                Ok(value) => value,
                Err(error) => return upstream_error(&error.to_string()),
            };
            {
                let mut cassette = shared.cassette.lock().expect("cassette lock");
                for row in value["data"].as_array().cloned().unwrap_or_default() {
                    let Ok(index) = usize::try_from(row["index"].as_u64().unwrap_or(0)) else {
                        continue;
                    };
                    if let (Some(key), Some(vector)) = (
                        keys.get(index),
                        serde_json::from_value::<Vec<f32>>(row["embedding"].clone()).ok(),
                    ) {
                        cassette.embeddings.insert(key.clone(), vector);
                    }
                }
                value["model"]
                    .as_str()
                    .unwrap_or_default()
                    .clone_into(&mut cassette.embed_model);
                if let Err(error) = cassette.save(path) {
                    eprintln!("{error}");
                }
            }
            axum::Json(value).into_response()
        }
    }
}

fn miss(shared: &Shared, key: &str) -> Response {
    shared.misses.fetch_add(1, Ordering::SeqCst);
    (
        StatusCode::CONFLICT,
        axum::Json(json!({
            "error": { "message": "cassette miss", "type": "cassette_miss", "hash": key }
        })),
    )
        .into_response()
}

fn upstream_error(detail: &str) -> Response {
    (
        StatusCode::BAD_GATEWAY,
        axum::Json(json!({ "error": { "message": format!("upstream failed: {detail}") } })),
    )
        .into_response()
}
