//! Scope, retrieval, citations and the reading tools over a real book.

mod common;

use axum::body::Body;
use common::{fixture_epub, state};
use libris_server::assistant::citation::{self, Citation};
use libris_server::assistant::retrieval;
use libris_server::assistant::scope::Scope;
use libris_server::books::{import, passages, progress};
use libris_server::state::AppState;
use libris_server::tools::{self, ToolContext};
use serde_json::json;
use tempfile::TempDir;

async fn imported(state: &AppState) -> String {
    import::import(state, Body::from(fixture_epub()), "Fallback".to_owned())
        .await
        .expect("import")
        .book
        .id
}

#[tokio::test]
async fn a_reader_without_progress_sees_only_the_first_section() {
    let dir = TempDir::new().expect("tempdir");
    let state = state(&dir);
    let book = imported(&state).await;
    let conn = state.db.conn().expect("conn");

    let scope = Scope::for_reader(&conn, &book).expect("scope");
    assert_eq!(scope.cap(&book), Some(0));
    assert!(scope.sees(&book, 0));
    assert!(!scope.sees(&book, 1));
    assert!(!scope.sees("another-book", 0));
}

#[tokio::test]
async fn progress_sets_the_visible_section() {
    let dir = TempDir::new().expect("tempdir");
    let state = state(&dir);
    let book = imported(&state).await;
    let conn = state.db.conn().expect("conn");
    progress::upsert(
        &conn,
        &book,
        progress::ProgressUpdate {
            cfi: "/6/4!/4".to_owned(),
            section_href: Some("OEBPS/ch1.xhtml".to_owned()),
            fraction: 0.1,
            time_spent_sec: 1,
            updated_at: 0,
        },
    )
    .expect("progress");

    let scope = Scope::for_reader(&conn, &book).expect("scope");
    assert_eq!(scope.cap(&book), Some(0));
}

#[tokio::test]
async fn retrieval_stays_inside_the_scope() {
    let dir = TempDir::new().expect("tempdir");
    let state = state(&dir);
    let book = imported(&state).await;
    let conn = state.db.conn().expect("conn");

    let visible = Scope::single(book.clone(), Some(0));
    let hits = retrieval::search_fts(&conn, "stormy", &visible, 10).expect("search");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].passage.book_id, book);
    assert!(hits[0].passage.text.contains("stormy"));

    let hidden = Scope::single(book.clone(), Some(-1));
    assert!(
        retrieval::search_fts(&conn, "stormy", &hidden, 10)
            .expect("search")
            .is_empty()
    );
    let other_book = Scope::single("another-book", None);
    assert!(
        retrieval::search_fts(&conn, "stormy", &other_book, 10)
            .expect("search")
            .is_empty()
    );
}

#[tokio::test]
async fn citations_round_trip_through_the_stored_passage() {
    let dir = TempDir::new().expect("tempdir");
    let state = state(&dir);
    let book = imported(&state).await;
    let conn = state.db.conn().expect("conn");
    let found = passages::for_section(&conn, &book, 0).expect("passages");
    let version = passages::text_version(&conn, &book)
        .expect("version")
        .expect("version");
    let citation = Citation::new(&found[0], version, "stormy night");

    let stored = passages::get(&conn, &book, &citation.passage_id)
        .expect("get")
        .expect("passage");
    let scope = Scope::single(book.clone(), Some(0));
    assert_eq!(citation::validate(&citation, &stored, &scope), Ok(()));
    assert!(citation.uri().starts_with("libris://b/"));
    assert!(citation.uri().contains("q=stormy%20night"));

    let wrong = Citation::new(&found[0], version, "sunny day");
    assert_eq!(
        citation::validate(&wrong, &stored, &scope),
        Err(citation::CitationProblem::QuoteNotInPassage)
    );
}

