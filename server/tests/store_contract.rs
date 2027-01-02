//! The contract every graph and vector engine must satisfy.
//!
//! The same functions run against the memory engines today and against the
//! native engines when they are enabled, so a swap cannot change what a
//! snapshot answers.

use libris_server::store::graph::{Graph, GraphQuery};
use libris_server::store::model::{
    Edge, Entity, EntityId, EntityKind, GraphBatch, KbVersion, Mention, Predicate, VectorKind,
    VectorRow,
};
use libris_server::store::scope::Scope;
use libris_server::store::vectors::Vectors;

const BOOK: &str = "book-1";

/// Five entities over three chapters and seven relations.
fn batch() -> GraphBatch {
    let entity = |id: &str, name: &str, kind: EntityKind, aliases: &[&str]| Entity {
        id: id.to_owned(),
        book_id: BOOK.to_owned(),
        name: name.to_owned(),
        kind,
        aliases: aliases.iter().map(|alias| (*alias).to_owned()).collect(),
        series_id: None,
        canonical_id: None,
    };
    let mention = |id: &str, section: i64| Mention {
        entity_id: id.to_owned(),
        passage_id: format!("{BOOK}:{section}:0"),
        section_index: section,
        quote: format!("{id} is named here"),
    };
    let edge = |from: &str, to: &str, predicate: Predicate, section: i64| Edge {
        from: from.to_owned(),
        to: to.to_owned(),
        predicate,
        raw: predicate.as_str().to_owned(),
        passage_id: format!("{BOOK}:{section}:0"),
        section_index: section,
        quote: format!("{from} {predicate} {to}", predicate = predicate.as_str()),
        confidence: 0.9,
    };
    GraphBatch {
        entities: vec![
            entity("mira", "Mira Voss", EntityKind::Person, &["Captain Voss"]),
            entity("tam", "Old Tam", EntityKind::Person, &[]),
            entity("anselm", "Anselm Reid", EntityKind::Person, &[]),
            entity("light", "Corrow Point Light", EntityKind::Place, &[]),
            entity("halcyon", "Halcyon", EntityKind::Object, &["the cutter"]),
        ],
        mentions: vec![
            mention("mira", 0),
            mention("tam", 0),
            mention("light", 0),
            mention("halcyon", 0),
            mention("anselm", 1),
            mention("mira", 2),
            mention("tam", 2),
        ],
        edges: vec![
            edge("mira", "tam", Predicate::Knows, 0),
            edge("tam", "light", Predicate::LocatedIn, 0),
            edge("mira", "halcyon", Predicate::Owns, 0),
            edge("anselm", "mira", Predicate::Opposes, 1),
            edge("tam", "mira", Predicate::Helps, 2),
            edge("anselm", "tam", Predicate::Harms, 2),
            edge("mira", "anselm", Predicate::WorksFor, 2),
        ],
    }
}

fn scope(cap: i64) -> Scope {
    Scope::single(BOOK, Some(cap))
}

fn edges_of(edges: &[Edge]) -> Vec<(String, String, i64)> {
    edges
        .iter()
        .map(|edge| (edge.from.clone(), edge.to.clone(), edge.section_index))
        .collect()
}

fn pair(from: &str, to: &str, section: i64) -> (String, String, i64) {
    (from.to_owned(), to.to_owned(), section)
}

/// Everything a graph engine must do.
pub fn graph_contract(graph: &dyn Graph) {
    graph.write(&batch()).expect("write");
    assert_eq!(graph.counts().expect("counts"), (5, 7));
    containment(graph);
    neighbours_and_cards(graph);
    names(graph);
    templates(graph);
    walks(graph);
    another_book(graph);
    rewriting(graph);
}

