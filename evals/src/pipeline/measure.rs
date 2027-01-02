//! What the model found, measured against what the book holds.

use std::collections::{BTreeMap, HashMap};

use libris_server::kb::storymap::ChapterMap;
use libris_server::store::model::GraphBatch;

use super::Metric;
use super::gold::Index;

/// Whether a quote appears in the book, whitespace folded.
fn quoted(book_text: &str, quote: &str) -> bool {
    let fold = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    fold(book_text).contains(&fold(quote))
}

/// Measure what the model found against what the book holds.
pub(super) fn grade(
    index: &Index,
    batch: &GraphBatch,
    chapters: &BTreeMap<i64, ChapterMap>,
    book_text: &str,
) -> Vec<Metric> {
    let mapped = map_entities(index, batch);
    let mut metrics = entity_metrics(index, batch, gold_entities_found(index, batch));
    metrics.extend(relation_metrics(index, batch, &mapped, book_text));
    metrics.extend(story_metrics(index, chapters));
    metrics
}

/// The gold entity every extracted entity names.
fn map_entities(index: &Index, batch: &GraphBatch) -> HashMap<String, usize> {
    let mut mapped = HashMap::new();
    for entity in &batch.entities {
        if let Some(gold) = index.entity_of(entity) {
            mapped.insert(entity.id.clone(), gold);
        }
    }
    mapped
}

/// The gold entities the model named.
fn gold_entities_found(index: &Index, batch: &GraphBatch) -> usize {
    let mut found = std::collections::BTreeSet::new();
    for entity in &batch.entities {
        if let Some(gold) = index.entity_of(entity) {
            found.insert(gold);
        }
    }
    found.len()
}

/// What the model found of the entities the book names.
fn entity_metrics(index: &Index, batch: &GraphBatch, found: usize) -> Vec<Metric> {
    let gold = index.gold().entities.len();
    let named = map_entities(index, batch).len();
    vec![
        Metric {
            name: "entity_recall",
            value: ratio(found, gold),
            detail: format!("{found} of {gold} entities named"),
        },
        Metric {
            name: "entity_precision",
            value: ratio(named, batch.entities.len()),
            detail: format!(
                "{named} of {} entities name one of them",
                batch.entities.len()
            ),
        },
    ]
}

/// What the model found of the relations the book states.
fn relation_metrics(
    index: &Index,
    batch: &GraphBatch,
    mapped: &HashMap<String, usize>,
    book_text: &str,
) -> Vec<Metric> {
    let gold = index.gold().relations.len();
    let mut matched = 0;
    let mut with_predicate = 0;
    let mut supported = 0;
    for edge in &batch.edges {
        if quoted(book_text, &edge.quote) {
            supported += 1;
        }
        if let Some(found) = index.relation_of(edge, mapped) {
            matched += 1;
            if index
                .relation(found)
                .predicates
                .iter()
                .any(|predicate| predicate == edge.predicate.as_str())
            {
                with_predicate += 1;
            }
        }
    }
    vec![
        Metric {
            name: "relation_recall",
            value: ratio(matched, gold),
            detail: format!("{matched} of {gold} relations found"),
        },
        Metric {
            name: "relation_in_gold",
            value: ratio(matched, batch.edges.len()),
            detail: format!(
                "{matched} of {} relations the gold lists",
                batch.edges.len()
            ),
        },
        Metric {
            name: "predicate_accuracy",
            value: ratio(with_predicate, matched),
            detail: format!(
                "{with_predicate} of {matched} relations use a predicate the text supports"
            ),
        },
        Metric {
            name: "relation_support",
            value: ratio(supported, batch.edges.len()),
            detail: format!(
                "{supported} of {} relations quote the book",
                batch.edges.len()
            ),
        },
    ]
}

/// What the model found of the events and summaries of the book.
fn story_metrics(index: &Index, chapters: &BTreeMap<i64, ChapterMap>) -> Vec<Metric> {
    let beats = batch_beats(chapters);
    let covered_beats = index
        .gold()
        .beats
        .iter()
        .filter(|beat| {
            beats
                .iter()
                .filter(|(section, _)| *section == beat.section)
                .any(|(_, text)| {
                    beat.phrases
                        .iter()
                        .any(|phrase| Index::mentions(text, phrase))
                })
        })
        .count();
    let covered_summaries = index
        .gold()
        .summaries
        .iter()
        .filter(|summary| {
            chapters.get(&summary.section).is_some_and(|chapter| {
                summary
                    .phrases
                    .iter()
                    .any(|phrase| Index::mentions(&chapter.summary, phrase))
            })
        })
        .count();
    vec![
        Metric {
            name: "beats_coverage",
            value: ratio(covered_beats, index.gold().beats.len()),
            detail: format!(
                "{covered_beats} of {} events found",
                index.gold().beats.len()
            ),
        },
        Metric {
            name: "summary_coverage",
            value: ratio(covered_summaries, index.gold().summaries.len()),
            detail: format!(
                "{covered_summaries} of {} chapter summaries say what happens",
                index.gold().summaries.len()
            ),
        },
    ]
}

/// The beats of every chapter, in reading order.
fn batch_beats(chapters: &BTreeMap<i64, ChapterMap>) -> Vec<(i64, String)> {
    chapters
        .iter()
        .flat_map(|(section, chapter)| {
            chapter
                .beats
                .iter()
                .map(move |beat| (*section, beat.text.clone()))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// A share of a whole, as a number between 0 and 1.
fn ratio(part: usize, whole: usize) -> f64 {
    if whole == 0 {
        return 1.0;
    }
    #[allow(clippy::cast_precision_loss)]
    {
        part as f64 / whole as f64
    }
}
