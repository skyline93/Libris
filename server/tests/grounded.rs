//! The grounded pipeline and the chat stream, driven by a scripted provider.

mod common;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use common::{fixture_epub, state};
use futures_util::future::BoxFuture;
use libris_server::assistant::grounded::{self, AskRequest, RefusalReason};
use libris_server::books::{import, passages};
use libris_server::config::Config;
use libris_server::llm::{Embedded, GenerateRequest, Generated, Llm, LlmError, Provider, Usage};
use libris_server::routes;
use libris_server::state::AppState;
use serde_json::{Value, json};
use tempfile::TempDir;
use tower::ServiceExt;

/// A provider that answers from a fixed script and embeds everything to a
/// configured vector.
struct Scripted {
    replies: Mutex<VecDeque<String>>,
    query_vector: Vec<f32>,
    embed_model: String,
}

impl Provider for Scripted {
    fn generate<'a>(
        &'a self,
        _request: &'a GenerateRequest,
    ) -> BoxFuture<'a, Result<Generated, LlmError>> {
        Box::pin(async move {
            let text = self
                .replies
                .lock()
                .expect("lock")
                .pop_front()
                .unwrap_or_else(|| "{}".to_owned());
            Ok(Generated {
                text,
                model: "scripted".to_owned(),
                usage: Usage::default(),
            })
        })
    }

    fn embed<'a>(&'a self, texts: &'a [String]) -> BoxFuture<'a, Result<Embedded, LlmError>> {
        Box::pin(async move {
            Ok(Embedded {
                vectors: texts.iter().map(|_| self.query_vector.clone()).collect(),
                model: self.embed_model.clone(),
                usage: Usage::default(),
            })
        })
    }

    fn embedding_model(&self) -> &str {
        &self.embed_model
    }
}

async fn book_with_state(dir: &TempDir) -> (AppState, String) {
    let state = state(dir);
    let book = import::import(&state, Body::from(fixture_epub()), "Fallback".to_owned())
        .await
        .expect("import")
        .book
        .id;
    (state, book)
}

fn scripted(state: &mut AppState, replies: &[Value], query_vector: Vec<f32>) {
    let provider = Scripted {
        replies: Mutex::new(
            replies
                .iter()
                .map(ToString::to_string)
                .collect::<VecDeque<_>>(),
        ),
        query_vector,
        embed_model: "mock-embed".to_owned(),
    };
    state.llm = Some(Llm::with_provider(Arc::new(provider), state.db.clone()));
}

fn claims_reply(passage_id: &str, quote: &str) -> Value {
    json!({
        "refused": false,
        "reason": null,
        "claims": [{
            "passage_id": passage_id,
            "quote": quote,
            "claim": "It was a stormy night."
        }]
    })
}

fn supported_reply() -> Value {
    json!({ "results": [{ "index": 0, "supported": true }] })
}

async fn ask(state: &AppState, book: &str) -> grounded::GroundedAnswer {
    grounded::answer(
        state,
        AskRequest {
            book_id: book.to_owned(),
            question: "What was the night like?".to_owned(),
        },
    )
    .await
    .expect("answer")
}

#[tokio::test]
async fn a_supported_claim_becomes_a_citation() {
    let dir = TempDir::new().expect("tempdir");
    let (mut state, book) = book_with_state(&dir).await;
    let passage_id = {
        let conn = state.db.conn().expect("conn");
        passages::for_section(&conn, &book, 0).expect("passages")[0]
            .id
            .clone()
    };
    scripted(
        &mut state,
        &[claims_reply(&passage_id, "stormy night"), supported_reply()],
        vec![1.0, 0.0],
    );

    let answer = ask(&state, &book).await;
    assert!(answer.refusal.is_none());
    assert_eq!(answer.claims.len(), 1);
    assert_eq!(answer.claims[0].passage_id, passage_id);
    assert_eq!(answer.claims[0].quote, "stormy night");
    assert!(answer.claims[0].uri.starts_with("libris://b/"));
}

#[tokio::test]
async fn a_wrong_quote_is_dropped_and_the_answer_refused() {
    let dir = TempDir::new().expect("tempdir");
    let (mut state, book) = book_with_state(&dir).await;
    let passage_id = {
        let conn = state.db.conn().expect("conn");
        passages::for_section(&conn, &book, 0).expect("passages")[0]
            .id
            .clone()
    };
    scripted(
        &mut state,
        &[claims_reply(&passage_id, "sunny afternoon")],
        vec![1.0, 0.0],
    );

    let answer = ask(&state, &book).await;
    assert!(answer.claims.is_empty());
    assert_eq!(
        answer.refusal.expect("refusal").reason,
        RefusalReason::InsufficientEvidence
    );
}

