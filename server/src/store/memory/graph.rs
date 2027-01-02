//! The graph engine on adjacency lists.

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::RwLock;

use super::file;
use crate::error::Result;
use crate::store::graph::{Graph, GraphQuery, Subgraph};
use crate::store::model::{
    BookId, Edge, EntityCard, EntityId, EntityRef, GraphBatch, Mention, Predicate,
};
use crate::store::scope::Scope;

/// One book's graph snapshot, held in memory and stored as JSON.
pub struct MemoryGraph {
    book: BookId,
    path: PathBuf,
    data: RwLock<GraphBatch>,
}

impl MemoryGraph {
    /// Open the snapshot stored at `path`, or an empty one.
    ///
    /// # Errors
    ///
    /// Returns an error when the file exists but cannot be read.
    pub fn open(book: BookId, path: PathBuf) -> Result<Self> {
        let data = file::read::<GraphBatch>(&path)?.unwrap_or_default();
        Ok(Self {
            book,
            path,
            data: RwLock::new(data),
        })
    }

    fn edges<'a>(&self, data: &'a GraphBatch, scope: &Scope) -> Vec<&'a Edge> {
        let mut edges = data
            .edges
            .iter()
            .filter(|edge| scope.sees(&self.book, edge.section_index))
            .collect::<Vec<_>>();
        edges.sort_by_key(|edge| {
            (
                edge.section_index,
                edge.passage_id.as_str(),
                edge.from.as_str(),
                edge.to.as_str(),
                edge.predicate.as_str(),
            )
        });
        edges
    }

    fn mentions<'a>(&self, data: &'a GraphBatch, scope: &Scope) -> Vec<&'a Mention> {
        let mut mentions = data
            .mentions
            .iter()
            .filter(|mention| scope.sees(&self.book, mention.section_index))
            .collect::<Vec<_>>();
        mentions.sort_by_key(|mention| (mention.section_index, mention.passage_id.as_str()));
        mentions
    }

    /// Whether the reader is allowed to know the entity exists.
    fn knows(&self, data: &GraphBatch, id: &str, scope: &Scope) -> bool {
        self.mentions(data, scope)
            .iter()
            .any(|mention| mention.entity_id == id)
            || self
                .edges(data, scope)
                .iter()
                .any(|edge| edge.from == id || edge.to == id)
    }

    /// Entities directly linked to one, optionally only through a predicate.
    fn adjacent(edges: &[&Edge], id: &str, via: Option<Predicate>) -> BTreeSet<String> {
        edges
            .iter()
            .filter(|edge| via.is_none_or(|via| edge.predicate == via))
            .filter_map(|edge| {
                if edge.from == id {
                    Some(edge.to.clone())
                } else if edge.to == id {
                    Some(edge.from.clone())
                } else {
                    None
                }
            })
            .collect()
    }

    /// Edges with at least one end in a set.
    fn incident<'a>(edges: &[&'a Edge], ids: &BTreeSet<String>) -> Vec<&'a Edge> {
        edges
            .iter()
            .copied()
            .filter(|edge| ids.contains(&edge.from) || ids.contains(&edge.to))
            .collect()
    }

    fn around<'a>(edges: &[&'a Edge], id: &str) -> Vec<&'a Edge> {
        Self::incident(edges, &BTreeSet::from([id.to_owned()]))
    }
}

impl Graph for MemoryGraph {
    fn write(&self, batch: &GraphBatch) -> Result<()> {
        file::write(&self.path, batch)?;
        *self.data.write().expect("graph lock") = batch.clone();
        Ok(())
    }

    fn entities_named(&self, names: &[String], scope: &Scope) -> Result<Vec<EntityRef>> {
        let data = self.data.read().expect("graph lock");
        let wanted = names
            .iter()
            .map(|name| name.trim().to_lowercase())
            .filter(|name| !name.is_empty())
            .collect::<HashSet<_>>();
        let mut found = data
            .entities
            .iter()
            .filter(|entity| {
                wanted.contains(&entity.name.to_lowercase())
                    || entity
                        .aliases
                        .iter()
                        .any(|alias| wanted.contains(&alias.to_lowercase()))
            })
            .filter(|entity| self.knows(&data, &entity.id, scope))
            .map(|entity| EntityRef {
                id: entity.id.clone(),
                name: entity.name.clone(),
                kind: entity.kind.clone(),
            })
            .collect::<Vec<_>>();
        found.sort_by(|left, right| left.id.cmp(&right.id));
        Ok(found)
    }

    fn entities(&self, scope: &Scope) -> Result<Vec<EntityRef>> {
        let data = self.data.read().expect("graph lock");
        let mut found = data
            .entities
            .iter()
            .filter(|entity| self.knows(&data, &entity.id, scope))
            .map(|entity| EntityRef {
                id: entity.id.clone(),
                name: entity.name.clone(),
                kind: entity.kind.clone(),
            })
            .collect::<Vec<_>>();
        found.sort_by(|left, right| left.id.cmp(&right.id));
        Ok(found)
    }

