//! Reciprocal rank fusion of keyword and vector hits.
//!
//! RRF combines two ranked lists without trusting either score scale. A
//! passage that both methods found ranks above one that only one found, and a
//! strong but lone vector hit does not outrank a passage both agree on.

use std::collections::HashMap;

use crate::books::passages::Passage;

use super::retrieval::Hit;
use super::vectors::VectorHit;

/// Rank-smoothing constant from the RRF paper.
pub const RRF_K: f32 = 60.0;

/// A fused hit with the ranks it came from.
#[derive(Debug, Clone)]
pub struct Fused {
    /// The passage.
    pub passage: Passage,
    /// Fused score, higher is better.
    pub score: f32,
    /// One-based rank in the keyword list, when present.
    pub keyword_rank: Option<usize>,
    /// One-based rank in the vector list, when present.
    pub vector_rank: Option<usize>,
}

/// Fuse keyword and vector results, best first.
#[must_use]
pub fn fuse(keyword: &[Hit], vector: &[VectorHit], limit: usize) -> Vec<Fused> {
    let mut fused: HashMap<String, Fused> = HashMap::new();
    for (index, hit) in keyword.iter().enumerate() {
        let rank = index + 1;
        fused.insert(
            hit.passage.id.clone(),
            Fused {
                passage: hit.passage.clone(),
                score: reciprocal(rank),
                keyword_rank: Some(rank),
                vector_rank: None,
            },
        );
    }
    for (index, hit) in vector.iter().enumerate() {
        let rank = index + 1;
        fused
            .entry(hit.passage.id.clone())
            .and_modify(|entry| {
                entry.score += reciprocal(rank);
                entry.vector_rank = Some(rank);
            })
            .or_insert_with(|| Fused {
                passage: hit.passage.clone(),
                score: reciprocal(rank),
                keyword_rank: None,
                vector_rank: Some(rank),
            });
    }
    let mut hits = fused.into_values().collect::<Vec<_>>();
    hits.sort_by(|left, right| {
        right
            .score
            .partial_cmp(&left.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| left.passage.id.cmp(&right.passage.id))
    });
    hits.truncate(limit);
    hits
}

fn reciprocal(rank: usize) -> f32 {
    let rank = f32::from(u16::try_from(rank).unwrap_or(u16::MAX));
    1.0 / (RRF_K + rank)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn passage(id: &str) -> Passage {
        Passage {
            id: id.to_owned(),
            book_id: "b".to_owned(),
            section_index: 0,
            section_href: "c.xhtml".to_owned(),
            section_title: String::new(),
            seq: 0,
            char_start: 0,
            char_end: 1,
            text: id.to_owned(),
        }
    }

    #[test]
    fn agreement_beats_a_single_list() {
        let keyword = vec![
            Hit {
                passage: passage("a"),
                score: 5.0,
            },
            Hit {
                passage: passage("b"),
                score: 4.0,
            },
        ];
        let vector = vec![
            VectorHit {
                passage: passage("c"),
                score: 0.9,
            },
            VectorHit {
                passage: passage("b"),
                score: 0.8,
            },
        ];
        let fused = fuse(&keyword, &vector, 10);
        assert_eq!(fused[0].passage.id, "b");
        assert_eq!(fused[0].keyword_rank, Some(2));
        assert_eq!(fused[0].vector_rank, Some(2));
        assert_eq!(fused.len(), 3);
    }

    #[test]
    fn respects_the_limit_and_empty_lists() {
        assert!(fuse(&[], &[], 5).is_empty());
        let keyword = (0..10)
            .map(|index| Hit {
                passage: passage(&format!("p{index}")),
                score: 1.0,
            })
            .collect::<Vec<_>>();
        assert_eq!(fuse(&keyword, &[], 3).len(), 3);
    }
}
