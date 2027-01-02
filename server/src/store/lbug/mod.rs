//! The graph engine on Ladybug, an embedded property graph database.
//!
//! Cypher exists only inside this module: every read is one of the statements
//! in [`cypher`], with entity ids and the reader's cap bound as parameters, so
//! no query can name a passage the reader has not reached. A snapshot is one
//! database file holding two node tables and one relationship table.

mod cypher;
mod registry;
mod rows;
mod write;

use std::collections::HashSet;
use std::path::Path;
use std::sync::{Arc, Mutex};

use lbug::{Connection, Database, LogicalType, Value};

use super::graph::{Graph, GraphQuery, Subgraph};
use super::model::{BookId, Edge, EntityCard, EntityId, EntityRef, GraphBatch, Mention};
use super::scope::Scope;
use super::walk;
use crate::error::Result;

/// One book's graph snapshot in a Ladybug database file.
pub struct LbugGraph {
    book: BookId,
    db: Arc<Database>,
    /// Held while a snapshot is replaced: one write at a time.
    writing: Mutex<()>,
}

impl LbugGraph {
    /// Open the snapshot stored at `path`, creating an empty one.
    ///
    /// # Errors
    ///
    /// Returns an error when the database cannot be opened.
    pub fn open(book: BookId, path: &Path) -> Result<Self> {
        Ok(Self {
            book,
            db: registry::open(path)?,
            writing: Mutex::new(()),
        })
    }

    /// Close the handle this process holds on a snapshot that is about to be
    /// deleted.
    pub fn release(path: &Path) {
        registry::release(path);
    }

    /// A connection is cheap, so each call takes a fresh one.
    fn connect(&self) -> Result<Connection<'_>> {
        Connection::new(&self.db).map_err(|error| cypher::fail("graph_connect", &error))
    }

    /// The highest section the scope lets the reader see, or `None` when the
    /// book is not in scope at all.
    fn cap(&self, scope: &Scope) -> Option<i64> {
        scope
            .books()
            .contains(&self.book)
            .then(|| scope.cap(&self.book).unwrap_or(i64::MAX))
    }
}

/// The relations a statement matches, each once, in edge order.
fn edges(conn: &Connection<'_>, statement: &str, params: Vec<(&str, Value)>) -> Result<Vec<Edge>> {
    let rows = cypher::run(conn, statement, params)?;
    let mut seen = HashSet::new();
    let mut edges = Vec::with_capacity(rows.len());
    for values in &rows {
        let row = rows::Row(values);
        if seen.insert(row.relation(2)?) {
            edges.push(rows::edge(&row)?);
        }
    }
    walk::sort_edges(&mut edges);
    Ok(edges)
}

/// The relations of one entity the reader can see, in edge order.
fn around(conn: &Connection<'_>, entity: &str, cap: i64) -> Result<Vec<Edge>> {
    edges(
        conn,
        &cypher::around(),
        vec![("entity", rows::text(entity)), ("cap", Value::Int64(cap))],
    )
}

/// The same relations, each with the entity at its other end.
fn touching(conn: &Connection<'_>, entity: &str, cap: i64) -> Result<Vec<(Edge, EntityId)>> {
    Ok(around(conn, entity, cap)?
        .into_iter()
        .map(|edge| {
            let other = if edge.from == entity {
                edge.to.clone()
            } else {
                edge.from.clone()
            };
            (edge, other)
        })
        .collect())
}

impl Graph for LbugGraph {
    fn write(&self, batch: &GraphBatch) -> Result<()> {
        write::replace(self, batch)
    }

    fn entities_named(&self, names: &[String], scope: &Scope) -> Result<Vec<EntityRef>> {
        let Some(cap) = self.cap(scope) else {
            return Ok(Vec::new());
        };
        let wanted = names
            .iter()
            .map(|name| name.trim().to_lowercase())
            .filter(|name| !name.is_empty())
            .collect::<Vec<_>>();
        if wanted.is_empty() {
            return Ok(Vec::new());
        }
        let conn = self.connect()?;
        let rows = cypher::run(
            &conn,
            &cypher::named(),
            vec![("names", rows::texts(wanted)), ("cap", Value::Int64(cap))],
        )?;
        rows.iter()
            .map(|values| rows::entity_ref(&rows::Row(values)))
            .collect()
    }

    fn entities(&self, scope: &Scope) -> Result<Vec<EntityRef>> {
        let Some(cap) = self.cap(scope) else {
            return Ok(Vec::new());
        };
        let conn = self.connect()?;
        let rows = cypher::run(&conn, &cypher::entities(), vec![("cap", Value::Int64(cap))])?;
        rows.iter()
            .map(|values| rows::entity_ref(&rows::Row(values)))
            .collect()
    }

