//! What the `LanceDB` engine does beyond the contract every engine shares.
#![cfg(feature = "backend-lance")]

use libris_server::store::lance::LanceVectors;
use libris_server::store::model::{VectorHit, VectorKind, VectorRow};
use libris_server::store::scope::Scope;
use libris_server::store::vectors::Vectors;

const BOOK: &str = "book-1";

fn row(id: &str, kind: VectorKind, vector: Vec<f32>) -> VectorRow {
    VectorRow {
        id: id.to_owned(),
        kind,
        book_id: BOOK.to_owned(),
        section_index: 0,
        seq: 0,
        vector,
        entity_ids: Vec::new(),
    }
}

fn ids(hits: &[VectorHit]) -> Vec<&str> {
    hits.iter().map(|hit| hit.id.as_str()).collect()
}

fn open(dir: &tempfile::TempDir) -> LanceVectors {
    LanceVectors::open(BOOK.to_owned(), &dir.path().join("vectors.lance")).expect("open")
}

#[test]
fn rows_of_another_width_are_stored_but_never_searched() {
    let dir = tempfile::TempDir::new().expect("tempdir");
    let vectors = open(&dir);
    vectors
        .write(
            "model-a",
            &[
                row("wide", VectorKind::Passage, vec![1.0, 0.0, 0.0]),
                row("narrow", VectorKind::Passage, vec![1.0, 0.0]),
                row("wide-entity", VectorKind::Entity, vec![0.0, 1.0, 0.0]),
            ],
        )
        .expect("write");
    assert_eq!(vectors.counts().expect("counts"), (2, 1));

    let scope = Scope::single(BOOK, None);
    let wide = vectors
        .search(&[1.0, 0.0, 0.0], VectorKind::Passage, &scope, 10)
        .expect("search");
    assert_eq!(ids(&wide), vec!["wide"]);
    let narrow = vectors
        .search(&[1.0, 0.0], VectorKind::Passage, &scope, 10)
        .expect("search");
    assert_eq!(ids(&narrow), vec!["narrow"]);
    assert_eq!(
        vectors
            .search(&[1.0, 0.0, 0.0, 0.0], VectorKind::Passage, &scope, 10)
            .expect("search"),
        Vec::new(),
        "no table holds rows of this width"
    );
}

#[test]
fn tied_rows_are_ordered_by_id() {
    let dir = tempfile::TempDir::new().expect("tempdir");
    let vectors = open(&dir);
    let tied = (0..200)
        .rev()
        .map(|i| row(&format!("row-{i:03}"), VectorKind::Passage, vec![1.0, 0.0]))
        .collect::<Vec<_>>();
    vectors.write("model-a", &tied).expect("write");

    let hits = vectors
        .search(
            &[1.0, 0.0],
            VectorKind::Passage,
            &Scope::single(BOOK, None),
            3,
        )
        .expect("search");
    assert_eq!(ids(&hits), vec!["row-000", "row-001", "row-002"]);
}

#[test]
fn a_row_without_a_vector_is_refused_and_changes_nothing() {
    let dir = tempfile::TempDir::new().expect("tempdir");
    let vectors = open(&dir);
    vectors
        .write("model-a", &[row("kept", VectorKind::Passage, vec![1.0])])
        .expect("write");

    let error = vectors
        .write(
            "model-b",
            &[
                row("kept", VectorKind::Passage, vec![1.0]),
                row("empty", VectorKind::Passage, Vec::new()),
            ],
        )
        .expect_err("a row without a vector");
    assert_eq!(error.to_string(), "row empty has no vector");

    assert_eq!(vectors.model().expect("model"), "model-a");
    assert_eq!(vectors.counts().expect("counts"), (1, 0));
}
