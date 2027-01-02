//! What the Ladybug engine does beyond the contract every engine shares.
#![cfg(feature = "backend-lbug")]

use libris_server::store::graph::Graph;
use libris_server::store::lbug::LbugGraph;
use libris_server::store::model::{Edge, Entity, EntityKind, GraphBatch, Predicate};
use libris_server::store::scope::Scope;

const BOOK: &str = "book-1";

fn batch() -> GraphBatch {
    let entity = |id: &str| Entity {
        id: id.to_owned(),
        book_id: BOOK.to_owned(),
        name: id.to_owned(),
        kind: EntityKind::Person,
        aliases: Vec::new(),
        series_id: None,
        canonical_id: None,
    };
    let edge = |from: &str, to: &str| Edge {
        from: from.to_owned(),
        to: to.to_owned(),
        predicate: Predicate::Knows,
        raw: "knows".to_owned(),
        passage_id: format!("{BOOK}:0:0"),
        section_index: 0,
        quote: format!("{from} knows {to}"),
        confidence: 1.0,
    };
    GraphBatch {
        entities: vec![entity("mira"), entity("tam")],
        mentions: Vec::new(),
        edges: vec![edge("mira", "tam")],
    }
}

fn graph(dir: &tempfile::TempDir) -> LbugGraph {
    LbugGraph::open(BOOK.to_owned(), &dir.path().join("graph.lbug")).expect("open")
}

#[test]
fn a_relation_that_names_no_entity_of_the_batch_is_refused() {
    let dir = tempfile::TempDir::new().expect("tempdir");
    let graph = graph(&dir);
    graph.write(&batch()).expect("write");

    let mut dangling = batch();
    dangling.edges[0].to = "nobody".to_owned();
    let error = graph.write(&dangling).expect_err("a dangling relation");
    assert_eq!(
        error.to_string(),
        "every relation must name two entities of the batch: 0 of 1 relations were stored"
    );

    assert_eq!(
        graph.counts().expect("counts"),
        (2, 1),
        "the previous contents stay in place"
    );
    let edges = graph
        .run(
            &libris_server::store::GraphQuery::Neighbours {
                entity: "mira".into(),
                limit: 10,
            },
            &Scope::single(BOOK, None),
        )
        .expect("run");
    assert_eq!(edges.len(), 1);
    assert_eq!(edges[0].to, "tam");
}

#[test]
fn a_large_snapshot_is_written_and_read_back() {
    let dir = tempfile::TempDir::new().expect("tempdir");
    let graph = graph(&dir);
    let entities = (0..5_000)
        .map(|i| Entity {
            id: format!("e{i}"),
            book_id: BOOK.to_owned(),
            name: format!("Entity {i}"),
            kind: EntityKind::Person,
            aliases: vec![format!("alias {i}")],
            series_id: None,
            canonical_id: None,
        })
        .collect::<Vec<_>>();
    let edges = (0..20_000)
        .map(|i| Edge {
            from: format!("e{}", i % 5_000),
            to: format!("e{}", (i * 7 + 1) % 5_000),
            predicate: Predicate::Knows,
            raw: "knows".to_owned(),
            passage_id: format!("{BOOK}:{}:0", i % 40),
            section_index: i % 40,
            quote: format!("relation {i}"),
            confidence: 1.0,
        })
        .collect::<Vec<_>>();
    let batch = GraphBatch {
        entities,
        mentions: Vec::new(),
        edges,
    };
    graph.write(&batch).expect("write");
    assert_eq!(graph.counts().expect("counts"), (5_000, 20_000));

    let seen = batch
        .edges
        .iter()
        .filter(|edge| edge.section_index <= 20)
        .flat_map(|edge| [edge.from.as_str(), edge.to.as_str()])
        .collect::<std::collections::HashSet<_>>();
    assert!(seen.len() < 5_000, "some entities only appear later");
    assert_eq!(
        graph
            .entities(&Scope::single(BOOK, Some(20)))
            .expect("entities")
            .len(),
        seen.len(),
        "only the entities related to in the first half are known"
    );
    assert_eq!(
        graph
            .entity(&"e3".to_owned(), &Scope::single(BOOK, None))
            .expect("entity")
            .expect("card")
            .edges
            .len(),
        8,
    );
}
