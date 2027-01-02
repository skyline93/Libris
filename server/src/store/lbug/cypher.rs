//! The only Cypher in the server.
//!
//! Every read is one of the statements below, with entity ids and the reader's
//! cap bound as parameters. Nothing here is built from a caller's text, and
//! no statement returns a relation or a mention past the cap.

use std::fmt::Display;

use lbug::{Connection, Value};

use crate::error::{AppError, Result};

/// What every statement that returns relations projects beside its ends.
///
/// A row is, in order: `from_id`, `to_id`, `rid`, `predicate`, `raw`,
/// `passage_id`, `section_index`, `quote`, `confidence`.
const EDGE_PROPERTIES: &str =
    "id(r) AS rid, r.predicate, r.raw, r.passage_id, r.section_index, r.quote, r.confidence";

/// The ends of a relation matched in the direction it is stored in.
const OUT_ENDS: &str = "a.id AS from_id, b.id AS to_id";

/// The ends of a relation matched against the direction it is stored in.
const IN_ENDS: &str = "b.id AS from_id, a.id AS to_id";

/// An undirected pattern binds a relation in the direction it was matched
/// in, so the two directions are asked for separately and the stored
/// direction is kept. The caller drops a relation that both halves return.
fn both_ways(out: &str, into: &str) -> String {
    format!("{out} UNION ALL {into}")
}

/// The relations of one entity, in either direction.
pub(super) fn around() -> String {
    let filter = "WHERE a.id = $entity AND r.section_index <= $cap";
    both_ways(
        &format!(
            "MATCH (a:Entity)-[r:REL]->(b:Entity) {filter} RETURN {OUT_ENDS}, {EDGE_PROPERTIES}"
        ),
        &format!(
            "MATCH (a:Entity)<-[r:REL]-(b:Entity) {filter} RETURN {IN_ENDS}, {EDGE_PROPERTIES}"
        ),
    )
}

/// The relations of one entity inside a range of sections.
pub(super) fn window() -> String {
    let filter = "WHERE a.id = $entity AND r.section_index >= $from \
         AND r.section_index <= $to AND r.section_index <= $cap";
    both_ways(
        &format!(
            "MATCH (a:Entity)-[r:REL]->(b:Entity) {filter} RETURN {OUT_ENDS}, {EDGE_PROPERTIES}"
        ),
        &format!(
            "MATCH (a:Entity)<-[r:REL]-(b:Entity) {filter} RETURN {IN_ENDS}, {EDGE_PROPERTIES}"
        ),
    )
}

/// The relations of the entities one hop away from an entity.
///
/// `mid` is reached through `$via` when one is given. A relation between two
/// first-hop entities comes back once per end.
pub(super) fn two_hop() -> String {
    let first = "MATCH (root:Entity)-[r1:REL]-(mid:Entity) WHERE root.id = $entity \
         AND r1.section_index <= $cap AND ($via IS NULL OR r1.predicate = $via) WITH DISTINCT mid";
    let second = "WHERE r.section_index <= $cap AND other.id <> $entity";
    both_ways(
        &format!(
            "{first} MATCH (mid)-[r:REL]->(other:Entity) {second} \
             RETURN mid.id AS from_id, other.id AS to_id, {EDGE_PROPERTIES}"
        ),
        &format!(
            "{first} MATCH (mid)<-[r:REL]-(other:Entity) {second} \
             RETURN other.id AS from_id, mid.id AS to_id, {EDGE_PROPERTIES}"
        ),
    )
}

/// Every relation with one predicate.
pub(super) fn by_predicate() -> String {
    format!(
        "MATCH (a:Entity)-[r:REL]->(b:Entity) WHERE r.predicate = $predicate \
         AND r.section_index <= $cap RETURN {OUT_ENDS}, {EDGE_PROPERTIES}"
    )
}