    fn entity(&self, id: &EntityId, scope: &Scope) -> Result<Option<EntityCard>> {
        let data = self.data.read().expect("graph lock");
        let Some(entity) = data.entities.iter().find(|entity| entity.id == *id) else {
            return Ok(None);
        };
        if !self.knows(&data, id, scope) {
            return Ok(None);
        }
        Ok(Some(EntityCard {
            entity: entity.clone(),
            mentions: self
                .mentions(&data, scope)
                .into_iter()
                .filter(|mention| mention.entity_id == *id)
                .cloned()
                .collect(),
            edges: Self::around(&self.edges(&data, scope), id)
                .into_iter()
                .cloned()
                .collect(),
        }))
    }

    fn run(&self, query: &GraphQuery, scope: &Scope) -> Result<Vec<Edge>> {
        let data = self.data.read().expect("graph lock");
        let edges = self.edges(&data, scope);
        Ok(match query {
            GraphQuery::Neighbours { entity, limit } => Self::around(&edges, entity)
                .into_iter()
                .take(*limit)
                .cloned()
                .collect(),
            GraphQuery::AcrossBooks { entity } => {
                Self::around(&edges, entity).into_iter().cloned().collect()
            }
            GraphQuery::TwoHop { entity, via, limit } => {
                let first = Self::adjacent(&edges, entity, *via);
                Self::incident(&edges, &first)
                    .into_iter()
                    .filter(|edge| edge.from != *entity && edge.to != *entity)
                    .take(*limit)
                    .cloned()
                    .collect()
            }
            GraphQuery::ByPredicate { predicate, limit } => edges
                .iter()
                .filter(|edge| edge.predicate == *predicate)
                .take(*limit)
                .copied()
                .cloned()
                .collect(),
            GraphQuery::SharedNeighbours { left, right } => {
                let common = Self::adjacent(&edges, left, None)
                    .intersection(&Self::adjacent(&edges, right, None))
                    .cloned()
                    .collect::<BTreeSet<_>>();
                let ends = BTreeSet::from([left.clone(), right.clone()]);
                Self::incident(&edges, &common)
                    .into_iter()
                    .filter(|edge| {
                        (ends.contains(&edge.from) || ends.contains(&edge.to))
                            && (common.contains(&edge.from) || common.contains(&edge.to))
                    })
                    .cloned()
                    .collect()
            }
            GraphQuery::ChapterWindow {
                entity,
                from_section,
                to_section,
            } => Self::around(&edges, entity)
                .into_iter()
                .filter(|edge| {
                    edge.section_index >= *from_section && edge.section_index <= *to_section
                })
                .cloned()
                .collect(),
            GraphQuery::PathBetween { from, to, max_hops } => path(&edges, from, to, *max_hops),
        })
    }

    fn subgraph(&self, root: &EntityId, depth: u8, scope: &Scope) -> Result<Subgraph> {
        let data = self.data.read().expect("graph lock");
        let edges = self.edges(&data, scope);
        let mut reached = BTreeSet::from([root.clone()]);
        let mut frontier = reached.clone();
        for _ in 0..depth {
            let next = frontier
                .iter()
                .flat_map(|id| Self::adjacent(&edges, id, None))
                .filter(|id| !reached.contains(id))
                .collect::<BTreeSet<_>>();
            reached.extend(next.iter().cloned());
            frontier = next;
            if frontier.is_empty() {
                break;
            }
        }
        Ok(Subgraph {
            root: root.clone(),
            entities: data
                .entities
                .iter()
                .filter(|entity| reached.contains(&entity.id))
                .cloned()
                .collect(),
            edges: edges
                .iter()
                .filter(|edge| reached.contains(&edge.from) && reached.contains(&edge.to))
                .copied()
                .cloned()
                .collect(),
        })
    }

    fn counts(&self) -> Result<(usize, usize)> {
        let data = self.data.read().expect("graph lock");
        Ok((data.entities.len(), data.edges.len()))
    }
}

/// The edges of one shortest path between two entities, undirected.
fn path(edges: &[&Edge], from: &str, to: &str, max_hops: u8) -> Vec<Edge> {
    if from == to || max_hops == 0 {
        return Vec::new();
    }
    let mut previous: HashMap<String, (&Edge, String)> = HashMap::new();
    let mut seen = HashSet::from([from.to_owned()]);
    let mut queue = VecDeque::from([(from.to_owned(), 0_u8)]);
    while let Some((current, hops)) = queue.pop_front() {
        if hops >= max_hops {
            continue;
        }
        let mut next = edges
            .iter()
            .filter_map(|edge| {
                if edge.from == current {
                    Some((edge, edge.to.as_str()))
                } else if edge.to == current {
                    Some((edge, edge.from.as_str()))
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        next.sort_by_key(|(_, other)| *other);
        for (edge, other) in next {
            if !seen.insert(other.to_owned()) {
                continue;
            }
            previous.insert(other.to_owned(), (edge, current.clone()));
            if other == to {
                let mut walked = Vec::new();
                let mut node = to.to_owned();
                while let Some((edge, before)) = previous.get(&node) {
                    walked.push((*edge).clone());
                    node = before.clone();
                }
                walked.reverse();
                return walked;
            }
            queue.push_back((other.to_owned(), hops + 1));
        }
    }
    Vec::new()
}
