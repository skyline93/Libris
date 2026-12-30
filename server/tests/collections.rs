//! Collections and their membership.

mod common;

use common::state;
use libris_server::books::collections::{self, NewCollection};
use libris_server::books::repo::{self, ListQuery};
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

#[test]
fn groups_books_into_collections() {
    let dir = TempDir::new().expect("tempdir");
    let state = state(&dir);
    let alpha = add_book(&state, "Alpha", "Yan");
    let beta = add_book(&state, "Beta", "Zed");
    let conn = state.db.conn().expect("conn");

    let collection = collections::create(
        &conn,
        &NewCollection {
            id: None,
            name: "  Favourites ".to_owned(),
        },
    )
    .expect("create");
    assert_eq!(collection.name, "Favourites");

    collections::add_book(&conn, &collection.id, &alpha).expect("add alpha");
    collections::add_book(&conn, &collection.id, &beta).expect("add beta");
    collections::add_book(&conn, &collection.id, &alpha).expect("add again");

    let list = collections::list(&conn).expect("list");
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].book_ids.len(), 2);

    let members = repo::list(
        &conn,
        &ListQuery {
            sort: Some("title".to_owned()),
            collection: Some(collection.id.clone()),
            ..ListQuery::default()
        },
    )
    .expect("list books")
    .into_iter()
    .map(|book| book.title)
    .collect::<Vec<_>>();
    assert_eq!(members, ["Alpha", "Beta"]);

    collections::remove_book(&conn, &collection.id, &alpha).expect("remove");
    let renamed = collections::rename(&conn, &collection.id, "Keepers")
        .expect("rename")
        .expect("collection");
    assert_eq!(renamed.name, "Keepers");
    assert_eq!(renamed.book_ids, [beta]);

    assert!(collections::soft_delete(&conn, &collection.id).expect("delete"));
    assert!(collections::list(&conn).expect("list").is_empty());
    let error = collections::add_book(&conn, &collection.id, &alpha).expect_err("deleted");
    assert!(matches!(error, AppError::Request { status, .. } if status == 404));

    let empty = collections::create(
        &conn,
        &NewCollection {
            id: None,
            name: " ".to_owned(),
        },
    )
    .expect_err("empty name");
    assert!(matches!(empty, AppError::Request { status, .. } if status == 400));
}