    fn entity(&self, id: &EntityId, scope: &Scope) -> Result<Option<EntityCard>> {
        let Some(cap) = self.cap(scope) else {
            return Ok(None);
        };
        let conn = self.connect()?;
        let Some(entity) = cypher::run(
            &conn,
            cypher::ENTITY,
            vec![("entity", rows::text(id.as_str()))],
        )?
        .first()
        .map(|values| rows::entity(&rows::Row(values)))
        .transpose()?
        else {
            return Ok(None);
        };
        let mentions = cypher::run(
            &conn,
            cypher::MENTIONS,
            vec![
                ("entity", rows::text(id.as_str())),
                ("cap", Value::Int64(cap)),
            ],
        )?
        .iter()
        .map(|values| rows::mention(&rows::Row(values)))
        .collect::<Result<Vec<Mention>>>()?;
        let edges = around(&conn, id, cap)?;
        if mentions.is_empty() && edges.is_empty() {
            return Ok(None);
        }
        Ok(Some(EntityCard {
            entity,
            mentions,
            edges,
        }))
    }

    fn run(&self, query: &GraphQuery, scope: &Scope) -> Result<Vec<Edge>> {
        let Some(cap) = self.cap(scope) else {
            return Ok(Vec::new());
        };
        let conn = self.connect()?;
        let capped = || ("cap", Value::Int64(cap));
        let edges = match query {
            GraphQuery::Neighbours { entity, limit } => around(&conn, entity, cap)?
                .into_iter()
                .take(*limit)
                .collect(),
            GraphQuery::AcrossBooks { entity } => around(&conn, entity, cap)?,
            GraphQuery::TwoHop { entity, via, limit } => edges(
                &conn,
                &cypher::two_hop(),
                vec![
                    ("entity", rows::text(entity.as_str())),
                    capped(),
                    (
                        "via",
                        via.map_or(Value::Null(LogicalType::String), |via| {
                            rows::text(via.as_str())
                        }),
                    ),
                ],
            )?
            .into_iter()
            .take(*limit)
            .collect(),
            GraphQuery::ByPredicate { predicate, limit } => edges(
                &conn,
                &cypher::by_predicate(),
                vec![("predicate", rows::text(predicate.as_str())), capped()],
            )?
            .into_iter()
            .take(*limit)
            .collect(),
            GraphQuery::SharedNeighbours { left, right } => edges(
                &conn,
                &cypher::shared(),
                vec![
                    ("left", rows::text(left.as_str())),
                    ("right", rows::text(right.as_str())),
                    capped(),
                ],
            )?,
            GraphQuery::ChapterWindow {
                entity,
                from_section,
                to_section,
            } => edges(
                &conn,
                &cypher::window(),
                vec![
                    ("entity", rows::text(entity.as_str())),
                    ("from", Value::Int64(*from_section)),
                    ("to", Value::Int64(*to_section)),
                    capped(),
                ],
            )?,
            GraphQuery::PathBetween { from, to, max_hops } => {
                walk::shortest_path(from, to, *max_hops, |id| touching(&conn, id, cap))?
            }
        };
        Ok(edges)
    }

    fn subgraph(&self, root: &EntityId, depth: u8, scope: &Scope) -> Result<Subgraph> {
        let Some(cap) = self.cap(scope) else {
            return Ok(Subgraph {
                root: root.clone(),
                entities: Vec::new(),
                edges: Vec::new(),
            });
        };
        let conn = self.connect()?;
        let reached = walk::reachable(root, depth, |id| touching(&conn, id, cap))?;
        let ids = rows::texts(reached.into_iter().collect());
        let entities = cypher::run(
            &conn,
            &cypher::entities_by_id(),
            vec![("ids", ids.clone()), ("cap", Value::Int64(cap))],
        )?
        .iter()
        .map(|values| rows::entity(&rows::Row(values)))
        .collect::<Result<Vec<_>>>()?;
        let edges = edges(
            &conn,
            &cypher::among(),
            vec![("ids", ids), ("cap", Value::Int64(cap))],
        )?;
        Ok(Subgraph {
            root: root.clone(),
            entities,
            edges,
        })
    }

    fn counts(&self) -> Result<(usize, usize)> {
        let conn = self.connect()?;
        Ok((
            cypher::count(&conn, cypher::COUNT_ENTITIES)?,
            cypher::count(&conn, cypher::COUNT_EDGES)?,
        ))
    }
}