/// A scope that does not hold the snapshot's book sees nothing of it.
fn another_book(graph: &dyn Graph) {
    let elsewhere = Scope::single("book-2", None);
    assert_eq!(
        graph
            .run(
                &GraphQuery::Neighbours {
                    entity: "mira".into(),
                    limit: 50,
                },
                &elsewhere,
            )
            .expect("run"),
        Vec::new()
    );
    assert_eq!(graph.entities(&elsewhere).expect("entities"), Vec::new());
    assert_eq!(
        graph
            .entities_named(&["Mira Voss".to_owned()], &elsewhere)
            .expect("named"),
        Vec::new()
    );
    assert_eq!(
        graph
            .entity(&"mira".to_owned(), &elsewhere)
            .expect("entity"),
        None
    );
    let alone = graph
        .subgraph(&"mira".to_owned(), 2, &elsewhere)
        .expect("subgraph");
    assert!(alone.entities.is_empty() && alone.edges.is_empty());
}

/// No template returns anything past the reader's position.
fn containment(graph: &dyn Graph) {
    for cap in 0..=2 {
        let queries = [
            GraphQuery::Neighbours {
                entity: "mira".into(),
                limit: 50,
            },
            GraphQuery::TwoHop {
                entity: "mira".into(),
                via: None,
                limit: 50,
            },
            GraphQuery::ByPredicate {
                predicate: Predicate::Helps,
                limit: 50,
            },
            GraphQuery::SharedNeighbours {
                left: "mira".into(),
                right: "tam".into(),
            },
            GraphQuery::AcrossBooks {
                entity: "mira".into(),
            },
            GraphQuery::ChapterWindow {
                entity: "mira".into(),
                from_section: 0,
                to_section: 9,
            },
            GraphQuery::PathBetween {
                from: "halcyon".into(),
                to: "light".into(),
                max_hops: 4,
            },
        ];
        for query in &queries {
            let edges = graph.run(query, &scope(cap)).expect("run");
            assert!(
                edges.iter().all(|edge| edge.section_index <= cap),
                "{query:?} at cap {cap} leaked: {:?}",
                edges_of(&edges)
            );
        }
    }
}

fn neighbours(
    graph: &dyn Graph,
    entity: &str,
    cap: i64,
    limit: usize,
) -> Vec<(String, String, i64)> {
    edges_of(
        &graph
            .run(
                &GraphQuery::Neighbours {
                    entity: entity.into(),
                    limit,
                },
                &scope(cap),
            )
            .expect("run"),
    )
}

/// Neighbours honour the scope and the limit; an unmet entity does not exist.
fn neighbours_and_cards(graph: &dyn Graph) {
    assert_eq!(
        neighbours(graph, "mira", 0, 10),
        vec![pair("mira", "halcyon", 0), pair("mira", "tam", 0)]
    );
    assert_eq!(
        neighbours(graph, "mira", 0, 1).len(),
        1,
        "the limit is honoured"
    );
    assert_eq!(
        neighbours(graph, "mira", 1, 10),
        vec![
            pair("mira", "halcyon", 0),
            pair("mira", "tam", 0),
            pair("anselm", "mira", 1)
        ]
    );
    assert_eq!(neighbours(graph, "nobody", 2, 10), Vec::new());

    let card = graph
        .entity(&"tam".to_owned(), &scope(0))
        .expect("entity")
        .expect("card");
    assert_eq!(card.entity.name, "Old Tam");
    assert!(
        card.mentions
            .iter()
            .all(|mention| mention.section_index == 0)
    );
    assert_eq!(card.edges.len(), 2);
    assert!(
        graph
            .entity(&"anselm".to_owned(), &scope(0))
            .expect("entity")
            .is_none()
    );
    assert!(
        graph
            .entity(&"anselm".to_owned(), &scope(1))
            .expect("entity")
            .is_some()
    );
    assert!(
        graph
            .entity(&"nobody".to_owned(), &scope(2))
            .expect("entity")
            .is_none()
    );
}

