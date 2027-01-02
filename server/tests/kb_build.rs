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

    fn model_name(&self, _role: libris_server::llm::ModelRole) -> &'static str {
        "scripted"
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
    assert_eq!(
        estimate.embedding_calls, 2,
        "one passage batch and one name batch"
    );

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

// ---- story map ----------------------------------------------------------

/// Answers extraction from a queue and builds chapter/card replies from the
/// passage ids it was shown, so the replies do not depend on the book id.
struct StoryScripted {
    extraction: Mutex<VecDeque<String>>,
    embed_model: String,
}

impl Provider for StoryScripted {
    fn generate<'a>(
        &'a self,
        request: &'a GenerateRequest,
    ) -> BoxFuture<'a, Result<Generated, LlmError>> {
        Box::pin(async move {
            let system = request
                .messages
                .iter()
                .find(|message| message.role == "system")
                .map(|message| message.content.clone())
                .unwrap_or_default();
            let user = request
                .messages
                .iter()
                .rev()
                .find(|message| message.role == "user")
                .map(|message| message.content.clone())
                .unwrap_or_default();
            let text = if system.contains("You extract a knowledge graph") {
                self.extraction
                    .lock()
                    .expect("lock")
                    .pop_front()
                    .unwrap_or_else(|| "{}".to_owned())
            } else if system.contains("You map one chapter") {
                let (id, quote) = first_passage(&user);
                json!({
                    "beats": [{"text": "An event happens.", "passage_id": id, "quote": quote}],
                    "summary": "The chapter moves the story on."
                })
                .to_string()
            } else if system.contains("You write a character file") {
                let (id, quote) = first_passage(&user);
                json!({
                    "bullets": [{"text": "A fact about the person.", "passage_id": id, "quote": quote}]
                })
                .to_string()
            } else if system.contains("Choose at most one graph query") {
                let id = user
                    .split("Entities:\n")
                    .nth(1)
                    .and_then(|rest| rest.split(' ').next())
                    .unwrap_or_default();
                json!({ "template": "neighbours", "entity": id, "limit": 8 }).to_string()
            } else if system.contains("You answer questions about one book") {
                let (id, quote) = first_passage(&user);
                json!({
                    "refused": false,
                    "reason": null,
                    "claims": [{
                        "passage_id": id,
                        "quote": quote,
                        "claim": "The passage says something about the question."
                    }]
                })
                .to_string()
            } else {
                json!({ "results": [{ "index": 0, "supported": true }] }).to_string()
            };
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
                    .map(|text| {
                        // Distinct texts get unrelated vectors, so resolution
                        // never merges them by accident.
                        let mut vector = vec![0.0_f32; 4];
                        let bucket = text
                            .bytes()
                            .fold(0_usize, |acc, byte| acc + usize::from(byte))
                            % 4;
                        vector[bucket] = 1.0;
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

    fn model_name(&self, _role: libris_server::llm::ModelRole) -> &'static str {
        "scripted"
    }
}

fn first_passage(prompt: &str) -> (String, String) {
    let start = prompt.find('[').map_or(0, |index| index + 1);
    let end = prompt[start..]
        .find(']')
        .map_or(start, |index| start + index);
    let id = prompt[start..end].to_owned();
    let text = prompt[end + 1..].trim_start();
    let quote = text
        .split(['.', '。'])
        .next()
        .unwrap_or_default()
        .trim()
        .to_owned();
    (id, quote)
}

fn story_state(dir: &TempDir, reply: &str) -> AppState {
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
    state.llm = Some(Llm::with_provider(
        Arc::new(StoryScripted {
            extraction: Mutex::new(VecDeque::from([reply.to_owned()])),
            embed_model: "scripted-embed".to_owned(),
        }),
        state.db.clone(),
    ));
    state
}

#[tokio::test]
async fn a_story_map_keeps_only_verbatim_quotes() {
    use libris_server::kb::storymap;
    let dir = TempDir::new().expect("tempdir");
    let state = story_state(&dir, &extraction_reply());
    let book = book(&state).await;
    let report = kb::build(&state, &book, &BuildOptions::default())
        .await
        .expect("build");
    let version = KbVersion(report.version);
    let map = storymap::generate(&state, &book, version)
        .await
        .expect("map");
    assert_eq!(map.summaries, 1);
    assert_eq!(map.beats, 1);
    assert_eq!(map.cards, 2, "both entities get a card");
    assert_eq!(map.bullets, 2);

    let conn = state.db.conn().expect("conn");
    let chapters = storymap::all_chapters(&conn, &book, version).expect("maps");
    let chapter = chapters.get(&0).expect("chapter");
    assert_eq!(chapter.beats.len(), 1);
    assert!(chapter.beats[0].quote.contains("Old Tam kept the light"));
    assert_eq!(chapter.beats[0].section_index, 0);
    for id in ["entity:old-tam", "entity:corrow-point"] {
        let card = storymap::entity_card(&conn, &book, version, id)
            .expect("card")
            .expect("present");
        assert_eq!(card.bullets.len(), 1);
        assert_ne!(card.bullets[0].quote, "");
    }
}

#[tokio::test]
async fn visible_story_context_stops_at_the_reader_position() {
    use libris_server::assistant::story;
    let dir = TempDir::new().expect("tempdir");
    let state = story_state(&dir, &extraction_reply());
    let book = book(&state).await;
    let report = kb::build(&state, &book, &BuildOptions::default())
        .await
        .expect("build");
    let version = KbVersion(report.version);
    libris_server::kb::storymap::generate(&state, &book, version)
        .await
        .expect("map");

    let store = SnapshotStore::new(&state.config.data_dir, state.db.clone());
    let graph = store.open_graph(&book, version).expect("graph");
    let conn = state.db.conn().expect("conn");

    let visible = Scope::single(book.clone(), Some(0));
    let named = story::named_entities(graph.as_ref(), "Who is Old Tam?", &visible).expect("named");
    assert_eq!(named.len(), 1, "the alias is recognised");
    let context = story::context(&conn, &book, version, &visible, &named).expect("context");
    assert_eq!(context.beats, 1);
    assert_eq!(context.bullets, 1);
    assert_eq!(context.passages.len(), 1);

    let hidden = Scope::single(book.clone(), Some(-1));
    let named = story::named_entities(graph.as_ref(), "Who is Old Tam?", &hidden).expect("named");
    assert!(
        named.is_empty(),
        "an entity with no visible mention is unknown"
    );
    let context = story::context(&conn, &book, version, &hidden, &named).expect("context");
    assert_eq!(context.beats, 0);
    assert!(context.passages.is_empty());

    assert_eq!(graph.entities(&visible).expect("entities").len(), 2);
}

#[tokio::test]
async fn a_question_uses_the_graph_when_it_names_an_entity() {
    use libris_server::assistant::AskRequest;
    use libris_server::assistant::grounded;
    let dir = TempDir::new().expect("tempdir");
    let state = story_state(&dir, &extraction_reply());
    let book = book(&state).await;
    let report = kb::build(&state, &book, &BuildOptions::default())
        .await
        .expect("build");
    libris_server::kb::storymap::generate(&state, &book, KbVersion(report.version))
        .await
        .expect("map");

    let answer = grounded::answer(
        &state,
        AskRequest {
            book_id: book.clone(),
            question: "Who is Old Tam, and what does he guard?".to_owned(),
            selection: None,
        },
    )
    .await
    .expect("answer");
    assert!(answer.refusal.is_none(), "{:?}", answer.refusal);
    assert_eq!(answer.claims.len(), 1);
    assert_eq!(answer.claims[0].section_index, 0);
    assert!(
        answer.claims[0].uri.starts_with("libris://b/"),
        "a graph contribution still cites a passage"
    );
}

// ---- similarity resolution ----------------------------------------------

const NAMES_TEXT: &str = "Mira Voss met M. Voss at Corrow Point. Old Tam kept the light there.";

fn names_reply() -> String {
    json!({
        "entities": [
            {"name": "Mira Voss", "kind": "person", "aliases": [], "quote": "Mira Voss met"},
            {"name": "M. Voss", "kind": "person", "aliases": [], "quote": "met M. Voss"},
            {"name": "Old Tam", "kind": "person", "aliases": [], "quote": "Old Tam kept"}
        ],
        "relations": []
    })
    .to_string()
}

/// Embeds names near each other and answers boundary questions from a queue.
struct SimilarityScripted {
    extraction: String,
    boundary: Mutex<VecDeque<String>>,
    m_voss: Vec<f32>,
}

impl Provider for SimilarityScripted {
    fn generate<'a>(
        &'a self,
        request: &'a GenerateRequest,
    ) -> BoxFuture<'a, Result<Generated, LlmError>> {
        Box::pin(async move {
            let system = request
                .messages
                .iter()
                .find(|message| message.role == "system")
                .map(|message| message.content.clone())
                .unwrap_or_default();
            let text = if system.contains("You extract a knowledge graph") {
                self.extraction.clone()
            } else if system.contains("refer to the same person") {
                self.boundary
                    .lock()
                    .expect("lock")
                    .pop_front()
                    .unwrap_or_else(|| "{\"same\":false}".to_owned())
            } else {
                "{}".to_owned()
            };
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
                    .map(|text| {
                        if text.contains("M. Voss") {
                            self.m_voss.clone()
                        } else if text.contains("Mira") {
                            vec![1.0, 0.0, 0.0, 0.0]
                        } else {
                            vec![0.0, 1.0, 0.0, 0.0]
                        }
                    })
                    .collect(),
                model: "scripted-embed".to_owned(),
                usage: Usage::default(),
            })
        })
    }

    fn embedding_model(&self) -> &'static str {
        "scripted-embed"
    }

    fn model_name(&self, _role: libris_server::llm::ModelRole) -> &'static str {
        "scripted"
    }
}

