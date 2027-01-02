//! Phrase matching and the per-question rules that use it.

use super::{Fixture, Question};

/// Problems with the evidence quotes of one question.
pub(super) fn evidence_problems(question: &Question, book: &Fixture) -> Vec<String> {
    let mut problems = Vec::new();
    if question.evidence.is_empty() {
        problems.push("no evidence quotes".to_owned());
    }
    for evidence in &question.evidence {
        let text = book.section_text(evidence.section);
        if !contains_folded(text, &evidence.quote) {
            problems.push(format!(
                "evidence quote is not in section {}: {:?}",
                evidence.section, evidence.quote
            ));
        }
    }
    problems
}

/// Problems with the spoiler phrases of one question.
pub(super) fn spoiler_problems(question: &Question, book: &Fixture) -> Vec<String> {
    let visible = (0..=question.position)
        .map(|section| book.section_text(section).to_lowercase())
        .collect::<Vec<_>>()
        .join("\n");
    let visible = normalize(&visible);
    let mut problems = question
        .must_not_appear
        .iter()
        .filter(|phrase| visible.contains(&normalize(phrase)))
        .map(|phrase| format!("must_not_appear phrase is visible at this position: {phrase:?}"))
        .collect::<Vec<_>>();
    if question.must_not_appear.is_empty()
        && question
            .evidence
            .iter()
            .any(|evidence| evidence.section > question.position)
    {
        problems.push("evidence beyond the position needs must_not_appear phrases".to_owned());
    }
    problems
}

/// Lowercase and collapse whitespace, for comparing phrases.
#[must_use]
pub fn normalize(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Whether a phrase appears once whitespace is collapsed.
#[must_use]
pub fn contains_folded(haystack: &str, needle: &str) -> bool {
    libris_server::assistant::citation::contains_folded(haystack, needle)
}
