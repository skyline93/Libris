//! Semantic entity resolution.
//!
//! Exact names, aliases and unique subsets are handled by [`Resolver`]. This
//! module handles the rest: names spelled differently that mean the same
//! person. Two names merge only when
//!
//! - their embeddings are each other's unique best match, by a clear margin,
//!   and
//! - their similarity is at or above [`MERGE_THRESHOLD`], or it is in the
//!   boundary band and the model answers yes.
//!
//! An ambiguous match never merges. A wrong merge is worse than a duplicate:
//! a duplicate lowers recall, a wrong merge puts one character's deeds in
//! another's file.
//!
//! [`Resolver`]: super::resolve::Resolver

use rusqlite::Connection;
use serde::Deserialize;

use super::resolve::Resolver;
use crate::error::Result;
use crate::llm::{GenerateRequest, Message, ModelRole};
use crate::state::AppState;
use crate::store::model::EntityId;

/// At or above this cosine similarity, names merge without asking.
pub const MERGE_THRESHOLD: f32 = 0.94;
/// Below this, names are not candidates for the boundary question.
pub const BOUNDARY_LOW: f32 = 0.86;
/// How much better the best match must be than the second best.
pub const MARGIN: f32 = 0.02;

/// One entity as the exact pass left it.
#[derive(Debug, Clone)]
pub struct Group {
    /// Id the exact pass assigned.
    pub id: EntityId,
    /// The name the group is represented by.
    pub name: String,
    /// Every name in the group.
    pub members: Vec<String>,
    /// Embedding of the representative name.
    pub vector: Vec<f32>,
    /// A passage that mentions the entity, for the boundary question.
    pub quote: String,
}

/// A pair of groups that are each other's unique best match.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pair {
    /// Index into the group list.
    pub left: usize,
    /// Index into the group list.
    pub right: usize,
    /// Cosine similarity.
    pub score: f32,
}

/// What resolution did.
#[derive(Debug, Clone, Copy, Default, serde::Serialize)]
pub struct Resolution {
    /// Groups merged.
    pub merged: usize,
    /// Boundary questions asked.
    pub asked: usize,
    /// Boundary questions answered yes.
    pub confirmed: usize,
}

/// Merge groups whose names the classifier says are one entity.
///
/// `groups` must be sorted by id so the survivor is deterministic.
///
/// # Errors
///
/// Returns an error only when the model endpoint itself fails; a missing or
/// unreadable answer counts as "not the same".
pub async fn merge(
    state: &AppState,
    resolver: &mut Resolver,
    groups: &[Group],
) -> Result<Resolution> {
    let mut resolution = Resolution::default();
    let pairs = mutual_pairs(groups);
    let mut merged = std::collections::HashSet::new();

    for pair in pairs {
        let left = &groups[pair.left];
        let right = &groups[pair.right];
        if merged.contains(&left.id) || merged.contains(&right.id) {
            continue;
        }
        let same = if pair.score >= MERGE_THRESHOLD {
            true
        } else if pair.score >= BOUNDARY_LOW {
            resolution.asked += 1;
            let answer = boundary(state, &left.name, &right.name, &left.quote).await?;
            if answer {
                resolution.confirmed += 1;
            }
            answer
        } else {
            false
        };
        if !same {
            continue;
        }
        // The smaller id survives, so a rebuild picks the same survivor
        // whatever order the passages arrived in.
        let (survivor, absorbed) = if left.id <= right.id {
            (left, right)
        } else {
            (right, left)
        };
        for member in &absorbed.members {
            resolver.merge(member, &survivor.id);
        }
        merged.insert(absorbed.id.clone());
        resolution.merged += 1;
    }
    Ok(resolution)
}

