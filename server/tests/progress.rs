//! Progress API tests: saving, last-write-wins and book status updates.

mod common;

use axum::body::Body;
use common::{fixture_epub, state};
use libris_server::books::import;
use libris_server::books::progress::{self, Outcome, ProgressUpdate};
use tempfile::TempDir;

fn update(cfi: &str, fraction: f64, updated_at: i64) -> ProgressUpdate {
    ProgressUpdate {
        cfi: cfi.to_owned(),
        section_href: Some("OEBPS/ch1.xhtml".to_owned()),
        fraction,
        time_spent_sec: 30,
        updated_at,
    }
}

#[tokio::test]
async fn saves_progress_and_marks_the_book_as_reading() {
    let dir = TempDir::new().expect("tempdir");
    let state = state(&dir);
    let imported = import::import(&state, Body::from(fixture_epub()), "Fallback".to_owned())
        .await
        .expect("import");
    let conn = state.db.conn().expect("conn");

    let first = progress::upsert(
        &conn,
        &imported.book.id,
        update("epubcfi(/6/4!/4/2)", 0.1, 1_000),
    )
    .expect("save");
    assert!(matches!(first, Outcome::Saved(_)));

    let stored = progress::get(&conn, &imported.book.id)
        .expect("read")
        .expect("row");
    assert_eq!(stored.cfi, "epubcfi(/6/4!/4/2)");
    assert!((stored.fraction - 0.1).abs() < f64::EPSILON);
    assert_eq!(stored.time_spent_sec, 30);

    let detail = libris_server::books::repo::get(&conn, &imported.book.id)
        .expect("query")
        .expect("book");
    assert_eq!(detail.summary.status, "reading");
}

#[tokio::test]
async fn an_older_write_does_not_replace_newer_progress() {
    let dir = TempDir::new().expect("tempdir");
    let state = state(&dir);
    let imported = import::import(&state, Body::from(fixture_epub()), "Fallback".to_owned())
        .await
        .expect("import");
    let conn = state.db.conn().expect("conn");

    progress::upsert(
        &conn,
        &imported.book.id,
        update("epubcfi(/6/4!/4/2)", 0.4, 2_000),
    )
    .expect("newer save");
    let result = progress::upsert(
        &conn,
        &imported.book.id,
        update("epubcfi(/6/4!/4/6)", 0.2, 1_000),
    )
    .expect("older save");

    match result {
        Outcome::Stale(current) => assert_eq!(current.fraction, 0.4),
        Outcome::Saved(_) => panic!("an older write must not replace newer progress"),
    }

    let stored = progress::get(&conn, &imported.book.id)
        .expect("read")
        .expect("row");
    assert!((stored.fraction - 0.4).abs() < f64::EPSILON);
}

#[tokio::test]
async fn finishing_a_book_marks_it_finished() {
    let dir = TempDir::new().expect("tempdir");
    let state = state(&dir);
    let imported = import::import(&state, Body::from(fixture_epub()), "Fallback".to_owned())
        .await
        .expect("import");
    let conn = state.db.conn().expect("conn");

    progress::upsert(
        &conn,
        &imported.book.id,
        update("epubcfi(/6/4!/4/2)", 0.5, 1_000),
    )
    .expect("reading");
    progress::upsert(
        &conn,
        &imported.book.id,
        update("epubcfi(/6/4!/4/6)", 0.999, 2_000),
    )
    .expect("finished");

    let detail = libris_server::books::repo::get(&conn, &imported.book.id)
        .expect("query")
        .expect("book");
    assert_eq!(detail.summary.status, "finished");
}
