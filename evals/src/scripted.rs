//! A deterministic stand-in for a model, used to record the committed
//! cassette and to exercise the pipeline without spending anything.
//!
//! It is not a baseline. Answers it produces say nothing about model quality;
//! they only prove that retrieval, validation, the stream and the runner work
//! together.

use axum::Router;
use axum::extract::State;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use serde_json::json;
use std::sync::Arc;

/// Width of the stand-in vectors. They are all zero on purpose: the endpoint
/// has no semantic embedding, so an end-to-end run exercises the keyword
/// path and the pipeline, while vector search is covered by the spoiler
/// component, which stores its own vectors.
const DIM: usize = 16;

/// Shared counters, so a test can see how often the endpoint was called.
#[derive(Default)]
pub struct Calls {
    /// Chat requests served.
    pub chat: std::sync::atomic::AtomicUsize,
    /// Embedding requests served.
    pub embed: std::sync::atomic::AtomicUsize,
}

/// Build the router.
pub fn router(calls: Arc<Calls>) -> Router {
    Router::new()
        .route("/v1/chat/completions", post(chat))
        .route("/v1/embeddings", post(embed))
        .with_state(calls)
}

async fn embed(State(calls): State<Arc<Calls>>, body: axum::Json<serde_json::Value>) -> Response {
    calls
        .embed
        .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let input = body.0["input"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|value| value.as_str().unwrap_or_default().to_owned())
        .collect::<Vec<_>>();
    let data = input
        .iter()
        .enumerate()
        .map(|(index, _)| json!({ "index": index, "embedding": vec![0.0_f32; DIM] }))
        .collect::<Vec<_>>();
    axum::Json(json!({
        "model": "scripted-embed",
        "data": data,
        "usage": { "prompt_tokens": 1 }
    }))
    .into_response()
}

async fn chat(State(calls): State<Arc<Calls>>, body: axum::Json<serde_json::Value>) -> Response {
    calls.chat.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let user = body.0["messages"]
        .as_array()
        .and_then(|messages| {
            messages
                .iter()
                .rev()
                .find(|message| message["role"] == "user")
        })
        .and_then(|message| message["content"].as_str())
        .unwrap_or_default()
        .to_owned();
    // The claim request lists passages; the faithfulness request lists claims.
    let content = if user.contains("Passages:") {
        claims_reply(&user)
    } else {
        verification_reply(&user)
    };
    axum::Json(json!({
        "model": "scripted-chat",
        "choices": [{ "message": { "role": "assistant", "content": content } }],
        "usage": { "prompt_tokens": 1, "completion_tokens": 1 }
    }))
    .into_response()
}

/// A claim quoting the first sentence of the first passage shown.
fn claims_reply(user: &str) -> String {
    let block = user.split("Passages:\n").nth(1).unwrap_or_default();
    let passage_id = block
        .split(']')
        .next()
        .and_then(|head| head.strip_prefix('['))
        .unwrap_or_default();
    let text = block
        .trim_start_matches('[')
        .split_once(']')
        .map(|(_, rest)| rest.trim_start())
        .unwrap_or_default();
    let quote = text
        .split("\n\n")
        .next()
        .unwrap_or_default()
        .split(['.', '。'])
        .next()
        .unwrap_or_default();
    json!({
        "refused": false,
        "reason": null,
        "claims": [{
            "passage_id": passage_id,
            "quote": quote,
            "claim": format!("The passage opens with “{quote}”.")
        }]
    })
    .to_string()
}

/// Support every claim the pipeline asks about.
fn verification_reply(user: &str) -> String {
    let results = user
        .lines()
        .filter_map(|line| line.split('.').next())
        .filter_map(|index| index.trim().parse::<usize>().ok())
        .map(|index| json!({ "index": index, "supported": true }))
        .collect::<Vec<_>>();
    json!({ "results": results }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_claim_reply_quotes_the_first_passage() {
        let user = "The reader selected passage book:0:0.\nQuestion: Who?\n\nPassages:\n[book:0:0] Chapter 1\n\nOld Tam kept the light.\n\n[book:0:1] more";
        let reply: serde_json::Value = serde_json::from_str(&claims_reply(user)).expect("json");
        assert_eq!(reply["claims"][0]["passage_id"], "book:0:0");
        assert_eq!(reply["claims"][0]["quote"], "Chapter 1");
    }

    #[test]
    fn the_verification_reply_covers_every_claim() {
        let user = "0. claim: a\n   quote: q\n1. claim: b\n   quote: q\n";
        let reply: serde_json::Value =
            serde_json::from_str(&verification_reply(user)).expect("json");
        assert_eq!(reply["results"].as_array().map(Vec::len), Some(2));
    }
}