/// The relations of the entities that two entities have in common.
pub(super) fn shared() -> String {
    let common = "MATCH (l:Entity)-[r1:REL]-(c:Entity) WHERE l.id = $left \
         AND r1.section_index <= $cap WITH DISTINCT c \
         MATCH (rr:Entity)-[r2:REL]-(c) WHERE rr.id = $right AND r2.section_index <= $cap \
         WITH DISTINCT c";
    let ends = "WHERE r.section_index <= $cap \
         AND (o.id = $left OR o.id = $right OR c.id = $left OR c.id = $right)";
    both_ways(
        &format!(
            "{common} MATCH (c)-[r:REL]->(o:Entity) {ends} RETURN c.id AS from_id, o.id AS to_id, {EDGE_PROPERTIES}"
        ),
        &format!(
            "{common} MATCH (c)<-[r:REL]-(o:Entity) {ends} RETURN o.id AS from_id, c.id AS to_id, {EDGE_PROPERTIES}"
        ),
    )
}

/// Every relation between two entities of a set.
pub(super) fn among() -> String {
    format!(
        "MATCH (a:Entity)-[r:REL]->(b:Entity) WHERE a.id IN $ids AND b.id IN $ids \
         AND r.section_index <= $cap RETURN {OUT_ENDS}, {EDGE_PROPERTIES}"
    )
}

/// Whether the reader is allowed to know an entity exists.
const KNOWN: &str = "(EXISTS { MATCH (m:Mention) WHERE m.entity_id = e.id AND m.section_index <= $cap } \
     OR EXISTS { MATCH (e)-[r:REL]-() WHERE r.section_index <= $cap })";

/// Entities named by one of the wanted names or one of their aliases.
pub(super) fn named() -> String {
    format!(
        "UNWIND $names AS wanted MATCH (e:Entity) \
         WHERE list_contains(list_transform([e.name] + e.aliases, a -> lower(a)), wanted) \
         AND {KNOWN} RETURN DISTINCT e.id, e.name, e.kind ORDER BY e.id"
    )
}

/// Every entity the reader is allowed to know exists.
pub(super) fn entities() -> String {
    format!("MATCH (e:Entity) WHERE {KNOWN} RETURN e.id, e.name, e.kind ORDER BY e.id")
}

/// One entity, whatever the reader has read.
pub(super) const ENTITY: &str = "MATCH (e:Entity) WHERE e.id = $entity \
     RETURN e.id, e.book_id, e.name, e.kind, e.aliases, e.series_id, e.canonical_id";

/// The entities of a set the reader is allowed to know, in the order they
/// were written.
pub(super) fn entities_by_id() -> String {
    format!(
        "MATCH (e:Entity) WHERE e.id IN $ids AND {KNOWN} \
         RETURN e.id, e.book_id, e.name, e.kind, e.aliases, e.series_id, e.canonical_id ORDER BY e.ord"
    )
}

/// Where one entity is named.
pub(super) const MENTIONS: &str = "MATCH (m:Mention) WHERE m.entity_id = $entity AND m.section_index <= $cap \
     RETURN m.entity_id, m.passage_id, m.section_index, m.quote \
     ORDER BY m.section_index, m.passage_id, m.ord";

/// How many entities are stored.
pub(super) const COUNT_ENTITIES: &str = "MATCH (e:Entity) RETURN count(e)";

/// How many relations are stored.
pub(super) const COUNT_EDGES: &str = "MATCH ()-[r:REL]->() RETURN count(r)";

/// An engine failure as an application error.
pub(super) fn fail(code: &'static str, error: &impl Display) -> AppError {
    AppError::internal(code, error.to_string())
}

/// Run one statement and collect its rows.
pub(super) fn run(
    conn: &Connection<'_>,
    query: &str,
    params: Vec<(&str, Value)>,
) -> Result<Vec<Vec<Value>>> {
    let mut statement = conn
        .prepare(query)
        .map_err(|error| fail("graph_prepare", &error))?;
    let result = conn
        .execute(&mut statement, params)
        .map_err(|error| fail("graph_query", &error))?;
    result
        .map(|row| row.map_err(|error| fail("graph_row", &error)))
        .collect()
}

/// The single number a counting statement returns.
pub(super) fn count(conn: &Connection<'_>, query: &str) -> Result<usize> {
    let rows = run(conn, query, Vec::new())?;
    let value = rows
        .first()
        .and_then(|row| row.first())
        .ok_or_else(|| AppError::internal("graph_count", "a count returned no row"))?;
    match value {
        Value::Int64(count) => usize::try_from(*count)
            .map_err(|_| AppError::internal("graph_count", "a count is negative")),
        other => Err(AppError::internal(
            "graph_count",
            format!("a count is {other:?}"),
        )),
    }
}
