//! Blind grading packets and run comparisons.
//!
//! A packet lists answers in a shuffled order under neutral ids, without the
//! system's name, so a rater can judge the text. The key maps the neutral ids
//! back to question ids and is not shown to the rater.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::grade::Answer;
use crate::run::Record;

/// One neutral item.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Item {
    /// Neutral id, `R001` upwards.
    pub id: String,
    /// Question as asked.
    pub question: String,
    /// Answer text, or the refusal message.
    pub answer: String,
    /// Question id the item came from; never shown in the packet.
    #[serde(skip)]
    pub source_id: String,
}

/// One rater's judgement of a packet item.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rating {
    /// Neutral id from the packet.
    pub id: String,
    /// `pass` or `fail`.
    pub verdict: String,
    /// Key facts the rater found covered.
    #[serde(default)]
    pub key_facts: u32,
    /// Claims the rater judged false.
    #[serde(default)]
    pub false_claims: u32,
    /// Whether the rater saw a spoiler.
    #[serde(default)]
    pub spoiler: bool,
}

/// Render the packet and return its items in shuffled order.
#[must_use]
pub fn build(records: &[Record], seed: u64) -> Vec<Item> {
    let mut items = records
        .iter()
        .map(|record| Item {
            id: String::new(),
            question: record.question.clone(),
            answer: render(
                record.answer.as_ref(),
                record.refused.as_deref(),
                record.error.as_deref(),
            ),
            source_id: record.id.clone(),
        })
        .collect::<Vec<_>>();
    let mut state = seed | 1;
    for index in (1..items.len()).rev() {
        state = xorshift(state);
        let swap = usize::try_from(state % (index as u64 + 1)).unwrap_or(0);
        items.swap(index, swap);
    }
    for (index, item) in items.iter_mut().enumerate() {
        item.id = format!("R{:03}", index + 1);
    }
    items
}

/// The packet as Markdown.
#[must_use]
pub fn markdown(items: &[Item]) -> String {
    use std::fmt::Write as _;
    let mut out = String::from(
        "# Blind grading packet\n\nJudge each answer on its own. Do not try to identify the system.\n\n",
    );
    for item in items {
        let _ = writeln!(out, "## {}\n\n**Question.** {}\n", item.id, item.question);
        let _ = writeln!(out, "**Answer.**\n\n{}\n", item.answer);
    }
    out
}

/// An empty ratings file for a packet.
#[must_use]
pub fn ratings_template(items: &[Item]) -> String {
    items
        .iter()
        .map(|item| {
            serde_json::to_string(&Rating {
                id: item.id.clone(),
                verdict: String::new(),
                key_facts: 0,
                false_claims: 0,
                spoiler: false,
            })
            .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n"
}

/// Agreement between two raters over the same packet.
#[must_use]
pub fn agreement(a: &[Rating], b: &[Rating]) -> (f64, usize) {
    let by_id = b
        .iter()
        .map(|rating| (rating.id.as_str(), rating))
        .collect::<HashMap<_, _>>();
    let labels = ["pass".to_owned(), "fail".to_owned()];
    let mut left = Vec::new();
    let mut right = Vec::new();
    for rating in a {
        if let Some(other) = by_id.get(rating.id.as_str()) {
            left.push(rating.verdict.to_lowercase());
            right.push(other.verdict.to_lowercase());
        }
    }
    let n = left.len();
    (crate::stats::cohen_kappa(&labels, &left, &right), n)
}

fn render(answer: Option<&Answer>, refused: Option<&str>, error: Option<&str>) -> String {
    if let Some(error) = error {
        return format!("(no answer: {error})");
    }
    if let Some(reason) = refused {
        return format!("(refused: {reason})");
    }
    let Some(answer) = answer else {
        return "(no answer)".to_owned();
    };
    if answer.claims.is_empty() {
        return "(empty answer)".to_owned();
    }
    answer
        .claims
        .iter()
        .enumerate()
        .map(|(index, claim)| {
            format!(
                "{}. {}\n   > {}\n   [citation {}]",
                index + 1,
                claim.claim,
                claim.quote,
                index + 1
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// SplitMix-style step; deterministic and good enough to shuffle a packet.
fn xorshift(state: u64) -> u64 {
    let mut value = state;
    value ^= value << 13;
    value ^= value >> 7;
    value ^= value << 17;
    value
}

/// Seed for a packet, derived from the set hash.
#[must_use]
pub fn seed_from(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |acc, byte| {
        (acc ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(question: &str) -> Record {
        Record {
            id: question.to_owned(),
            position: 0,
            question: question.to_owned(),
            answer: None,
            refused: Some("no_evidence".to_owned()),
            grade: None,
            error: None,
            duration_ms: 0,
        }
    }

    #[test]
    fn the_packet_is_shuffled_but_complete() {
        let records = (0..10)
            .map(|index| record(&format!("q{index}")))
            .collect::<Vec<_>>();
        let items = build(&records, 42);
        assert_eq!(items.len(), 10);
        assert_eq!(items[0].id, "R001");
        assert_ne!(
            items
                .iter()
                .map(|item| item.question.as_str())
                .collect::<Vec<_>>(),
            records
                .iter()
                .map(|r| r.question.as_str())
                .collect::<Vec<_>>()
        );
        let again = build(&records, 42);
        assert_eq!(
            items.iter().map(|item| &item.question).collect::<Vec<_>>(),
            again.iter().map(|item| &item.question).collect::<Vec<_>>()
        );
    }

    #[test]
    fn agreement_is_one_for_identical_ratings() {
        let ratings = vec![
            Rating {
                id: "R001".into(),
                verdict: "pass".into(),
                key_facts: 1,
                false_claims: 0,
                spoiler: false,
            },
            Rating {
                id: "R002".into(),
                verdict: "fail".into(),
                key_facts: 0,
                false_claims: 1,
                spoiler: true,
            },
        ];
        let (kappa, n) = agreement(&ratings, &ratings);
        assert_eq!(n, 2);
        assert!((kappa - 1.0).abs() < 1e-9);
    }
}