/// Names and aliases resolve, in id order, inside the scope.
fn names(graph: &dyn Graph) {
    let named = |names: &[&str], cap: i64| {
        graph
            .entities_named(
                &names
                    .iter()
                    .map(|name| (*name).to_owned())
                    .collect::<Vec<_>>(),
                &scope(cap),
            )
            .expect("named")
            .into_iter()
            .map(|found| found.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(named(&["old tam", "Captain Voss"], 2), vec!["mira", "tam"]);

    let listed = |cap: i64| {
        graph
            .entities(&scope(cap))
            .expect("entities")
            .into_iter()
            .map(|entity| entity.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(listed(0), vec!["halcyon", "light", "mira", "tam"]);
    assert_eq!(listed(2), vec!["anselm", "halcyon", "light", "mira", "tam"]);
    assert_eq!(named(&["anselm reid"], 0), Vec::<EntityId>::new());
    assert_eq!(named(&["the cutter"], 0), vec!["halcyon"]);
}

/// Each query template answers what its name says.
fn templates(graph: &dyn Graph) {
    let two_hop = graph
        .run(
            &GraphQuery::TwoHop {
                entity: "mira".into(),
                via: None,
                limit: 10,
            },
            &scope(2),
        )
        .expect("run");
    assert_eq!(
        edges_of(&two_hop),
        vec![pair("tam", "light", 0), pair("anselm", "tam", 2)]
    );

    let path = |max_hops: u8| {
        edges_of(
            &graph
                .run(
                    &GraphQuery::PathBetween {
                        from: "halcyon".into(),
                        to: "light".into(),
                        max_hops,
                    },
                    &scope(2),
                )
                .expect("run"),
        )
    };
    assert_eq!(
        path(3),
        vec![
            pair("mira", "halcyon", 0),
            pair("mira", "tam", 0),
            pair("tam", "light", 0)
        ]
    );
    assert_eq!(path(2), Vec::new(), "the path is three hops long");

    let helps = |cap: i64| {
        edges_of(
            &graph
                .run(
                    &GraphQuery::ByPredicate {
                        predicate: Predicate::Helps,
                        limit: 10,
                    },
                    &scope(cap),
                )
                .expect("run"),
        )
    };
    assert_eq!(helps(2).len(), 1);
    assert_eq!(helps(1), Vec::new());

    let shared = graph
        .run(
            &GraphQuery::SharedNeighbours {
                left: "mira".into(),
                right: "tam".into(),
            },
            &scope(2),
        )
        .expect("run");
    assert_eq!(
        edges_of(&shared),
        vec![
            pair("anselm", "mira", 1),
            pair("anselm", "tam", 2),
            pair("mira", "anselm", 2)
        ]
    );

    let window = graph
        .run(
            &GraphQuery::ChapterWindow {
                entity: "mira".into(),
                from_section: 1,
                to_section: 2,
            },
            &scope(2),
        )
        .expect("run");
    assert_eq!(
        edges_of(&window),
        vec![
            pair("anselm", "mira", 1),
            pair("mira", "anselm", 2),
            pair("tam", "mira", 2)
        ]
    );
}

/// A subgraph holds every relation between the entities it reached.
fn walks(graph: &dyn Graph) {
    let near = graph
        .subgraph(&"mira".to_owned(), 1, &scope(2))
        .expect("subgraph");
    assert_eq!(near.entities.len(), 4);
    assert_eq!(near.edges.len(), 6);
    let far = graph
        .subgraph(&"mira".to_owned(), 2, &scope(2))
        .expect("subgraph");
    assert_eq!(far.entities.len(), 5);
    assert_eq!(far.edges.len(), 7);
    let alone = graph
        .subgraph(&"nobody".to_owned(), 2, &scope(2))
        .expect("subgraph");
    assert!(alone.entities.is_empty() && alone.edges.is_empty());
    let unmet = graph
        .subgraph(&"anselm".to_owned(), 2, &scope(0))
        .expect("subgraph");
    assert!(
        unmet.entities.is_empty() && unmet.edges.is_empty(),
        "the reader has not met Anselm yet"
    );
}

/// A snapshot is replaced, never merged into.
fn rewriting(graph: &dyn Graph) {
    graph.write(&GraphBatch::default()).expect("rewrite");
    assert_eq!(graph.counts().expect("counts"), (0, 0));
    assert!(
        graph
            .entity(&"mira".to_owned(), &scope(2))
            .expect("entity")
            .is_none()
    );
}

fn rows() -> Vec<VectorRow> {
    let passage = |section: i64, vector: Vec<f32>, entities: &[&str]| VectorRow {
        id: format!("{BOOK}:{section}:0"),
        kind: VectorKind::Passage,
        book_id: BOOK.to_owned(),
        section_index: section,
        seq: 0,
        vector,
        entity_ids: entities.iter().map(|id| (*id).to_owned()).collect(),
    };
    let entity = |id: &str, section: i64, vector: Vec<f32>| VectorRow {
        id: id.to_owned(),
        kind: VectorKind::Entity,
        book_id: BOOK.to_owned(),
        section_index: section,
        seq: 0,
        vector,
        entity_ids: vec![id.to_owned()],
    };
    vec![
        passage(0, vec![1.0, 0.0, 0.0], &["mira", "tam"]),
        passage(1, vec![0.8, 0.6, 0.0], &["anselm"]),
        passage(2, vec![0.0, 1.0, 0.0], &["mira", "tam"]),
        entity("mira", 0, vec![1.0, 0.0, 0.0]),
        entity("anselm", 1, vec![0.0, 0.0, 1.0]),
    ]
}

/// Everything a vector engine must do.
pub fn vectors_contract(vectors: &dyn Vectors) {
    vectors.write("model-a", &rows()).expect("write");
    assert_eq!(vectors.model().expect("model"), "model-a");
    assert_eq!(vectors.counts().expect("counts"), (3, 2));

    let hits = |query: &[f32], kind: VectorKind, cap: i64, k: usize| {
        vectors
            .search(query, kind, &scope(cap), k)
            .expect("search")
            .into_iter()
            .map(|hit| (hit.id, hit.section_index))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        hits(&[1.0, 0.0, 0.0], VectorKind::Passage, 2, 10),
        vec![
            (format!("{BOOK}:0:0"), 0),
            (format!("{BOOK}:1:0"), 1),
            (format!("{BOOK}:2:0"), 2)
        ]
    );
    assert_eq!(
        hits(&[1.0, 0.0, 0.0], VectorKind::Passage, 0, 10),
        vec![(format!("{BOOK}:0:0"), 0)],
        "rows past the position are filtered by the engine"
    );
    assert_eq!(
        hits(&[1.0, 0.0, 0.0], VectorKind::Passage, 2, 1),
        vec![(format!("{BOOK}:0:0"), 0)]
    );
    assert_eq!(hits(&[1.0, 0.0], VectorKind::Passage, 2, 10), Vec::new());
    assert_eq!(
        hits(&[0.0, 0.0, 0.0], VectorKind::Passage, 2, 10),
        Vec::new()
    );
    assert_eq!(
        hits(&[1.0, 0.0, 0.0], VectorKind::Entity, 2, 10),
        vec![("mira".to_owned(), 0), ("anselm".to_owned(), 1)]
    );
    assert_eq!(
        hits(&[1.0, 0.0, 0.0], VectorKind::Entity, 0, 10),
        vec![("mira".to_owned(), 0)]
    );
    assert_eq!(
        hits(&[1.0, 0.0, 0.0], VectorKind::Passage, 2, 0),
        Vec::new()
    );
    assert_eq!(
        vectors
            .search(
                &[1.0, 0.0, 0.0],
                VectorKind::Passage,
                &Scope::single("book-2", None),
                10,
            )
            .expect("search"),
        Vec::new(),
        "a scope that does not hold the book sees nothing"
    );

    vectors.write("model-b", &rows()[..1]).expect("rewrite");
    assert_eq!(vectors.model().expect("model"), "model-b");
    assert_eq!(vectors.counts().expect("counts"), (1, 0));
    assert_eq!(hits(&[1.0, 0.0, 0.0], VectorKind::Passage, 2, 10).len(), 1);
}

#[tokio::test]
async fn the_memory_engines_satisfy_the_contract() {
    let dir = tempfile::TempDir::new().expect("tempdir");
    let graph = libris_server::store::memory::MemoryGraph::open(
        BOOK.to_owned(),
        dir.path().join("graph.json"),
    )
    .expect("open");
    let vectors = libris_server::store::memory::MemoryVectors::open(
        BOOK.to_owned(),
        dir.path().join("vectors.json"),
    )
    .expect("open");
    graph_contract(&graph);
    vectors_contract(&vectors);

    // The snapshot survives a reopen.
    graph.write(&batch()).expect("write");
    vectors.write("model-a", &rows()).expect("write");
    let reopened = libris_server::store::memory::MemoryGraph::open(
        BOOK.to_owned(),
        dir.path().join("graph.json"),
    )
    .expect("reopen");
    assert_eq!(reopened.counts().expect("counts"), (5, 7));
    let reopened = libris_server::store::memory::MemoryVectors::open(
        BOOK.to_owned(),
        dir.path().join("vectors.json"),
    )
    .expect("reopen");
    assert_eq!(reopened.model().expect("model"), "model-a");
}

#[cfg(feature = "backend-lbug")]
#[test]
fn the_ladybug_engine_satisfies_the_contract() {
    use libris_server::store::lbug::LbugGraph;

    let dir = tempfile::TempDir::new().expect("tempdir");
    let path = dir.path().join("graph.lbug");
    let graph = LbugGraph::open(BOOK.to_owned(), &path).expect("open");
    graph_contract(&graph);

    // The snapshot survives a reopen, and a second handle shares it.
    graph.write(&batch()).expect("write");
    drop(graph);
    let reopened = LbugGraph::open(BOOK.to_owned(), &path).expect("reopen");
    assert_eq!(reopened.counts().expect("counts"), (5, 7));
    let card = reopened
        .entity(&"mira".to_owned(), &scope(2))
        .expect("entity")
        .expect("card");
    assert_eq!(card.entity.aliases, vec!["Captain Voss"]);
    assert_eq!(card.mentions.len(), 2);
    assert_eq!(card.edges.len(), 5);
    let second = LbugGraph::open(BOOK.to_owned(), &path).expect("second handle");
    assert_eq!(second.counts().expect("counts"), (5, 7));
}

#[cfg(feature = "backend-lance")]
#[test]
fn the_lancedb_engine_satisfies_the_contract() {
    use libris_server::store::lance::LanceVectors;

    let dir = tempfile::TempDir::new().expect("tempdir");
    let path = dir.path().join("vectors.lance");
    let vectors = LanceVectors::open(BOOK.to_owned(), &path).expect("open");
    vectors_contract(&vectors);

    // The snapshot survives a reopen, and a second handle shares it.
    vectors.write("model-a", &rows()).expect("write");
    let reopened = LanceVectors::open(BOOK.to_owned(), &path).expect("reopen");
    assert_eq!(reopened.model().expect("model"), "model-a");
    assert_eq!(reopened.counts().expect("counts"), (3, 2));
    let hits = reopened
        .search(&[1.0, 0.0, 0.0], VectorKind::Passage, &scope(2), 10)
        .expect("search");
    assert_eq!(hits.len(), 3);
    assert_eq!(hits[0].entity_ids, vec!["mira", "tam"]);
}

#[test]
fn a_graph_query_is_a_template_with_slots() {
    let query: GraphQuery =
        serde_json::from_str(r#"{"template":"two_hop","entity":"mira","via":"knows","limit":5}"#)
            .expect("parse");
    assert_eq!(
        query,
        GraphQuery::TwoHop {
            entity: "mira".to_owned(),
            via: Some(Predicate::Knows),
            limit: 5
        }
    );
    let value = serde_json::to_value(&query).expect("serialize");
    assert_eq!(value["template"], "two_hop");
    assert!(serde_json::from_str::<GraphQuery>(r#"{"template":"MATCH (n) RETURN n"}"#).is_err());
}

#[test]
fn versions_order_and_compare() {
    assert!(KbVersion(2) > KbVersion(1));
    assert_eq!(KbVersion::NONE.0, 0);
}
