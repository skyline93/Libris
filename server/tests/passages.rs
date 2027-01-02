//! Passage extraction, storage and rebuilding.

mod common;

use axum::body::Body;
use common::{fixture_epub, state};
use libris_server::books::{import, indexer, passages};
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
async fn an_imported_chapter_is_readable_by_passage() {
    let dir = TempDir::new().expect("tempdir");
    let state = state(&dir);
    let id = import_fixture(&state).await;
    let conn = state.db.conn().expect("conn");

    let found = passages::for_section(&conn, &id, 0).expect("passages");
    assert_eq!(found.len(), 1);
    let passage = &found[0];
    assert_eq!(passage.id, format!("{id}:0:0"));
    assert_eq!(passage.section_href, "OEBPS/ch1.xhtml");
    assert_eq!(passage.section_title, "Chapter One");
    assert_eq!(
        passage.text,
        "It was a dark and stormy night.\n\n这是一个风暴之夜。"
    );
    assert_eq!(passage.char_start, 0);
    assert_eq!(
        i64::try_from(passage.text.len()).unwrap_or(0),
        passage.char_end
    );

    let version: i64 = conn
        .query_row(
            "SELECT text_version FROM books WHERE id = ?1",
            [&id],
            |row| row.get(0),
        )
        .expect("version");
    assert_eq!(version, passages::TEXT_VERSION);
}

#[tokio::test]
async fn a_passage_id_resolves_back_to_its_text() {
    let dir = TempDir::new().expect("tempdir");
    let state = state(&dir);
    let id = import_fixture(&state).await;
    let conn = state.db.conn().expect("conn");

    let found = passages::for_section(&conn, &id, 0).expect("passages");
    let resolved = passages::get(&conn, &id, &found[0].id)
        .expect("resolve")
        .expect("passage");
    assert_eq!(resolved.text, found[0].text);
    assert_eq!(resolved.char_start, found[0].char_start);

    assert!(
        passages::get(&conn, &id, "missing:0:0")
            .expect("resolve")
            .is_none()
    );
}

#[tokio::test]
async fn rebuilding_is_idempotent_and_replaces_stale_rows() {
    let dir = TempDir::new().expect("tempdir");
    let state = state(&dir);
    let id = import_fixture(&state).await;
    let conn = state.db.conn().expect("conn");
    let before = passages::for_section(&conn, &id, 0).expect("passages");
    conn.execute("UPDATE books SET text_version = 0 WHERE id = ?1", [&id])
        .expect("mark stale");
    conn.execute(
        "INSERT INTO passages (id, book_id, section_index, section_href, section_title, seq, char_start, char_end, text) \
         VALUES ('stale', ?1, 9, 'stale.xhtml', '', 0, 0, 1, 'stale')",
        [&id],
    )
    .expect("insert stale");
    drop(conn);

    indexer::backfill(state.clone()).await;
    indexer::backfill(state.clone()).await;

    let conn = state.db.conn().expect("conn");
    let after = passages::for_section(&conn, &id, 0).expect("passages");
    assert_eq!(before.len(), after.len());
    assert_eq!(before[0].id, after[0].id);
    assert_eq!(before[0].text, after[0].text);
    assert!(
        passages::get(&conn, &id, "stale")
            .expect("resolve")
            .is_none()
    );
}
