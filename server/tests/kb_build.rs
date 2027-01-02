//! Building a knowledge layer with a scripted model.

mod common;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use axum::body::Body;
use futures_util::future::BoxFuture;
use libris_server::books::import;
use libris_server::config::Config;
use libris_server::kb::{self, BuildOptions};
use libris_server::llm::{Embedded, GenerateRequest, Generated, Llm, LlmError, Provider, Usage};
use libris_server::state::AppState;
use libris_server::store::graph::GraphQuery;
use libris_server::store::model::KbVersion;
use libris_server::store::scope::Scope;
use libris_server::store::snapshot::SnapshotStore;
use serde_json::json;
use tempfile::TempDir;

/// Answers each extraction request from a script; embeds every text the same.
struct Scripted {
    replies: Mutex<VecDeque<String>>,
    embed_model: String,
}

impl Provider for Scripted {
    fn generate<'a>(
        &'a self,
        _request: &'a GenerateRequest,
    ) -> BoxFuture<'a, Result<Generated, LlmError>> {
        Box::pin(async move {
            let text = self
                .replies
                .lock()
                .expect("lock")
                .pop_front()
                .unwrap_or_else(|| "{}".to_owned());
            Ok(Generated {
                text,
                model: "scripted".to_owned(),
                usage: Usage::default(),
            })
        })
    }

    fn embed<'a>(&'a self, texts: &'a [String]) -> BoxFuture<'a, Result<Embedded, LlmError>> {
        Box::pin(async move {
            Ok(Embedded {
                vectors: texts
                    .iter()
                    .enumerate()
                    .map(|(index, _)| {
                        let mut vector = vec![0.0_f32; 8];
                        vector[index % 8] = 1.0;
                        vector
                    })
                    .collect(),
                model: self.embed_model.clone(),
                usage: Usage::default(),
            })
        })
    }

    fn embedding_model(&self) -> &str {
        &self.embed_model
    }
}

fn extraction_reply() -> String {
    json!({
        "entities": [
            {"name": "Old Tam", "kind": "person", "aliases": ["Tam"], "quote": "Old Tam kept the light"},
            {"name": "Corrow Point", "kind": "place", "aliases": [], "quote": "Corrow Point"}
        ],
        "relations": [
            {"from": "Old Tam", "to": "Corrow Point", "predicate": "located_in", "raw": "kept", "quote": "Old Tam kept the light at Corrow Point"}
        ]
    })
    .to_string()
}

fn state_with_llm(dir: &TempDir, replies: &[String]) -> AppState {
    let config = Config {
        data_dir: dir.path().to_path_buf(),
        bind: "127.0.0.1:0".parse().expect("addr"),
        web_dir: dir.path().join("web"),
        max_upload_mb: 16,
        canonical_origin: None,
        features_ai: true,
        llm: None,
    };
    let mut state = AppState::new(config).expect("state");
    let provider = Scripted {
        replies: Mutex::new(replies.iter().cloned().collect()),
        embed_model: "scripted-embed".to_owned(),
    };
    state.llm = Some(Llm::with_provider(Arc::new(provider), state.db.clone()));
    state
}

async fn book(state: &AppState) -> String {
    import::import(state, Body::from(epub_with(TEXT)), "Fallback".to_owned())
        .await
        .expect("import")
        .book
        .id
}

const TEXT: &str = "Old Tam kept the light at Corrow Point. Mira Voss commands the Halcyon.";

/// A one-chapter EPUB with a known sentence.
fn epub_with(text: &str) -> Vec<u8> {
    use std::io::Write as _;
    use zip::CompressionMethod;
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    let container = "<?xml version=\"1.0\"?>\
        <container version=\"1.0\" xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\">\
        <rootfiles><rootfile full-path=\"OEBPS/content.opf\" media-type=\"application/oebps-package+xml\"/></rootfiles></container>";
    let opf = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\
        <package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" unique-identifier=\"uid\">\
        <metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\
        <dc:identifier id=\"uid\">urn:uuid:kb-build</dc:identifier><dc:title>KB</dc:title>\
        <dc:language>en</dc:language>\
        <meta property=\"dcterms:modified\">2026-01-01T00:00:00Z</meta></metadata>\
        <manifest><item id=\"nav\" href=\"nav.xhtml\" media-type=\"application/xhtml+xml\" properties=\"nav\"/>\
        <item id=\"ch1\" href=\"ch1.xhtml\" media-type=\"application/xhtml+xml\"/></manifest>\
        <spine><itemref idref=\"ch1\"/></spine></package>";
    let nav = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\
        <html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\">\
        <head><title>Contents</title></head><body><nav epub:type=\"toc\"><ol>\
        <li><a href=\"ch1.xhtml\">One</a></li></ol></nav></body></html>";
    let chapter = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\
         <html xmlns=\"http://www.w3.org/1999/xhtml\"><head><title>One</title></head>\
         <body><h1>One</h1><p>{text}</p></body></html>"
    );

    let cursor = std::io::Cursor::new(Vec::new());
    let mut zip = ZipWriter::new(cursor);
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    zip.start_file("mimetype", stored).expect("mimetype");
    zip.write_all(b"application/epub+zip").expect("mimetype");
    for (name, body) in [
        ("META-INF/container.xml", container),
        ("OEBPS/content.opf", opf),
        ("OEBPS/nav.xhtml", nav),
        ("OEBPS/ch1.xhtml", chapter.as_str()),
    ] {
        zip.start_file(name, deflated).expect("entry");
        zip.write_all(body.as_bytes()).expect("write");
    }
    zip.finish().expect("finish").into_inner()
}

