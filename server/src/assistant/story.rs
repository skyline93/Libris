//! The visible part of the book's story map.
//!
//! Beat, summary and card text never reaches a prompt as a fact. Each item
//! points at a passage; this module resolves the visible items to those
//! passages, and the pipeline cites the passages like any other evidence.

use std::collections::{BTreeMap, HashSet};

use rusqlite::Connection;

use crate::books::passages::{self, Passage};
use crate::error::Result;
use crate::kb::storymap::{self, ChapterMap, EntityCardText};
use crate::store::graph::Graph;
use crate::store::model::{EntityRef, KbVersion};
use crate::store::scope::Scope;

/// How many recent chapters contribute beats.
const RECENT_CHAPTERS: usize = 2;

/// Passages a story map adds to a prompt.
#[derive(Debug, Clone, Default)]
pub struct StoryContext {
    /// Passages referenced by visible beats and card bullets.
    pub passages: Vec<Passage>,
    /// Beats that were visible.
    pub beats: usize,
    /// Card bullets that were visible.
    pub bullets: usize,
}

impl StoryContext {
    /// Whether nothing visible was found.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.passages.is_empty()
    }
}

/// Collect the visible story map for a reader.
///
/// `named` are entities the question mentions; their cards are read, and only
/// bullets from visible sections are kept.
///
/// # Errors
///
/// Returns an error when the maps or passages cannot be read.
pub fn context(
    conn: &Connection,
    book: &str,
    version: KbVersion,
    scope: &Scope,
    named: &[EntityRef],
) -> Result<StoryContext> {
    let mut passages_by_id: BTreeMap<String, Passage> = BTreeMap::new();
    let mut beats = 0;
    let mut bullets = 0;
    if !version.exists() {
        return Ok(StoryContext::default());
    }

    let chapters = storymap::all_chapters(conn, book, version)?;
    let visible = chapters
        .into_iter()
        .filter(|(section, _)| scope.sees(book, *section))
        .collect::<Vec<(i64, ChapterMap)>>();
    for (_, chapter) in visible.iter().rev().take(RECENT_CHAPTERS) {
        for beat in &chapter.beats {
            if beat.section_index > scope.cap(book).unwrap_or(i64::MAX) {
                continue;
            }
            beats += 1;
            if let Some(passage) = passages::get(conn, book, &beat.passage_id)? {
                passages_by_id.entry(passage.id.clone()).or_insert(passage);
            }
        }
    }

    let mut seen = HashSet::new();
    for entity in named {
        if !seen.insert(entity.id.clone()) {
            continue;
        }
        let Some(card) = storymap::entity_card(conn, book, version, &entity.id)? else {
            continue;
        };
        let _ = &card;
        for bullet in visible_card_bullets(&card, scope, book) {
            bullets += 1;
            if let Some(passage) = passages::get(conn, book, &bullet.passage_id)? {
                passages_by_id.entry(passage.id.clone()).or_insert(passage);
            }
        }
    }

    let mut passages = passages_by_id.into_values().collect::<Vec<_>>();
    passages.sort_by_key(|passage| (passage.section_index, passage.seq));
    Ok(StoryContext {
        passages,
        beats,
        bullets,
    })
}

/// Entities the question names, from the snapshot's entities and aliases.
///
/// # Errors
///
/// Returns an error when the graph cannot be read.
pub fn named_entities(graph: &dyn Graph, question: &str, scope: &Scope) -> Result<Vec<EntityRef>> {
    let question = question.to_lowercase();
    let mut named = Vec::new();
    for entity in graph.entities(scope)? {
        let card = graph.entity(&entity.id, scope)?;
        let Some(card) = card else { continue };
        let hit = std::iter::once(&card.entity.name)
            .chain(card.entity.aliases.iter())
            .any(|name| {
                let name = name.trim().to_lowercase();
                !name.is_empty() && question.contains(&name)
            });
        if hit {
            named.push(entity);
        }
    }
    Ok(named)
}

fn visible_card_bullets<'a>(
    card: &'a EntityCardText,
    scope: &Scope,
    book: &str,
) -> Vec<&'a crate::kb::storymap::CardBullet> {
    card.bullets
        .iter()
        .filter(|bullet| scope.sees(book, bullet.section_index))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kb::storymap::{Beat, CardBullet};

    #[test]
    fn only_visible_bullets_survive() {
        let card = EntityCardText {
            bullets: vec![
                CardBullet {
                    text: "kept the light".into(),
                    passage_id: "book:0:0".into(),
                    section_index: 0,
                    quote: "kept the light".into(),
                },
                CardBullet {
                    text: "signed the ledger".into(),
                    passage_id: "book:3:0".into(),
                    section_index: 3,
                    quote: "signed the ledger".into(),
                },
            ],
            model: "m".into(),
        };
        let scope = Scope::single("book", Some(1));
        let visible = visible_card_bullets(&card, &scope, "book");
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].section_index, 0);
    }

    #[test]
    fn a_beat_carries_its_own_section() {
        let beat = Beat {
            text: "the light went dark".into(),
            passage_id: "book:2:0".into(),
            section_index: 2,
            quote: "the light was dark".into(),
        };
        assert_eq!(beat.section_index, 2);
    }
}