/// Pairs that are each other's unique best match and clear the margin.
///
/// At most one pair per group; sorted by score, best first.
#[must_use]
pub fn mutual_pairs(groups: &[Group]) -> Vec<Pair> {
    let bests = groups
        .iter()
        .map(|group| best_match(group, groups))
        .collect::<Vec<_>>();
    let mut pairs = Vec::new();
    for (index, best) in bests.iter().enumerate() {
        let Some((other, score)) = best else {
            continue;
        };
        if index >= *other {
            continue;
        }
        if let Some((back, back_score)) = bests[*other]
            && back == index
            && (back_score - score).abs() < 1e-5
        {
            pairs.push(Pair {
                left: index,
                right: *other,
                score: *score,
            });
        }
    }
    pairs.sort_by(|left, right| {
        right
            .score
            .partial_cmp(&left.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| left.left.cmp(&right.left))
    });
    pairs
}

/// The unique nearest neighbour above the floor, if there is one.
fn best_match(group: &Group, groups: &[Group]) -> Option<(usize, f32)> {
    let mut scores = groups
        .iter()
        .enumerate()
        .filter(|(_, candidate)| candidate.id != group.id)
        .map(|(index, candidate)| (index, cosine(&group.vector, &candidate.vector)))
        .collect::<Vec<_>>();
    scores.sort_by(|left, right| {
        right
            .1
            .partial_cmp(&left.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| left.0.cmp(&right.0))
    });
    let (best, score) = *scores.first()?;
    if score < BOUNDARY_LOW {
        return None;
    }
    if let Some((_, second)) = scores.get(1)
        && score - second < MARGIN
    {
        return None;
    }
    Some((best, score))
}

/// Whether two names refer to the same entity.
///
/// # Errors
///
/// Returns an error when the endpoint fails. The merge path treats that as
/// "not the same" after logging, because a missed merge is recoverable.
pub async fn boundary(state: &AppState, left: &str, right: &str, quote: &str) -> Result<bool> {
    let Some(llm) = state.llm.as_ref() else {
        return Ok(false);
    };
    let generated = llm
        .generate(GenerateRequest {
            role: ModelRole::Fast,
            stage: "entity_boundary".to_owned(),
            messages: vec![
                Message::system(
                    "You decide whether two names from one novel refer to the same person or thing.
                     Names are not merged on a guess: if the sample mention does not make it clear, answer false.
                     Reply with JSON only: {\"same\": true} or {\"same\": false}."
                        .to_owned(),
                ),
                Message::user(format!(
                    "A: {left}\nB: {right}\nSample mention: {quote}\nSame entity?"
                )),
            ],
            temperature: 0.0,
            json: true,
        })
        .await;
    let generated = match generated {
        Ok(generated) => generated,
        Err(error) => {
            tracing::warn!(%error, "entity boundary check failed; not merging");
            return Ok(false);
        }
    };
    Ok(parse_boundary(&generated.text).unwrap_or(false))
}

fn parse_boundary(text: &str) -> Option<bool> {
    #[derive(Deserialize)]
    struct Reply {
        #[serde(default)]
        same: Option<bool>,
    }
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    let reply: Reply = serde_json::from_str(&text[start..=end]).ok()?;
    reply.same
}

fn cosine(left: &[f32], right: &[f32]) -> f32 {
    if left.is_empty() || left.len() != right.len() {
        return 0.0;
    }
    let mut dot = 0.0;
    let mut left_norm = 0.0;
    let mut right_norm = 0.0;
    for (a, b) in left.iter().zip(right) {
        dot += a * b;
        left_norm += a * a;
        right_norm += b * b;
    }
    if left_norm == 0.0 || right_norm == 0.0 {
        return 0.0;
    }
    dot / (left_norm.sqrt() * right_norm.sqrt())
}

/// Group names that the exact pass kept separate, ready for merging.
///
/// `names` are `(name, vector)` in the order they were first seen; the first
/// name in a group represents it. Groups come back sorted by id.
#[must_use]
pub fn groups(
    conn: &Connection,
    book: &str,
    names: &[(String, Vec<f32>)],
    resolver: &Resolver,
) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    let mut index: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for (name, vector) in names {
        let Some(id) = resolver.id_of(name) else {
            continue;
        };
        if let Some(position) = index.get(id.as_str()).copied() {
            groups[position].members.push(name.clone());
            continue;
        }
        let quote = first_quote(conn, book, name).unwrap_or_default();
        index.insert(id.clone(), groups.len());
        groups.push(Group {
            id: id.clone(),
            name: name.clone(),
            members: vec![name.clone()],
            vector: vector.clone(),
            quote,
        });
    }
    groups.sort_by(|left, right| left.id.cmp(&right.id));
    groups
}

