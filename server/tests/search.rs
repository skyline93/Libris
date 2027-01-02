//! Cross-book full-text search over imported books.

mod common;

use axum::body::Body;
use common::{fixture_epub, state};
use libris_server::books::indexer;
use libris_server::books::{import, repo};
use libris_server::search;
use libris_server::state::AppState;
use tempfile::TempDir;

async fn import_fixture(state: &AppState) -> String {
    import::import(state, Body::from(fixture_epub()), "Fallback".to_owned())
        .await
        .expect("import")
        .book
        .id
}

#[tokio::test]
async fn finds_english_and_chinese_text() {
    let dir = TempDir::new().expect("tempdir");
    let state = state(&dir);
    let _ = import_fixture(&state).await;
    let conn = state.db.conn().expect("conn");

    let hits = search::search(&conn, "stormy", 10).expect("search");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].book_title, "Test Book");
    assert_eq!(hits[0].section_href, "OEBPS/ch1.xhtml");
    assert_eq!(hits[0].section_index, 0);
    assert_eq!(hits[0].section_title, "Chapter One");
    assert!(hits[0].snippet.contains("<mark>stormy</mark>"));
    assert_eq!(hits[0].match_text, "stormy");

    let hits = search::search(&conn, "风暴", 10).expect("search");
    assert_eq!(hits.len(), 1);
    assert!(hits[0].snippet.contains("<mark>风暴</mark>"));
    assert_eq!(hits[0].match_text, "风暴");

    assert!(
        search::search(&conn, "unicorn", 10)
            .expect("search")
            .is_empty()
    );
}

#[tokio::test]
async fn skips_deleted_books() {
    let dir = TempDir::new().expect("tempdir");
    let state = state(&dir);
    let id = import_fixture(&state).await;
    let conn = state.db.conn().expect("conn");
    repo::soft_delete(&conn, &id).expect("delete");
    drop(conn);

    let conn = state.db.conn().expect("conn");
    assert!(
        search::search(&conn, "stormy", 10)
            .expect("search")
            .is_empty()
    );
}

#[tokio::test]
async fn backfills_books_that_were_never_indexed() {
    let dir = TempDir::new().expect("tempdir");
    let state = state(&dir);
    let id = import_fixture(&state).await;
    let conn = state.db.conn().expect("conn");
    conn.execute("DELETE FROM book_text WHERE book_id = ?1", [&id])
        .expect("clear index");
    conn.execute("DELETE FROM passage_fts WHERE book_id = ?1", [&id])
        .expect("clear passages");
    conn.execute("DELETE FROM passages WHERE book_id = ?1", [&id])
        .expect("clear passages");
    conn.execute(
        "UPDATE books SET indexed_at = NULL, text_version = 0 WHERE id = ?1",
        [&id],
    )
    .expect("clear marker");
    drop(conn);

    indexer::backfill(state.clone()).await;

    let conn = state.db.conn().expect("conn");
    let hits = search::search(&conn, "stormy", 10).expect("search");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].book_id, id);
}

#[tokio::test]
async fn ignores_fts_syntax_in_the_query() {
    let dir = TempDir::new().expect("tempdir");
    let state = state(&dir);
    let _ = import_fixture(&state).await;
    let conn = state.db.conn().expect("conn");

    // Quotes and operators must be treated as text, not as FTS5 syntax.
    let hits = search::search(&conn, "\"stormy OR unicorn\"", 10).expect("search");
    assert!(hits.is_empty());
}
