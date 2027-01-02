//! Tests for the module above.

use super::*;
use axum::Router;
use axum::extract::State;
use axum::response::IntoResponse;
use axum::routing::post;
use serde_json::json;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Default)]
struct Mock {
    chat_calls: AtomicUsize,
    embed_calls: AtomicUsize,
    fail_chat: AtomicUsize,
    last_chat: std::sync::Mutex<Option<Value>>,
}

async fn chat(State(mock): State<Arc<Mock>>, body: String) -> axum::response::Response {
    let calls = mock.chat_calls.fetch_add(1, Ordering::SeqCst) + 1;
    if calls <= mock.fail_chat.load(Ordering::SeqCst) {
        return axum::response::IntoResponse::into_response((
            axum::http::StatusCode::TOO_MANY_REQUESTS,
            "slow down",
        ));
    }
    *mock.last_chat.lock().expect("lock") = serde_json::from_str(&body).ok();
    axum::Json(json!({
        "model": "mock-model",
        "choices": [{ "message": { "role": "assistant", "content": "{\"answer\":\"ok\"}" } }],
        "usage": { "prompt_tokens": 7, "completion_tokens": 3 }
    }))
    .into_response()
}

async fn embed(State(mock): State<Arc<Mock>>) -> axum::Json<Value> {
    mock.embed_calls.fetch_add(1, Ordering::SeqCst);
    axum::Json(json!({
        "model": "mock-embed",
        "data": [
            { "index": 1, "embedding": [0.2, 0.2] },
            { "index": 0, "embedding": [0.1, 0.1] }
        ],
        "usage": { "prompt_tokens": 9 }
    }))
}

async fn server() -> (String, Arc<Mock>) {
    let mock = Arc::new(Mock::default());
    let router = Router::new()
        .route("/v1/chat/completions", post(chat))
        .route("/v1/embeddings", post(embed))
        .with_state(mock.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let address = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });
    (format!("http://{address}/v1"), mock)
}

fn config(base: &str) -> LlmConfig {
    LlmConfig {
        chat_base_url: base.to_owned(),
        api_key: Some("key".to_owned()),
        default_model: "default-model".to_owned(),
        fast_model: "fast-model".to_owned(),
        mid_model: "mid-model".to_owned(),
        strong_model: "strong-model".to_owned(),
        embed_base_url: base.to_owned(),
        embed_api_key: None,
        embed_model: "bge-m3".to_owned(),
    }
}

fn fast() -> RetryPolicy {
    RetryPolicy {
        attempts: 3,
        base_delay: Duration::from_millis(1),
    }
}

#[tokio::test]
async fn generate_and_embed_round_trip() {
    let (base, mock) = server().await;
    let client = OpenAiCompat::with_retry(config(&base), reqwest::Client::new(), fast());
    let request = GenerateRequest {
        role: super::super::ModelRole::Fast,
        stage: "test".to_owned(),
        messages: messages("system", "hello"),
        temperature: 0.2,
        json: true,
    };
    let generated = client.generate(&request).await.expect("generate");
    assert_eq!(generated.text, "{\"answer\":\"ok\"}");
    assert_eq!(generated.model, "mock-model");
    assert_eq!(generated.usage.input_tokens, 7);
    assert_eq!(generated.usage.output_tokens, 3);

    let body = mock.last_chat.lock().expect("lock").clone().expect("body");
    assert_eq!(body["model"], "fast-model");
    assert_eq!(body["response_format"]["type"], "json_object");

    let embedded = client
        .embed(&["a".to_owned(), "b".to_owned()])
        .await
        .expect("embed");
    assert_eq!(embedded.vectors, vec![vec![0.1, 0.1], vec![0.2, 0.2]]);
    assert_eq!(embedded.model, "mock-embed");
    assert_eq!(embedded.usage.input_tokens, 9);
    assert_eq!(mock.embed_calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn retries_a_rate_limited_call() {
    let (base, mock) = server().await;
    mock.fail_chat.store(1, Ordering::SeqCst);
    let client = OpenAiCompat::with_retry(config(&base), reqwest::Client::new(), fast());
    let request = GenerateRequest::new(super::super::ModelRole::Strong, "test", Vec::new());
    client.generate(&request).await.expect("generate");
    assert_eq!(mock.chat_calls.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn gives_up_after_the_retry_budget() {
    let (base, mock) = server().await;
    mock.fail_chat.store(99, Ordering::SeqCst);
    let client = OpenAiCompat::with_retry(config(&base), reqwest::Client::new(), fast());
    let request = GenerateRequest::new(super::super::ModelRole::Strong, "test", Vec::new());
    let error = client.generate(&request).await.expect_err("fails");
    assert!(matches!(error, LlmError::RateLimited));
    assert_eq!(mock.chat_calls.load(Ordering::SeqCst), 3);
}

#[tokio::test]
async fn rejects_an_answer_without_content() {
    let mock = Arc::new(Mock::default());
    let router = Router::new()
        .route(
            "/v1/chat/completions",
            post(|| async { axum::Json(json!({ "choices": [] })) }),
        )
        .with_state(mock);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let address = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });
    let client = OpenAiCompat::with_retry(
        config(&format!("http://{address}/v1")),
        reqwest::Client::new(),
        fast(),
    );
    let request = GenerateRequest::new(super::super::ModelRole::Strong, "test", Vec::new());
    assert!(matches!(
        client.generate(&request).await,
        Err(LlmError::BadResponse(_))
    ));
}