#[tokio::test]
async fn the_reading_tools_use_the_scope_and_verify_quotes() {
    let dir = TempDir::new().expect("tempdir");
    let state = state(&dir);
    let book = imported(&state).await;
    let conn = state.db.conn().expect("conn");
    let found = passages::for_section(&conn, &book, 0).expect("passages");
    let passage_id = found[0].id.clone();
    drop(conn);

    let context = ToolContext {
        state: state.clone(),
    };
    let registry = tools::builtin();

    let section = registry
        .call(
            "read_section",
            &context,
            json!({ "book_id": book, "section": 0 }),
        )
        .await;
    assert!(section.ok, "{:?}", section.error);

    let beyond = registry
        .call(
            "read_section",
            &context,
            json!({ "book_id": book, "section": 1 }),
        )
        .await;
    assert!(!beyond.ok);
    assert_eq!(
        beyond.error.expect("error").code,
        tools::ToolErrorCode::Forbidden
    );

    let search = registry
        .call(
            "search_in_book",
            &context,
            json!({ "book_id": book, "q": "stormy" }),
        )
        .await;
    assert!(search.ok, "{:?}", search.error);
    assert_eq!(
        search.data.expect("data")["passages"][0]["passage"]["seq"],
        0
    );

    let verified = registry
        .call(
            "verify_quote",
            &context,
            json!({ "passage_id": passage_id, "quote": "stormy night" }),
        )
        .await;
    assert!(verified.ok, "{:?}", verified.error);
    assert_eq!(verified.data.expect("data")["valid"], true);

    let rejected = registry
        .call(
            "verify_quote",
            &context,
            json!({ "passage_id": passage_id, "quote": "sunny day" }),
        )
        .await;
    assert!(rejected.ok, "{:?}", rejected.error);
    assert_eq!(rejected.data.expect("data")["valid"], false);
}

#[tokio::test]
async fn vectors_are_scoped_and_fused_with_keywords() {
    use libris_server::assistant::fusion;
    use libris_server::assistant::vectors;

    let dir = TempDir::new().expect("tempdir");
    let state = state(&dir);
    let book = imported(&state).await;
    let conn = state.db.conn().expect("conn");
    let found = passages::for_section(&conn, &book, 0).expect("passages");
    vectors::store(&conn, &found[0].id, "bge-m3", &[1.0, 0.0, 0.0]).expect("store");

    let scope = Scope::single(book.clone(), Some(0));
    let hits = vectors::search(&conn, "bge-m3", &[1.0, 0.0, 0.0], &scope, 10).expect("search");
    assert_eq!(hits.len(), 1);
    assert!((hits[0].score - 1.0).abs() < 1e-5);

    let unrelated = vectors::search(&conn, "bge-m3", &[0.0, 1.0, 0.0], &scope, 10).expect("search");
    assert!(
        unrelated.is_empty(),
        "floor should reject an orthogonal vector"
    );

    let hidden = Scope::single(book.clone(), Some(-1));
    assert!(
        vectors::search(&conn, "bge-m3", &[1.0, 0.0, 0.0], &hidden, 10)
            .expect("search")
            .is_empty()
    );

    let keyword = retrieval::search_fts(&conn, "stormy", &scope, 10).expect("search");
    let fused = fusion::fuse(&keyword, &hits, 10);
    assert_eq!(fused.len(), 1);
    assert_eq!(fused[0].keyword_rank, Some(1));
    assert_eq!(fused[0].vector_rank, Some(1));
}

#[tokio::test]
async fn a_natural_question_retrieves_its_evidence() {
    let dir = TempDir::new().expect("tempdir");
    let state = state(&dir);
    let book = imported(&state).await;
    let conn = state.db.conn().expect("conn");
    let scope = Scope::single(book.clone(), Some(0));

    // "What" and "like" are not in the book; matching every word would find
    // nothing, so the question is reduced to its content words.
    let hits =
        retrieval::search_fts(&conn, "What was the night like?", &scope, 10).expect("search");
    assert_eq!(hits.len(), 1);
    assert!(hits[0].passage.text.contains("stormy night"));

    assert!(
        retrieval::search_fts(&conn, "Who is it?", &scope, 10)
            .expect("search")
            .is_empty()
    );
}