fn first_quote(conn: &Connection, book: &str, name: &str) -> Option<String> {
    conn.query_row(
        "SELECT p.text FROM passages p WHERE p.book_id = ?1 AND p.text LIKE ?2
         ORDER BY p.section_index, p.seq LIMIT 1",
        rusqlite::params![book, format!("%{name}%")],
        |row| row.get::<_, String>(0),
    )
    .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(id: &str, name: &str, vector: Vec<f32>) -> Group {
        Group {
            id: id.to_owned(),
            name: name.to_owned(),
            members: vec![name.to_owned()],
            vector,
            quote: String::new(),
        }
    }

    #[test]
    fn cosine_is_scale_free() {
        assert!((cosine(&[1.0, 0.0], &[2.0, 0.0]) - 1.0).abs() < 1e-6);
        assert!(cosine(&[1.0, 0.0], &[0.0, 1.0]).abs() < 1e-6);
        assert_eq!(cosine(&[1.0], &[1.0, 0.0]), 0.0);
    }

    #[test]
    fn a_clear_best_match_is_a_pair() {
        let groups = vec![
            group("entity:mira", "Mira Voss", vec![1.0, 0.0]),
            group("entity:captain", "Captain Voss", vec![0.99, 0.1]),
            group("entity:tam", "Old Tam", vec![0.0, 1.0]),
        ];
        let pairs = mutual_pairs(&groups);
        assert_eq!(pairs.len(), 1);
        assert_eq!((pairs[0].left, pairs[0].right), (0, 1));
        assert!(pairs[0].score >= MERGE_THRESHOLD);
    }

    #[test]
    fn an_ambiguous_best_match_is_not_a_pair() {
        let groups = vec![
            group("entity:a", "A", vec![1.0, 0.0]),
            group("entity:b", "B", vec![0.99, 0.0]),
            group("entity:c", "C", vec![0.98, 0.0]),
        ];
        assert_eq!(
            mutual_pairs(&groups),
            Vec::new(),
            "two candidates, no merge"
        );
    }

    #[test]
    fn a_distant_name_is_not_a_pair() {
        let groups = vec![
            group("entity:a", "A", vec![1.0, 0.0]),
            group("entity:b", "B", vec![0.0, 1.0]),
        ];
        assert_eq!(mutual_pairs(&groups), Vec::new());
    }

    #[test]
    fn only_one_direction_of_a_pair_is_reported() {
        let groups = vec![
            group("entity:a", "A", vec![1.0, 0.0]),
            group("entity:b", "B", vec![0.98, 0.1]),
        ];
        assert_eq!(mutual_pairs(&groups).len(), 1);
    }

    #[test]
    fn a_boundary_score_is_a_pair_but_below_the_merge_threshold() {
        let groups = vec![
            group("entity:a", "A", vec![1.0, 0.0]),
            group("entity:b", "B", vec![0.9, 0.45]),
        ];
        let pairs = mutual_pairs(&groups);
        assert_eq!(pairs.len(), 1);
        assert!(pairs[0].score < MERGE_THRESHOLD);
        assert!(pairs[0].score >= BOUNDARY_LOW);
    }

    #[test]
    fn the_boundary_parser_is_strict_about_json() {
        assert_eq!(parse_boundary("{\"same\": true}"), Some(true));
        assert_eq!(
            parse_boundary("```json\n{\"same\": false}\n```"),
            Some(false)
        );
        assert_eq!(parse_boundary("yes"), None);
        assert_eq!(parse_boundary("{}"), None);
    }
}
