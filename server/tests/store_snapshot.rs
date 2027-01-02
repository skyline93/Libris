//! Building, sealing, switching and rolling back a knowledge-base snapshot.

mod common;

use axum::body::Body;
use common::{fixture_epub, state};
use libris_server::books::import;
use libris_server::state::AppState;
use libris_server::store::Catalog;
use libris_server::store::model::{
    Edge, Entity, EntityKind, GraphBatch, KbVersion, Predicate, VectorKind, VectorRow,
};
use libris_server::store::snapshot::Manifest;
use libris_server::store::{SnapshotStore, sqlite::SqliteCatalog};
use tempfile::TempDir;

async fn book(state: &AppState) -> String {
    import::import(state, Body::from(fixture_epub()), "Fallback".to_owned())
        .await
        .expect("import")
        .book
        .id
}

fn batch(book: &str) -> GraphBatch {
    GraphBatch {
        entities: vec![Entity {
            id: "tam".to_owned(),
            book_id: book.to_owned(),
            name: "Old Tam".to_owned(),
            kind: EntityKind::Person,
            aliases: Vec::new(),
            series_id: None,
            canonical_id: None,
        }],
        mentions: Vec::new(),
        edges: vec![Edge {
            from: "tam".to_owned(),
            to: "tam".to_owned(),
            predicate: Predicate::Knows,
            raw: "knows".to_owned(),
            passage_id: format!("{book}:0:0"),
            section_index: 0,
            quote: "Tam knows himself".to_owned(),
            confidence: 0.5,
        }],
    }
}

fn rows(book: &str) -> Vec<VectorRow> {
    vec![VectorRow {
        id: format!("{book}:0:0"),
        kind: VectorKind::Passage,
        book_id: book.to_owned(),
        section_index: 0,
        seq: 0,
        vector: vec![1.0, 0.0],
        entity_ids: vec!["tam".to_owned()],
    }]
}

/// Build one version: write both engines, then seal.
fn build(store: &SnapshotStore, book: &str) -> KbVersion {
    let version = store.begin(book).expect("begin");
    store
        .open_graph(book, version)
        .expect("open")
        .write(&batch(book))
        .expect("write graph");
    store
        .open_vectors(book, version)
        .expect("open")
        .write("model-a", &rows(book))
        .expect("write vectors");
    let manifest = Manifest::describe(book, version, 1, &batch(book), "model-a", &rows(book));
    store.seal(&manifest).expect("seal");
    version
}

#[tokio::test]
async fn a_sealed_version_becomes_the_active_one() {
    let dir = TempDir::new().expect("tempdir");
    let state = state(&dir);
    let book = book(&state).await;
    let store = SnapshotStore::new(&state.config.data_dir, state.db.clone());

    assert_eq!(store.active(&book).expect("active"), KbVersion::NONE);
    let version = build(&store, &book);
    assert_eq!(
        store.active(&book).expect("active"),
        KbVersion::NONE,
        "not until activated"
    );
    store.activate(&book, version).expect("activate");

    assert_eq!(store.active(&book).expect("active"), version);
    let manifest = store
        .manifest(&book, version)
        .expect("manifest")
        .expect("present");
    assert_eq!(manifest.entities, 1);
    assert_eq!(manifest.passage_vectors, 1);
    assert_eq!(manifest.embed_model, "model-a");
    assert_eq!(manifest.text_version, 1);
    assert_eq!(
        SqliteCatalog::new(state.db.clone())
            .active_kb(&book)
            .expect("pointer"),
        version
    );
    assert_eq!(
        store.rollback(&book).expect("rollback"),
        None,
        "nothing was superseded"
    );
}

