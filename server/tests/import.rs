//! Import pipeline tests against a minimal, generated EPUB.

mod common;

use axum::body::Body;
use common::{fixture_epub, state};
use libris_server::books::{book_path, cover_path, import};
use libris_server::error::AppError;
use tempfile::TempDir;

#[tokio::test]
async fn imports_an_epub_and_stores_its_files() {
    let dir = TempDir::new().expect("tempdir");
    let state = state(&dir);
    let bytes = fixture_epub();

    let imported = import::import(&state, Body::from(bytes.clone()), "Fallback".to_owned())
        .await
        .expect("import");

    assert!(imported.created);
    assert_eq!(imported.book.title, "Test Book");
    assert_eq!(imported.book.authors, vec!["Ada Lovelace".to_owned()]);
    assert_eq!(imported.book.cover_ext.as_deref(), Some("jpg"));

    let conn = state.db.conn().expect("conn");
    let detail = libris_server::books::repo::get(&conn, &imported.book.id)
        .expect("query")
        .expect("book");
    assert_eq!(detail.publisher.as_deref(), Some("Example Press"));
    assert_eq!(detail.section_count, 1);
    assert_eq!(detail.toc.len(), 1);
    assert_eq!(detail.toc[0].label, "Chapter One");

    assert!(book_path(&state.config.data_dir, &detail.file_hash).is_file());
    assert!(cover_path(&state.config.data_dir, &detail.file_hash, "jpg").is_file());

    let again = import::import(&state, Body::from(bytes), "Fallback".to_owned())
        .await
        .expect("second import");
    assert!(!again.created);
    assert_eq!(again.book.id, imported.book.id);
}

#[tokio::test]
async fn rejects_a_file_that_is_not_an_epub() {
    let dir = TempDir::new().expect("tempdir");
    let state = state(&dir);

    let error = import::import(&state, Body::from(b"plain text".to_vec()), "x".to_owned())
        .await
        .expect_err("must reject");
    assert!(matches!(error, AppError::Request { status, .. } if status == 415));
}

#[tokio::test]
async fn rejects_an_upload_over_the_limit() {
    let dir = TempDir::new().expect("tempdir");
    let state = state(&dir);
    let big = vec![0_u8; 20 * 1024 * 1024];

    let error = import::import(&state, Body::from(big), "x".to_owned())
        .await
        .expect_err("must reject");
    assert!(matches!(error, AppError::Request { status, .. } if status == 413));
}
