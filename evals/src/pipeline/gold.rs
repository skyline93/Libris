//! What a careful reader finds in a book, and how the model's findings are
//! matched against it.

use std::collections::HashMap;

use serde::Deserialize;

use libris_server::store::model::{Edge, Entity};

/// What the book contains.
#[derive(Debug, Clone, Deserialize)]
pub struct Gold {
    /// Fixture the gold belongs to.
    pub book: String,
    /// Entities the book names.
    #[serde(default)]
    pub entities: Vec<GoldEntity>,
    /// Relations the book states.
    #[serde(default)]
    pub relations: Vec<GoldRelation>,
    /// Events the book tells.
    #[serde(default)]
    pub beats: Vec<GoldBeat>,
    /// What a chapter is about.
    #[serde(default)]
    pub summaries: Vec<GoldSummary>,
}

/// An entity of the book.
#[derive(Debug, Clone, Deserialize)]
pub struct GoldEntity {
    /// Canonical name.
    pub name: String,
    /// Other names the text uses for it.
    #[serde(default)]
    pub aliases: Vec<String>,
}

/// A relation of the book.
#[derive(Debug, Clone, Deserialize)]
pub struct GoldRelation {
    /// Entity the relation starts at.
    pub from: String,
    /// Entity the relation ends at.
    pub to: String,
    /// Predicates the text supports.
    #[serde(default)]
    pub predicates: Vec<String>,
    /// Verb the text uses.
    #[serde(default)]
    pub raw: String,
    /// Quote that states it.
    #[serde(default)]
    pub quote: String,
}

/// An event of the book.
#[derive(Debug, Clone, Deserialize)]
pub struct GoldBeat {
    /// Chapter the event is in.
    pub section: i64,
    /// What happened.
    pub text: String,
    /// Phrases that mark it.
    #[serde(default)]
    pub phrases: Vec<String>,
}

/// What a chapter is about.
#[derive(Debug, Clone, Deserialize)]
pub struct GoldSummary {
    /// Chapter the summary is of.
    pub section: i64,
    /// Phrases it mentions.
    #[serde(default)]
    pub phrases: Vec<String>,
}

/// A name reduced to words, without case or punctuation.
#[must_use]
pub fn normalize(name: &str) -> String {
    let words = name
        .to_lowercase()
        .chars()
        .map(|ch| if ch.is_alphanumeric() { ch } else { ' ' })
        .collect::<String>();
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether an extracted name is the gold name, or names it.
fn names_match(extracted: &str, gold: &str) -> bool {
    let extracted = normalize(extracted);
    let gold = normalize(gold);
    !extracted.is_empty()
        && !gold.is_empty()
        && (extracted.contains(&gold) || gold.contains(&extracted))
}

/// Whether the extracted verb is the gold one.
fn mentions_verb(extracted: &str, gold: &str) -> bool {
    let extracted = normalize(extracted);
    let gold = normalize(gold);
    !gold.is_empty() && (extracted.contains(&gold) || gold.contains(&extracted))
}

/// The gold entities of a book, prepared for matching.
pub struct Index {
    gold: Gold,
    names: Vec<Vec<String>>,
}

impl Index {
    /// Prepare the gold of a book for matching.
    #[must_use]
    pub fn new(gold: Gold) -> Self {
        let names = gold
            .entities
            .iter()
            .map(|entity| {
                std::iter::once(entity.name.clone())
                    .chain(entity.aliases.iter().cloned())
                    .map(|name| normalize(&name))
                    .collect::<Vec<_>>()
            })
            .collect();
        Self { gold, names }
    }

    /// The gold of the book.
    #[must_use]
    pub fn gold(&self) -> &Gold {
        &self.gold
    }

    /// The gold entity an extracted entity names, if any.
    ///
    /// The longest match wins, so `the lamp` does not settle for `the
    /// far-side lamp` when `Corrow Point` is in the book too.
    #[must_use]
    pub fn entity_of(&self, entity: &Entity) -> Option<usize> {
        let mut best: Option<(usize, usize)> = None;
        for (index, names) in self.names.iter().enumerate() {
            if names.iter().any(|name| names_match(&entity.name, name)) {
                let length = names.iter().map(String::len).max().unwrap_or_default();
                if best.is_none_or(|(_, best_length)| length > best_length) {
                    best = Some((index, length));
                }
            }
        }
        best.map(|(index, _)| index)
    }

    /// The gold relation an extracted relation states, if any.
    ///
    /// The pair is compared in both directions; the result says whether the
    /// extracted relation runs the same way as the gold one.
    #[must_use]
    pub fn relation_of(&self, edge: &Edge, mapped: &HashMap<String, usize>) -> Option<usize> {
        let from = mapped.get(&edge.from).copied()?;
        let to = mapped.get(&edge.to).copied()?;
        for (index, relation) in self.gold.relations.iter().enumerate() {
            let (gold_from, gold_to) = (
                self.entity_index(&relation.from),
                self.entity_index(&relation.to),
            );
            let same_way = gold_from == Some(from) && gold_to == Some(to);
            let other_way = gold_from == Some(to) && gold_to == Some(from);
            if !(same_way || other_way) {
                continue;
            }
            // The pair alone is not the same fact: the relations of a book
            // often join the same two entities in different ways.
            let verb = &relation.raw;
            if !verb.is_empty() && !mentions_verb(&edge.raw, verb) {
                continue;
            }
            return Some(index);
        }
        None
    }

    /// The gold entity a gold name refers to.
    fn entity_index(&self, name: &str) -> Option<usize> {
        self.names
            .iter()
            .position(|names| names.iter().any(|candidate| names_match(name, candidate)))
    }

    /// The gold relation with an index.
    #[must_use]
    pub fn relation(&self, index: usize) -> &GoldRelation {
        &self.gold.relations[index]
    }

    /// Whether an extracted text mentions a gold phrase.
    #[must_use]
    pub fn mentions(text: &str, phrase: &str) -> bool {
        let text = normalize(text);
        let phrase = normalize(phrase);
        !phrase.is_empty() && text.contains(&phrase)
    }
}