#[tokio::test]
async fn a_claim_pointing_at_an_unretrieved_passage_is_dropped() {
    let dir = TempDir::new().expect("tempdir");
    let (mut state, book) = book_with_state(&dir).await;
    scripted(
        &mut state,
        &[claims_reply("book:9:9", "stormy night")],
        vec![1.0, 0.0],
    );

    let answer = ask(&state, &book).await;
    assert!(answer.claims.is_empty());
    assert!(answer.refusal.is_some());
}

#[tokio::test]
async fn an_unsupported_claim_is_refused() {
    let dir = TempDir::new().expect("tempdir");
    let (mut state, book) = book_with_state(&dir).await;
    let passage_id = {
        let conn = state.db.conn().expect("conn");
        passages::for_section(&conn, &book, 0).expect("passages")[0]
            .id
            .clone()
    };
    scripted(
        &mut state,
        &[
            claims_reply(&passage_id, "stormy night"),
            json!({ "results": [{ "index": 0, "supported": false }] }),
        ],
        vec![1.0, 0.0],
    );

    let answer = ask(&state, &book).await;
    assert!(answer.claims.is_empty());
    assert_eq!(
        answer.refusal.expect("refusal").reason,
        RefusalReason::InsufficientEvidence
    );
}

#[tokio::test]
async fn no_evidence_refuses_without_calling_the_model_for_claims() {
    let dir = TempDir::new().expect("tempdir");
    let (mut state, book) = book_with_state(&dir).await;
    {
        let conn = state.db.conn().expect("conn");
        for passage in passages::for_section(&conn, &book, 0).expect("passages") {
            libris_server::assistant::vectors::store(&conn, &passage.id, "mock-embed", &[1.0, 0.0])
                .expect("vector");
        }
    }
    scripted(&mut state, &[], vec![0.0, 1.0]);

    let answer = grounded::answer(
        &state,
        AskRequest {
            book_id: book.clone(),
            question: "Who is the unicorn?".to_owned(),
        },
    )
    .await
    .expect("answer");
    assert!(answer.claims.is_empty());
    assert_eq!(
        answer.refusal.expect("refusal").reason,
        RefusalReason::NoEvidence
    );
}

// ---- HTTP surface -------------------------------------------------------

const SECRET: &str = "correct horse battery";

fn ai_config(dir: &TempDir, features_ai: bool) -> Config {
    Config {
        data_dir: dir.path().to_path_buf(),
        bind: "127.0.0.1:0".parse().expect("addr"),
        web_dir: dir.path().join("web"),
        max_upload_mb: 16,
        canonical_origin: None,
        features_ai,
        llm: None,
    }
}

fn router_with_ai(state: &AppState) -> axum::Router {
    state.auth.write_password(SECRET).expect("password");
    routes::router(state.clone())
}

async fn login(router: &axum::Router) -> String {
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-libris-request", "1")
                .body(Body::from(json!({ "password": SECRET }).to_string()))
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::OK);
    response
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .find_map(|value| value.split(';').next())
        .filter(|cookie| cookie.starts_with("libris_session="))
        .expect("cookie")
        .to_owned()
}

#[tokio::test]
async fn chat_streams_an_answer_event() {
    let dir = TempDir::new().expect("tempdir");
    let mut state = AppState::new(ai_config(&dir, true)).expect("state");
    let book = import::import(&state, Body::from(fixture_epub()), "Fallback".to_owned())
        .await
        .expect("import")
        .book
        .id;
    let passage_id = {
        let conn = state.db.conn().expect("conn");
        passages::for_section(&conn, &book, 0).expect("passages")[0]
            .id
            .clone()
    };
    scripted(
        &mut state,
        &[claims_reply(&passage_id, "stormy night"), supported_reply()],
        vec![1.0, 0.0],
    );
    let router = router_with_ai(&state);
    let cookie = login(&router).await;

    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/ai/chat")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .header("x-libris-request", "1")
                .body(Body::from(
                    json!({ "book_id": book, "question": "What was the night like?" }).to_string(),
                ))
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body");
    let body = String::from_utf8_lossy(&body);
    assert!(body.contains("event: status"), "{body}");
    assert!(body.contains("event: answer"), "{body}");
    assert!(body.contains("stormy night"), "{body}");
}

#[tokio::test]
async fn chat_is_hidden_when_the_feature_is_off() {
    let dir = TempDir::new().expect("tempdir");
    let state = AppState::new(ai_config(&dir, false)).expect("state");
    let router = router_with_ai(&state);
    let cookie = login(&router).await;
    let response = router
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/ai/chat")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .header("x-libris-request", "1")
                .body(Body::from(
                    json!({ "book_id": "x", "question": "q" }).to_string(),
                ))
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}
