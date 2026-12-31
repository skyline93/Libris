//! Library listing, filters and updates.

mod common;

use common::state;
use libris_server::books::repo::{self, BookPatch, ListQuery};
use libris_server::error::AppError;
use libris_server::state::AppState;
use tempfile::TempDir;

fn add_book(state: &AppState, title: &str, author: &str) -> String {
    let conn = state.db.conn().expect("conn");
    let authors = vec![author.to_owned()];
    let book = repo::insert(
        &conn,
        &repo::NewBook {
            file_hash: &uuid::Uuid::now_v7().to_string(),
            file_size: 1,
            title,
            authors: &authors,
            language: None,
            publisher: None,
            description: None,
            published_at: None,
            toc: &[],
            cover_ext: None,
            section_count: 1,
        },
    )
    .expect("insert");
    book.id
}

fn titles(state: &AppState, query: &ListQuery) -> Vec<String> {
    let conn = state.db.conn().expect("conn");
    repo::list(&conn, query)
        .expect("list")
        .into_iter()
        .map(|book| book.title)
        .collect()
}

#[test]
fn sorts_and_filters_the_library() {
    let dir = TempDir::new().expect("tempdir");
    let state = state(&dir);
    let _ = add_book(&state, "Beta", "Zed");
    let alpha = add_book(&state, "Alpha", "Yan");
    let _gamma = add_book(&state, "Gamma", "Xu");

    let by_title = titles(
        &state,
        &ListQuery {
            sort: Some("title".to_owned()),
            ..ListQuery::default()
        },
    );
    assert_eq!(by_title, ["Alpha", "Beta", "Gamma"]);

    let by_author = titles(
        &state,
        &ListQuery {
            sort: Some("author".to_owned()),
            ..ListQuery::default()
        },
    );
    assert_eq!(by_author, ["Gamma", "Alpha", "Beta"]);

    {
        let conn = state.db.conn().expect("conn");
        repo::update(
            &conn,
            &alpha,
            &BookPatch {
                status: Some("want".to_owned()),
                ..BookPatch::default()
            },
        )
        .expect("update");
    }
    let wanted = titles(
        &state,
        &ListQuery {
            status: Some("want".to_owned()),
            ..ListQuery::default()
        },
    );
    assert_eq!(wanted, ["Alpha"]);

    let conn = state.db.conn().expect("conn");
    let error = repo::list(
        &conn,
        &ListQuery {
            status: Some("bogus".to_owned()),
            ..ListQuery::default()
        },
    )
    .expect_err("invalid status");
    assert!(matches!(error, AppError::Request { status, .. } if status == 400));
}

#[test]
fn matches_titles_and_authors_without_like_wildcards() {
    let dir = TempDir::new().expect("tempdir");
    let state = state(&dir);
    let _ = add_book(&state, "Alpha", "Yan");
    let _ = add_book(&state, "100% Pure", "Xu");

    let found = titles(
        &state,
        &ListQuery {
            q: Some("alp".to_owned()),
            ..ListQuery::default()
        },
    );
    assert_eq!(found, ["Alpha"]);

    let found = titles(
        &state,
        &ListQuery {
            q: Some("%".to_owned()),
            ..ListQuery::default()
        },
    );
    assert_eq!(found, ["100% Pure"]);
}

#[test]
fn changes_status_and_title() {
    let dir = TempDir::new().expect("tempdir");
    let state = state(&dir);
    let id = add_book(&state, "Old", "Yan");
    let conn = state.db.conn().expect("conn");

    let updated = match repo::update(
        &conn,
        &id,
        &BookPatch {
            status: Some("finished".to_owned()),
            title: Some("  New Title ".to_owned()),
            ..BookPatch::default()
        },
    )
    .expect("update")
    .expect("book")
    {
        repo::Outcome::Saved(book) => book,
        repo::Outcome::Stale(_) => panic!("a fresh write must be saved"),
    };
    assert_eq!(updated.title, "New Title");
    assert_eq!(updated.sort_title, "new title");
    assert_eq!(updated.status, "finished");

    let error = repo::update(
        &conn,
        &id,
        &BookPatch {
            status: Some("bogus".to_owned()),
            ..BookPatch::default()
        },
    )
    .expect_err("invalid status");
    assert!(matches!(error, AppError::Request { status, .. } if status == 400));
}

#[test]
fn book_updates_keep_the_newest_write_and_overrides() {
    let dir = TempDir::new().expect("tempdir");
    let app = state(&dir);
    let id = add_book(&app, "Old", "Yan");
    let conn = app.db.conn().expect("conn");
    let base = libris_server::state::now_ms();

    let saved = repo::update(
        &conn,
        &id,
        &BookPatch {
            status: Some("want".to_owned()),
            reader_overrides: Some(serde_json::json!({ "theme": "night" })),
            updated_at: Some(base + 2_000),
            ..BookPatch::default()
        },
    )
    .expect("update")
    .expect("book");
    let saved = match saved {
        repo::Outcome::Saved(book) => book,
        repo::Outcome::Stale(_) => panic!("a fresh write must be saved"),
    };
    assert_eq!(
        saved.reader_overrides,
        Some(serde_json::json!({ "theme": "night" }))
    );

    let stale = repo::update(
        &conn,
        &id,
        &BookPatch {
            status: Some("finished".to_owned()),
            updated_at: Some(base + 1_000),
            ..BookPatch::default()
        },
    )
    .expect("update")
    .expect("book");
    match stale {
        repo::Outcome::Stale(current) => assert_eq!(current.status, "want"),
        repo::Outcome::Saved(_) => panic!("an older write must not replace a newer book"),
    }

    let cleared = repo::update(
        &conn,
        &id,
        &BookPatch {
            reader_overrides: Some(serde_json::json!({})),
            updated_at: Some(base + 3_000),
            ..BookPatch::default()
        },
    )
    .expect("update")
    .expect("book");
    match cleared {
        repo::Outcome::Saved(book) => assert_eq!(book.reader_overrides, None),
        repo::Outcome::Stale(_) => panic!("clearing overrides must be saved"),
    }
}
