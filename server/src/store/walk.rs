//! Walks that every graph engine shares.
//!
//! A path and a neighbourhood must come out the same whichever engine holds
//! the snapshot, so the traversal is written once here. An engine supplies the
//! visible relations of one entity, in the snapshot's edge order; the memory
//! engine scans its adjacency lists and a native engine asks its database for
//! them one entity at a time.

use std::borrow::Borrow;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

use super::model::{Edge, EntityId};
use crate::error::Result;

/// The order every engine returns edges in.
fn edge_key(edge: &Edge) -> (i64, &str, &str, &str, &'static str) {
    (
        edge.section_index,
        edge.passage_id.as_str(),
        edge.from.as_str(),
        edge.to.as_str(),
        edge.predicate.as_str(),
    )
}

/// Sort edges into the order every engine returns them in.
pub(crate) fn sort_edges<E: Borrow<Edge>>(edges: &mut [E]) {
    edges.sort_by(|left, right| edge_key(left.borrow()).cmp(&edge_key(right.borrow())));
}

/// The relations touching one entity, with the entity at the other end.
///
/// A relation is returned once, in the order `edges` is in.
pub(crate) fn touching<'a>(edges: &[&'a Edge], id: &str) -> Vec<(&'a Edge, EntityId)> {
    edges
        .iter()
        .filter_map(|edge| {
            if edge.from == id {
                Some((*edge, edge.to.clone()))
            } else if edge.to == id {
                Some((*edge, edge.from.clone()))
            } else {
                None
            }
        })
        .collect()
}

/// The relations of one shortest path between two entities, undirected.
///
/// `neighbours` returns the visible relations touching an entity with the
/// entity at the other end. Ties go to the neighbour whose id sorts first, so
/// the path does not depend on the engine.
///
/// # Errors
///
/// Returns an error when the relations of an entity cannot be read.
pub(crate) fn shortest_path<R, F>(
    from: &str,
    to: &str,
    max_hops: u8,
    mut neighbours: F,
) -> Result<Vec<R>>
where
    R: Clone,
    F: FnMut(&str) -> Result<Vec<(R, EntityId)>>,
{
    if from == to || max_hops == 0 {
        return Ok(Vec::new());
    }
    let mut previous: HashMap<EntityId, (R, EntityId)> = HashMap::new();
    let mut seen = HashSet::from([from.to_owned()]);
    let mut queue = VecDeque::from([(from.to_owned(), 0_u8)]);
    while let Some((current, hops)) = queue.pop_front() {
        if hops >= max_hops {
            continue;
        }
        let mut next = neighbours(&current)?;
        next.sort_by(|left, right| left.1.cmp(&right.1));
        for (relation, other) in next {
            if !seen.insert(other.clone()) {
                continue;
            }
            previous.insert(other.clone(), (relation, current.clone()));
            if other == to {
                return Ok(walk_back(&previous, to));
            }
            queue.push_back((other, hops + 1));
        }
    }
    Ok(Vec::new())
}

/// The relations from `to` back to the start of the path.
fn walk_back<R: Clone>(previous: &HashMap<EntityId, (R, EntityId)>, to: &str) -> Vec<R> {
    let mut walked = Vec::new();
    let mut node = to.to_owned();
    while let Some((relation, before)) = previous.get(&node) {
        walked.push(relation.clone());
        node.clone_from(before);
    }
    walked.reverse();
    walked
}

/// Every entity within `depth` hops of a root, the root included.
///
/// # Errors
///
/// Returns an error when the relations of an entity cannot be read.
pub(crate) fn reachable<R, F>(
    root: &str,
    depth: u8,
    mut neighbours: F,
) -> Result<BTreeSet<EntityId>>
where
    F: FnMut(&str) -> Result<Vec<(R, EntityId)>>,
{
    let mut reached = BTreeSet::from([root.to_owned()]);
    let mut frontier = reached.clone();
    for _ in 0..depth {
        let mut next = BTreeSet::new();
        for id in &frontier {
            for (_, other) in neighbours(id)? {
                if !reached.contains(&other) {
                    next.insert(other);
                }
            }
        }
        reached.extend(next.iter().cloned());
        frontier = next;
        if frontier.is_empty() {
            break;
        }
    }
    Ok(reached)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::model::Predicate;

    fn edge(from: &str, to: &str) -> Edge {
        Edge {
            from: from.to_owned(),
            to: to.to_owned(),
            predicate: Predicate::Knows,
            raw: "knows".to_owned(),
            passage_id: "book:0:0".to_owned(),
            section_index: 0,
            quote: String::new(),
            confidence: 1.0,
        }
    }

    #[test]
    fn a_walk_finds_the_shortest_path_and_stops_at_the_hop_limit() {
        // Two paths of three hops; the neighbour that sorts first wins.
        let edges = [
            edge("a", "b"),
            edge("b", "c"),
            edge("c", "d"),
            edge("a", "e"),
            edge("e", "f"),
            edge("f", "d"),
        ];
        let all = edges.iter().collect::<Vec<_>>();
        let path = |from: &str, to: &str, hops| {
            shortest_path(from, to, hops, |id| Ok(touching(&all, id)))
                .expect("path")
                .into_iter()
                .map(|edge| (edge.from.as_str(), edge.to.as_str()))
                .collect::<Vec<_>>()
        };
        let expected = vec![("a", "b"), ("b", "c"), ("c", "d")];
        assert_eq!(path("a", "d", 4), expected);
        assert_eq!(path("a", "d", 3), expected);
        assert_eq!(path("a", "d", 2), Vec::<(&str, &str)>::new());
        assert_eq!(path("a", "d", 0), Vec::new());
        assert_eq!(path("a", "a", 3), Vec::new());
        assert_eq!(path("a", "z", 4), Vec::new());
    }

    #[test]
    fn a_walk_reaches_everything_within_its_depth() {
        let edges = [
            edge("a", "b"),
            edge("b", "c"),
            edge("c", "d"),
            edge("x", "y"),
        ];
        let all = edges.iter().collect::<Vec<_>>();
        let reached = |depth| reachable("a", depth, |id| Ok(touching(&all, id))).expect("reach");
        assert_eq!(reached(0), BTreeSet::from(["a".to_owned()]));
        assert_eq!(reached(1), BTreeSet::from(["a".to_owned(), "b".to_owned()]));
        assert_eq!(reached(9).len(), 4);
        assert!(
            reachable("nobody", 2, |_| Ok(Vec::<(&Edge, String)>::new()))
                .expect("reach")
                .contains("nobody")
        );
    }
}
