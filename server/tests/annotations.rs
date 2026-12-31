//! Annotation and export tests.

mod common;

use axum::body::Body;
use common::{fixture_epub, state};
use libris_server::books::annotations::{self, Annotation, Outcome};
use libris_server::books::export::{self, Format};
use libris_server::books::import;
use libris_server::books::repo;
use libris_server::state::now_ms;
use tempfile::TempDir;

fn highlight(book_id: &str, id: &str, updated_at: i64) -> Annotation {
    Annotation {
        id: id.to_owned(),
        book_id: book_id.to_owned(),
        kind: "highlight".to_owned(),
        color: Some("yellow".to_owned()),
        cfi: "epubcfi(/6/4!/4/2/2,/1:0,/1:24)".to_owned(),
        section_href: Some("ch1.xhtml".to_owned()),
        fraction: 0.25,
        text: "It was a dark and stormy night.".to_owned(),
        prefix: None,
        suffix: None,
        note: Some("Opening line".to_owned()),
        created_at: 1_000,
        updated_at,
        deleted_at: None,
    }
}

async fn imported_book(dir: &TempDir) -> (libris_server::state::AppState, String) {
    let state = state(dir);
    let imported = import::import(&state, Body::from(fixture_epub()), "Fallback".to_owned())
        .await
        .expect("import");
    (state, imported.book.id)
}

#[tokio::test]
async fn stores_lists_and_deletes_annotations() {
    let dir = TempDir::new().expect("tempdir");
    let (state, book_id) = imported_book(&dir).await;
    let conn = state.db.conn().expect("conn");

    let saved = annotations::upsert(&conn, highlight(&book_id, "a1", now_ms())).expect("save");
    assert!(matches!(saved, Outcome::Saved(_)));

    let rows = annotations::list(&conn, &book_id).expect("list");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].text, "It was a dark and stormy night.");

    assert!(annotations::soft_delete(&conn, "a1").expect("delete"));
    assert!(annotations::list(&conn, &book_id).expect("list").is_empty());
    assert!(
        annotations::get(&conn, "a1")
            .expect("get")
            .expect("row")
            .deleted_at
            .is_some()
    );
}

#[tokio::test]
async fn an_older_annotation_write_is_rejected() {
    let dir = TempDir::new().expect("tempdir");
    let (state, book_id) = imported_book(&dir).await;
    let conn = state.db.conn().expect("conn");

    let base = now_ms();
    annotations::upsert(&conn, highlight(&book_id, "a1", base + 2_000)).expect("newer");
    let mut older = highlight(&book_id, "a1", base + 1_000);
    older.note = Some("stale".to_owned());
    let outcome = annotations::upsert(&conn, older).expect("older");

    match outcome {
        Outcome::Stale(current) => assert_eq!(current.note.as_deref(), Some("Opening line")),
        Outcome::Saved(_) => panic!("stale write must not replace a newer annotation"),
    }
}

#[tokio::test]
async fn rejects_unknown_colours() {
    let dir = TempDir::new().expect("tempdir");
    let (state, book_id) = imported_book(&dir).await;
    let conn = state.db.conn().expect("conn");

    let mut bad = highlight(&book_id, "a1", now_ms());
    bad.color = Some("chartreuse".to_owned());
    assert!(annotations::upsert(&conn, bad).is_err());
}

#[tokio::test]
async fn replaces_skewed_annotation_timestamps() {
    let dir = TempDir::new().expect("tempdir");
    let (state, book_id) = imported_book(&dir).await;
    let conn = state.db.conn().expect("conn");

    annotations::upsert(&conn, highlight(&book_id, "a1", 1_000)).expect("save");
    let stored = annotations::get(&conn, "a1").expect("get").expect("row");
    assert!(stored.updated_at > 1_000_000);
}

#[tokio::test]
async fn exports_markdown_grouped_by_chapter() {
    let dir = TempDir::new().expect("tempdir");
    let (state, book_id) = imported_book(&dir).await;
    let conn = state.db.conn().expect("conn");
    annotations::upsert(&conn, highlight(&book_id, "a1", now_ms())).expect("save");

    let book = repo::get(&conn, &book_id).expect("query").expect("book");
    let rows = annotations::list(&conn, &book_id).expect("list");
    let (body, content_type) = export::render(&book, &rows, Format::Markdown);

    assert!(content_type.starts_with("text/markdown"));
    assert!(body.contains("# Test Book"));
    assert!(body.contains("> It was a dark and stormy night. ^libris-a1"));
    assert!(body.contains("Opening line"));
}