#[tokio::test]
async fn an_unsealed_or_mismatched_version_never_becomes_active() {
    let dir = TempDir::new().expect("tempdir");
    let state = state(&dir);
    let book = book(&state).await;
    let store = SnapshotStore::new(&state.config.data_dir, state.db.clone());
    let first = build(&store, &book);
    store.activate(&book, first).expect("activate");

    let second = store.begin(&book).expect("begin");
    assert!(store.activate(&book, second).is_err(), "no manifest yet");

    store
        .open_graph(&book, second)
        .expect("open")
        .write(&batch(&book))
        .expect("write graph");
    let manifest = Manifest::describe(&book, second, 1, &batch(&book), "model-a", &rows(&book));
    assert!(
        store.seal(&manifest).is_err(),
        "the vectors were never written"
    );
    assert!(store.activate(&book, second).is_err());

    assert_eq!(store.active(&book).expect("active"), first);
    assert_eq!(
        store
            .open_graph(&book, first)
            .expect("open")
            .counts()
            .expect("counts"),
        (1, 1)
    );
}

#[tokio::test]
async fn a_new_version_supersedes_the_old_one_and_can_be_rolled_back() {
    let dir = TempDir::new().expect("tempdir");
    let state = state(&dir);
    let book = book(&state).await;
    let store = SnapshotStore::new(&state.config.data_dir, state.db.clone());
    let first = build(&store, &book);
    store.activate(&book, first).expect("activate");
    let second = build(&store, &book);
    assert_eq!(second, KbVersion(first.0 + 1));
    store.activate(&book, second).expect("activate");
    assert_eq!(store.active(&book).expect("active"), second);

    assert_eq!(store.rollback(&book).expect("rollback"), Some(first));
    assert_eq!(store.active(&book).expect("active"), first);
    assert_eq!(store.rollback(&book).expect("rollback"), Some(second));
    assert_eq!(store.active(&book).expect("active"), second);
}

#[tokio::test]
async fn a_damaged_active_snapshot_degrades_to_no_knowledge_layer() {
    let dir = TempDir::new().expect("tempdir");
    let state = state(&dir);
    let book = book(&state).await;
    let store = SnapshotStore::new(&state.config.data_dir, state.db.clone());
    let version = build(&store, &book);
    store.activate(&book, version).expect("activate");

    let manifest = store
        .dir(&book, version)
        .expect("dir")
        .join("manifest.json");
    std::fs::write(&manifest, "{ not json").expect("damage");
    assert_eq!(store.active(&book).expect("active"), KbVersion::NONE);
    assert_eq!(
        SqliteCatalog::new(state.db.clone())
            .active_kb(&book)
            .expect("pointer"),
        version,
        "the pointer is unchanged; the snapshot store is what reports the damage"
    );

    std::fs::remove_file(&manifest).expect("remove");
    assert_eq!(store.active(&book).expect("active"), KbVersion::NONE);
}

#[tokio::test]
async fn pruning_removes_old_versions_but_never_the_active_one() {
    let dir = TempDir::new().expect("tempdir");
    let state = state(&dir);
    let book = book(&state).await;
    let store = SnapshotStore::new(&state.config.data_dir, state.db.clone());
    let first = build(&store, &book);
    store.activate(&book, first).expect("activate");
    let second = build(&store, &book);
    store.activate(&book, second).expect("activate");
    let building = store.begin(&book).expect("begin");

    let conn = state.db.conn().expect("conn");
    conn.execute(
        "UPDATE kb_versions SET created_at = 0 WHERE book_id = ?1 AND version = ?2",
        rusqlite::params![book, first.0],
    )
    .expect("age");
    drop(conn);

    assert_eq!(store.prune(&book, 0).expect("prune"), 1);
    assert!(!store.dir(&book, first).expect("dir").exists());
    assert!(store.dir(&book, second).expect("dir").exists());
    assert!(store.dir(&book, building).expect("dir").exists());
    assert_eq!(store.active(&book).expect("active"), second);
}

#[tokio::test]
async fn a_book_id_that_is_not_a_plain_token_is_refused() {
    let dir = TempDir::new().expect("tempdir");
    let state = state(&dir);
    let store = SnapshotStore::new(&state.config.data_dir, state.db.clone());
    assert!(store.begin("../escape").is_err());
    assert!(store.begin("").is_err());
    assert!(
        store.begin("no-such-book").is_err(),
        "an unknown book has no versions"
    );
}
