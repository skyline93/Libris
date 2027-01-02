//! The graph engine: entities and the relations between them.
//!
//! Queries are templates with slots, never text. A model chooses a template
//! and fills in entity ids; the engine binds every value and applies the
//! reader's scope, so no query can name a passage the reader has not reached.

use serde::{Deserialize, Serialize};

use super::model::{Edge, EntityCard, EntityId, EntityRef, GraphBatch};
use super::scope::Scope;
use crate::error::Result;

/// One graph query. The variants are the only shapes that exist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "template", rename_all = "snake_case")]
pub enum GraphQuery {
    /// Relations of one entity, in either direction.
    Neighbours {
        /// The entity.
        entity: EntityId,
        /// Most edges to return.
        limit: usize,
    },
    /// Relations of the entities one hop away from an entity.
    TwoHop {
        /// The entity to start from.
        entity: EntityId,
        /// Only take the first hop through this predicate.
        #[serde(default)]
        via: Option<super::model::Predicate>,
        /// Most edges to return.
        limit: usize,
    },
    /// How two entities are connected.
    PathBetween {
        /// Where the path starts.
        from: EntityId,
        /// Where the path ends.
        to: EntityId,
        /// Longest path to consider.
        max_hops: u8,
    },
    /// Every relation with one predicate.
    ByPredicate {
        /// The predicate.
        predicate: super::model::Predicate,
        /// Most edges to return.
        limit: usize,
    },
    /// Relations with the entities that two entities have in common.
    SharedNeighbours {
        /// First entity.
        left: EntityId,
        /// Second entity.
        right: EntityId,
    },
    /// Relations of an entity across every book in scope. Reserved: a
    /// snapshot holds one book, so today this answers for that book alone.
    AcrossBooks {
        /// The entity.
        entity: EntityId,
    },
    /// Relations of an entity inside a range of chapters.
    ChapterWindow {
        /// The entity.
        entity: EntityId,
        /// First section, inclusive.
        from_section: i64,
        /// Last section, inclusive.
        to_section: i64,
    },
}

/// Entities and relations around one entity.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Subgraph {
    /// The entity the walk started from.
    pub root: EntityId,
    /// Entities reached within the depth, including the root.
    pub entities: Vec<super::model::Entity>,
    /// Relations between them.
    pub edges: Vec<Edge>,
}

/// One immutable graph snapshot of one book.
///
/// A handle is bound to a book and a version; the version is what the
/// directory it was opened from is named. Every read takes a [`Scope`] and
/// returns nothing from outside it: an edge or mention past the reader's
/// position is dropped, and an entity with no visible mention or relation is
/// not returned at all.
///
/// Edges come back ordered by `(section_index, passage_id, from, to,
/// predicate)`, so two engines built on the same snapshot answer alike.
pub trait Graph: Send + Sync {
    /// Replace the snapshot's contents.
    ///
    /// # Errors
    ///
    /// Returns an error when the batch cannot be stored.
    fn write(&self, batch: &GraphBatch) -> Result<()>;

    /// Entities whose name or one of whose aliases matches, within the scope,
    /// ordered by id.
    /// # Errors
    ///
    /// Returns an error when the snapshot cannot be read.
    fn entities_named(&self, names: &[String], scope: &Scope) -> Result<Vec<EntityRef>>;

    /// Every entity with at least one visible mention or relation, ordered by
    /// id, within the scope.
    ///
    /// # Errors
    ///
    /// Returns an error when the snapshot cannot be read.
    fn entities(&self, scope: &Scope) -> Result<Vec<EntityRef>>;

    /// What the graph knows about one entity, within the scope.
    ///
    /// # Errors
    ///
    /// Returns an error when the snapshot cannot be read.
    fn entity(&self, id: &EntityId, scope: &Scope) -> Result<Option<EntityCard>>;

    /// Run one query template.
    ///
    /// # Errors
    ///
    /// Returns an error when the snapshot cannot be read.
    fn run(&self, query: &GraphQuery, scope: &Scope) -> Result<Vec<Edge>>;

    /// Entities and relations within `depth` hops of a root.
    ///
    /// # Errors
    ///
    /// Returns an error when the snapshot cannot be read.
    fn subgraph(&self, root: &EntityId, depth: u8, scope: &Scope) -> Result<Subgraph>;

    /// Number of entities and edges stored.
    ///
    /// # Errors
    ///
    /// Returns an error when the snapshot cannot be read.
    fn counts(&self) -> Result<(usize, usize)>;
}
