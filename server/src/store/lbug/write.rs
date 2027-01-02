//! Replacing a snapshot's contents.
//!
//! A snapshot is replaced, never merged into: one transaction empties the
//! tables and fills them again, so a failed write leaves the previous
//! contents in place.

use std::sync::PoisonError;

use lbug::{Connection, LogicalType, Value};

use super::super::model::{Edge, Entity, GraphBatch, Mention};
use super::{LbugGraph, cypher, rows};
use crate::error::{AppError, Result};

/// Rows sent in one statement.
const CHUNK: usize = 2_000;

const CLEAR: [&str; 3] = [
    "MATCH ()-[r:REL]->() DELETE r",
    "MATCH (m:Mention) DELETE m",
    "MATCH (e:Entity) DETACH DELETE e",
];

const INSERT_ENTITIES: &str = "UNWIND $rows AS row CREATE (:Entity {id: row.id, book_id: row.book_id, \
     name: row.name, kind: row.kind, aliases: row.aliases, ord: row.ord, series_id: row.series_id, \
     canonical_id: row.canonical_id})";

const INSERT_MENTIONS: &str = "UNWIND $rows AS row CREATE (:Mention {entity_id: row.entity_id, \
     passage_id: row.passage_id, section_index: row.section_index, quote: row.quote, ord: row.ord})";

/// A relation is created only between two entities of the batch.
const INSERT_EDGES: &str = "UNWIND $rows AS row MATCH (a:Entity), (b:Entity) \
     WHERE a.id = row.from AND b.id = row.to \
     CREATE (a)-[:REL {predicate: row.predicate, raw: row.raw, passage_id: row.passage_id, \
     section_index: row.section_index, quote: row.quote, confidence: row.confidence}]->(b)";

/// Store `batch` as the whole content of the snapshot.
///
/// # Errors
///
/// Returns an error when the batch cannot be stored. A relation that names an
/// entity the batch does not hold is refused rather than dropped.
pub(super) fn replace(graph: &LbugGraph, batch: &GraphBatch) -> Result<()> {
    let _writing = graph.writing.lock().unwrap_or_else(PoisonError::into_inner);
    let conn = graph.connect()?;
    cypher::run(&conn, "BEGIN TRANSACTION", Vec::new())?;
    match fill(&conn, batch) {
        Ok(()) => cypher::run(&conn, "COMMIT", Vec::new()).map(|_| ()),
        Err(error) => {
            // A failed statement may already have ended the transaction.
            let _ = cypher::run(&conn, "ROLLBACK", Vec::new());
            Err(error)
        }
    }
}

fn fill(conn: &Connection<'_>, batch: &GraphBatch) -> Result<()> {
    for statement in CLEAR {
        cypher::run(conn, statement, Vec::new())?;
    }
    insert(
        conn,
        INSERT_ENTITIES,
        &[
            ("id", LogicalType::String),
            ("book_id", LogicalType::String),
            ("name", LogicalType::String),
            ("kind", LogicalType::String),
            (
                "aliases",
                LogicalType::List {
                    child_type: Box::new(LogicalType::String),
                },
            ),
            ("ord", LogicalType::Int64),
            ("series_id", LogicalType::String),
            ("canonical_id", LogicalType::String),
        ],
        &batch
            .entities
            .iter()
            .enumerate()
            .map(|(ord, entity)| entity_row(entity, ord))
            .collect::<Vec<_>>(),
    )?;
    insert(
        conn,
        INSERT_MENTIONS,
        &[
            ("entity_id", LogicalType::String),
            ("passage_id", LogicalType::String),
            ("section_index", LogicalType::Int64),
            ("quote", LogicalType::String),
            ("ord", LogicalType::Int64),
        ],
        &batch
            .mentions
            .iter()
            .enumerate()
            .map(|(ord, mention)| mention_row(mention, ord))
            .collect::<Vec<_>>(),
    )?;
    insert(
        conn,
        INSERT_EDGES,
        &[
            ("from", LogicalType::String),
            ("to", LogicalType::String),
            ("predicate", LogicalType::String),
            ("raw", LogicalType::String),
            ("passage_id", LogicalType::String),
            ("section_index", LogicalType::Int64),
            ("quote", LogicalType::String),
            ("confidence", LogicalType::Double),
        ],
        &batch.edges.iter().map(edge_row).collect::<Vec<_>>(),
    )?;

    let stored = cypher::count(conn, cypher::COUNT_EDGES)?;
    if stored != batch.edges.len() {
        return Err(AppError::conflict(
            "graph_dangling_edge",
            format!(
                "every relation must name two entities of the batch: \
                 {stored} of {} relations were stored",
                batch.edges.len()
            ),
        ));
    }
    Ok(())
}

/// Send rows to a statement that takes one list of structs.
fn insert(
    conn: &Connection<'_>,
    statement: &str,
    fields: &[(&str, LogicalType)],
    rows: &[Value],
) -> Result<()> {
    let row_type = LogicalType::Struct {
        fields: fields
            .iter()
            .map(|(name, ty)| ((*name).to_owned(), ty.clone()))
            .collect(),
    };
    for chunk in rows.chunks(CHUNK) {
        cypher::run(
            conn,
            statement,
            vec![("rows", Value::List(row_type.clone(), chunk.to_vec()))],
        )?;
    }
    Ok(())
}

fn field(name: &str, value: Value) -> (String, Value) {
    (name.to_owned(), value)
}

fn optional(value: Option<&String>) -> Value {
    value
        .cloned()
        .map_or(Value::Null(LogicalType::String), Value::String)
}

/// A row's position in its batch.
fn position(ord: usize) -> Value {
    Value::Int64(i64::try_from(ord).unwrap_or(i64::MAX))
}

fn entity_row(entity: &Entity, ord: usize) -> Value {
    Value::Struct(vec![
        field("id", rows::text(entity.id.as_str())),
        field("book_id", rows::text(entity.book_id.as_str())),
        field("name", rows::text(entity.name.as_str())),
        field("kind", rows::text(entity.kind.as_str())),
        field("aliases", rows::texts(entity.aliases.clone())),
        field("ord", position(ord)),
        field("series_id", optional(entity.series_id.as_ref())),
        field("canonical_id", optional(entity.canonical_id.as_ref())),
    ])
}

fn mention_row(mention: &Mention, ord: usize) -> Value {
    Value::Struct(vec![
        field("entity_id", rows::text(mention.entity_id.as_str())),
        field("passage_id", rows::text(mention.passage_id.as_str())),
        field("section_index", Value::Int64(mention.section_index)),
        field("quote", rows::text(mention.quote.as_str())),
        field("ord", position(ord)),
    ])
}

fn edge_row(edge: &Edge) -> Value {
    Value::Struct(vec![
        field("from", rows::text(edge.from.as_str())),
        field("to", rows::text(edge.to.as_str())),
        field("predicate", rows::text(edge.predicate.as_str())),
        field("raw", rows::text(edge.raw.as_str())),
        field("passage_id", rows::text(edge.passage_id.as_str())),
        field("section_index", Value::Int64(edge.section_index)),
        field("quote", rows::text(edge.quote.as_str())),
        field("confidence", Value::Double(f64::from(edge.confidence))),
    ])
}