#[tokio::test]
async fn a_build_writes_a_snapshot_and_activates_it() {
    let dir = TempDir::new().expect("tempdir");
    let state = state_with_llm(&dir, &[extraction_reply()]);
    let book = book(&state).await;

    let estimate = kb::estimate(&state, &book).expect("estimate");
    assert_eq!(estimate.passages, 1);
    assert_eq!(estimate.extraction_calls, 1);
    assert_eq!(estimate.embedding_calls, 1);

    let report = kb::build(&state, &book, &BuildOptions::default())
        .await
        .expect("build");
    assert!(report.activated);
    assert_eq!(report.passages, 1);
    assert_eq!(report.extracted, 1);
    assert_eq!(report.failed, 0);
    assert_eq!(report.entities, 2);
    assert_eq!(report.edges, 1);
    assert_eq!(report.mentions, 2);
    assert_eq!(report.passage_vectors, 1);
    assert_eq!(report.entity_vectors, 2);

    let store = SnapshotStore::new(&state.config.data_dir, state.db.clone());
    assert_eq!(
        store.active(&book).expect("active"),
        KbVersion(report.version)
    );
    let manifest = store
        .manifest(&book, KbVersion(report.version))
        .expect("manifest")
        .expect("present");
    assert_eq!(manifest.entities, 2);
    assert_eq!(manifest.text_version, 1);

    let graph = store
        .open_graph(&book, KbVersion(report.version))
        .expect("open");
    let scope = Scope::single(book.clone(), Some(0));
    let neighbours = graph
        .run(
            &GraphQuery::Neighbours {
                entity: "entity:old-tam".into(),
                limit: 10,
            },
            &scope,
        )
        .expect("run");
    assert_eq!(neighbours.len(), 1);
    assert_eq!(neighbours[0].to, "entity:corrow-point");
    assert!(
        graph
            .entity(&"entity:corrow-point".to_owned(), &scope)
            .expect("entity")
            .is_some()
    );
}

#[tokio::test]
async fn a_rebuild_creates_a_new_version_and_rollback_returns() {
    let dir = TempDir::new().expect("tempdir");
    let state = state_with_llm(&dir, &[extraction_reply(), extraction_reply()]);
    let book = book(&state).await;
    let first = kb::build(&state, &book, &BuildOptions::default())
        .await
        .expect("first");
    let second = kb::build(&state, &book, &BuildOptions::default())
        .await
        .expect("second");
    assert_eq!(second.version, first.version + 1);

    let store = SnapshotStore::new(&state.config.data_dir, state.db.clone());
    assert_eq!(
        store.active(&book).expect("active"),
        KbVersion(second.version)
    );
    assert_eq!(
        store.rollback(&book).expect("rollback"),
        Some(KbVersion(first.version))
    );
    assert_eq!(
        store.active(&book).expect("active"),
        KbVersion(first.version)
    );
}

#[tokio::test]
async fn a_failed_extraction_leaves_the_previous_version_active() {
    let dir = TempDir::new().expect("tempdir");
    let state = state_with_llm(
        &dir,
        &[
            extraction_reply(),
            "not json".into(),
            "still not json".into(),
        ],
    );
    let book = book(&state).await;
    let first = kb::build(&state, &book, &BuildOptions::default())
        .await
        .expect("first");

    let error = kb::build(&state, &book, &BuildOptions::default()).await;
    assert!(error.is_err(), "no entity survived");
    let store = SnapshotStore::new(&state.config.data_dir, state.db.clone());
    assert_eq!(
        store.active(&book).expect("active"),
        KbVersion(first.version),
        "the previous snapshot still serves readers"
    );
}

#[tokio::test]
async fn extraction_drops_claims_the_passage_does_not_support() {
    let dir = TempDir::new().expect("tempdir");
    let reply = json!({
        "entities": [
            {"name": "Old Tam", "kind": "person", "aliases": [], "quote": "Old Tam kept the light"},
            {"name": "A Unicorn", "kind": "person", "aliases": [], "quote": "A Unicorn flew away"}
        ],
        "relations": []
    })
    .to_string();
    let state = state_with_llm(&dir, &[reply]);
    let book = book(&state).await;
    let report = kb::build(&state, &book, &BuildOptions::default())
        .await
        .expect("build");
    assert_eq!(report.entities, 1);
    assert_eq!(report.dropped_candidates, 1);
}

#[tokio::test]
async fn an_unknown_book_is_not_found() {
    let dir = TempDir::new().expect("tempdir");
    let state = state_with_llm(&dir, &[]);
    assert!(kb::estimate(&state, "nope").is_err());
    assert!(
        kb::build(&state, "nope", &BuildOptions::default())
            .await
            .is_err()
    );
}
