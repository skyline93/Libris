//! The grounded pipeline and the chat stream, driven by a scripted provider.

mod common;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use common::{fixture_epub, state};
use futures_util::future::BoxFuture;
use libris_server::assistant::grounded;
use libris_server::assistant::selection;
use libris_server::assistant::{AskRequest, GroundedAnswer, RefusalReason, Selection};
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

    fn model_name(&self, _role: libris_server::llm::ModelRole) -> &'static str {
        "scripted"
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

async fn ask(state: &AppState, book: &str) -> GroundedAnswer {
    grounded::answer(
        state,
        AskRequest {
            book_id: book.to_owned(),
            question: "What was the night like?".to_owned(),
            selection: None,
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
            selection: None,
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

/// A three-section book, so a selection can point past the reader's position.
fn three_section_epub() -> Vec<u8> {
    use std::io::Write as _;
    use zip::CompressionMethod;
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    let chapter = |number: usize, body: &str| {
        format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
             <html xmlns=\"http://www.w3.org/1999/xhtml\"><head><title>{number}</title></head>\n\
             <body><h1>Chapter {number}</h1><p>{body}</p><p>The same word appears in every chapter.</p></body></html>"
        )
    };
    let (mut manifest, mut spine, mut nav) = (String::new(), String::new(), String::new());
    for n in 1..=3 {
        use std::fmt::Write as _;
        let _ = write!(
            manifest,
            "<item id=\"ch{n}\" href=\"ch{n}.xhtml\" media-type=\"application/xhtml+xml\"/>"
        );
        let _ = write!(spine, "<itemref idref=\"ch{n}\"/>");
        let _ = write!(nav, "<li><a href=\"ch{n}.xhtml\">Chapter {n}</a></li>");
    }
    let opf = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
         <package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" unique-identifier=\"uid\">\n\
         <metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\n\
         <dc:identifier id=\"uid\">urn:uuid:three-sections</dc:identifier>\n\
         <dc:title>Three Sections</dc:title><dc:language>en</dc:language>\n\
         <meta property=\"dcterms:modified\">2026-01-01T00:00:00Z</meta></metadata>\n\
         <manifest><item id=\"nav\" href=\"nav.xhtml\" media-type=\"application/xhtml+xml\" properties=\"nav\"/>{manifest}</manifest>\n\
         <spine>{spine}</spine></package>"
    );
    let nav = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
         <html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\">\n\
         <head><title>Contents</title></head><body><nav epub:type=\"toc\"><ol>{nav}</ol></nav></body></html>"
    );

    let cursor = std::io::Cursor::new(Vec::new());
    let mut zip = ZipWriter::new(cursor);
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    zip.start_file("mimetype", stored).expect("mimetype");
    zip.write_all(b"application/epub+zip").expect("mimetype");
    let files = [
        (
            "META-INF/container.xml".to_owned(),
            "<container version=\"1.0\" xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\">\
             <rootfiles><rootfile full-path=\"OEBPS/content.opf\" media-type=\"application/oebps-package+xml\"/></rootfiles></container>"
                .to_owned(),
        ),
        ("OEBPS/content.opf".to_owned(), opf),
        ("OEBPS/nav.xhtml".to_owned(), nav),
        ("OEBPS/ch1.xhtml".to_owned(), chapter(1, "The alpha chapter mentions a lantern.")),
        ("OEBPS/ch2.xhtml".to_owned(), chapter(2, "The beta chapter mentions a compass.")),
        ("OEBPS/ch3.xhtml".to_owned(), chapter(3, "The gamma chapter mentions a telescope.")),
    ];
    for (name, body) in files {
        zip.start_file(name, deflated).expect("entry");
        zip.write_all(body.as_bytes()).expect("write");
    }
    zip.finish().expect("finish").into_inner()
}

async fn three_section_book(state: &AppState) -> String {
    import::import_bytes(state, three_section_epub(), "Three".to_owned())
        .await
        .expect("import")
        .book
        .id
}

#[tokio::test]
async fn a_selection_pins_its_passage_and_widens_the_scope() {
    let dir = TempDir::new().expect("tempdir");
    let mut state = state(&dir);
    let book = three_section_book(&state).await;
    let pinned = format!("{book}:2:0");
    scripted(
        &mut state,
        &[claims_reply(&pinned, "telescope"), supported_reply()],
        vec![1.0, 0.0],
    );

    let answer = grounded::answer(
        &state,
        AskRequest {
            book_id: book.clone(),
            question: "What is mentioned?".to_owned(),
            selection: Some(Selection {
                section_href: Some("OEBPS/ch3.xhtml".to_owned()),
                text: "mentions a telescope".to_owned(),
                cfi: None,
            }),
        },
    )
    .await
    .expect("answer");

    assert!(answer.refusal.is_none(), "{:?}", answer.refusal);
    assert_eq!(answer.through_section, Some(2));
    assert_eq!(answer.claims.len(), 1);
    assert_eq!(answer.claims[0].passage_id, pinned);
    assert_eq!(answer.claims[0].section_index, 2);
}

#[tokio::test]
async fn a_selection_prefers_the_named_section_and_ignores_unknown_text() {
    let dir = TempDir::new().expect("tempdir");
    let state = state(&dir);
    let book = three_section_book(&state).await;
    let conn = state.db.conn().expect("conn");

    let found = selection::resolve_selection(
        &conn,
        &book,
        &Selection {
            section_href: Some("ch2.xhtml#top".to_owned()),
            text: "The same word appears".to_owned(),
            cfi: None,
        },
    )
    .expect("resolve")
    .expect("passage");
    assert_eq!(found.section_index, 1);

    let missing = selection::resolve_selection(
        &conn,
        &book,
        &Selection {
            section_href: None,
            text: "unicorn".to_owned(),
            cfi: None,
        },
    )
    .expect("resolve");
    assert!(missing.is_none());
}

#[tokio::test]
async fn an_unmatched_selection_changes_nothing() {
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
            selection: Some(Selection {
                section_href: Some("OEBPS/ch1.xhtml".to_owned()),
                text: "unicorn".to_owned(),
                cfi: None,
            }),
        },
    )
    .await
    .expect("answer");
    assert_eq!(
        answer.refusal.expect("refusal").reason,
        RefusalReason::NoEvidence
    );
}