fn similarity_state(dir: &TempDir, boundary: &[&str], m_voss: Vec<f32>) -> AppState {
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
    state.llm = Some(Llm::with_provider(
        Arc::new(SimilarityScripted {
            extraction: names_reply(),
            boundary: Mutex::new(boundary.iter().map(|answer| (*answer).to_owned()).collect()),
            m_voss,
        }),
        state.db.clone(),
    ));
    state
}

#[tokio::test]
async fn a_near_identical_name_merges_without_asking() {
    let dir = TempDir::new().expect("tempdir");
    let state = similarity_state(&dir, &[], vec![0.99, 0.1, 0.0, 0.0]);
    let book = import::import_bytes(&state, epub_with(NAMES_TEXT), "Names".to_owned())
        .await
        .expect("import")
        .book
        .id;
    let report = kb::build(&state, &book, &BuildOptions::default())
        .await
        .expect("build");
    assert_eq!(
        report.merged_similar, 1,
        "Mira Voss and M. Voss are one person"
    );
    assert_eq!(report.boundary_asked, 0);
    assert_eq!(report.entities, 2, "Mira and Old Tam");
}

#[tokio::test]
async fn a_boundary_name_merges_only_when_the_model_agrees() {
    let dir = TempDir::new().expect("tempdir");
    let state = similarity_state(&dir, &["{\"same\":true}"], vec![0.9, 0.45, 0.0, 0.0]);
    let book = import::import_bytes(&state, epub_with(NAMES_TEXT), "Names".to_owned())
        .await
        .expect("import")
        .book
        .id;
    let report = kb::build(&state, &book, &BuildOptions::default())
        .await
        .expect("build");
    assert_eq!(report.boundary_asked, 1);
    assert_eq!(report.merged_similar, 1);
    assert_eq!(report.entities, 2);

    let dir = TempDir::new().expect("tempdir");
    let state = similarity_state(&dir, &["{\"same\":false}"], vec![0.9, 0.45, 0.0, 0.0]);
    let book = import::import_bytes(&state, epub_with(NAMES_TEXT), "Names".to_owned())
        .await
        .expect("import")
        .book
        .id;
    let report = kb::build(&state, &book, &BuildOptions::default())
        .await
        .expect("build");
    assert_eq!(report.boundary_asked, 1);
    assert_eq!(report.merged_similar, 0);
    assert_eq!(report.entities, 3, "a no leaves both names separate");
}
