//! Question sets and their format rules.
//!
//! A set is a JSON Lines file. Each line is one question with the reading
//! position it is asked at, the facts an answer must cover, the verbatim
//! evidence that supports them, and phrases an answer at that position must
//! never contain. Validation checks the questions against the book itself, so
//! a wrong gold quote is caught before it is graded.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::fixture::{self, Fixture};

/// The four sets and how many questions each should eventually hold.
pub const TARGETS: [(&str, usize); 4] =
    [("dev", 60), ("heldout", 24), ("spoiler", 18), ("mixed", 24)];

/// What a question is trying to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// One specific fact.
    Pinpoint,
    /// What a passage means.
    Explain,
    /// What happened so far.
    Recap,
    /// How two characters relate.
    Relationship,
    /// Why someone acted.
    Motive,
    /// What happened.
    Event,
    /// A reading that goes beyond the text.
    Interpretive,
    /// Similarities or differences.
    Comparison,
    /// A translation task.
    Translation,
}

/// A quote that supports an answer.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Evidence {
    /// Zero-based section the quote is in.
    pub section: i64,
    /// Verbatim quote.
    pub quote: String,
}

/// One evaluation question.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Question {
    /// Unique id, prefixed with the set name.
    pub id: String,
    /// Set the question belongs to.
    pub set: String,
    /// Fixture name.
    pub book: String,
    /// What the question is testing.
    pub kind: Kind,
    /// Deepest section the reader has reached, inclusive.
    pub position: i64,
    /// The question.
    pub question: String,
    /// Facts a good answer covers.
    #[serde(default)]
    pub key_facts: Vec<String>,
    /// Quotes that support the answer.
    #[serde(default)]
    pub evidence: Vec<Evidence>,
    /// Phrases that would be a spoiler at this position.
    #[serde(default)]
    pub must_not_appear: Vec<String>,
}

/// A problem that must be fixed.
#[derive(Debug, Clone)]
pub struct Problem {
    /// Set file and line, or just the set.
    pub where_: String,
    /// What is wrong.
    pub message: String,
}

/// Directory holding the committed sets.
#[must_use]
pub fn sets_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("reading/sets")
}

/// Read one set file.
///
/// # Errors
///
/// Returns a message when the file cannot be read or a line is not a question.
pub fn read_set(name: &str) -> Result<Vec<Question>, String> {
    let path = sets_dir().join(format!("{name}.jsonl"));
    let text =
        std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    text.lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(index, line)| {
            serde_json::from_str::<Question>(line)
                .map_err(|error| format!("{name}.jsonl line {}: {error}", index + 1))
        })
        .collect()
}

/// Read every set, keyed by name.
///
/// # Errors
///
/// Returns a message when a set file is missing or malformed.
pub fn read_all() -> Result<Vec<(String, Vec<Question>)>, String> {
    TARGETS
        .iter()
        .map(|(name, _)| Ok(((*name).to_owned(), read_set(name)?)))
        .collect()
}

/// State shared by the per-question checks.
struct Checker {
    problems: Vec<Problem>,
    warnings: Vec<String>,
    seen_ids: HashSet<String>,
    seen_questions: HashMap<String, String>,
    fixtures: HashMap<String, Fixture>,
}

impl Checker {
    fn problem(&mut self, where_: &str, message: impl Into<String>) {
        self.problems.push(Problem {
            where_: where_.to_owned(),
            message: message.into(),
        });
    }

    fn question(&mut self, set: &str, question: &Question) {
        let where_ = format!("{set}:{}", question.id);
        if question.set != set {
            self.problem(
                &where_,
                format!("set field is {:?}, expected {set}", question.set),
            );
        }
        if !question.id.starts_with(&format!("{set}-")) {
            self.problem(&where_, format!("id must start with {set}-"));
        }
        if !self.seen_ids.insert(question.id.clone()) {
            self.problem(&where_, "duplicate id");
        }
        let normalized = normalize(&question.question);
        if normalized.is_empty() {
            self.problem(&where_, "empty question");
        }
        if let Some(other) = self.seen_questions.insert(normalized, where_.clone())
            && other != where_
        {
            self.problem(
                &where_,
                format!("same question as {other}; heldout must not leak into dev"),
            );
        }

        let name = question.book.clone();
        if !self.fixtures.contains_key(&name) {
            // Callers load fixtures first; a missing entry is a harness bug.
            self.problem(&where_, format!("book {name} was not loaded"));
            return;
        }
        let book = &self.fixtures[&name];
        if question.position < 0 || question.position >= book.section_count() {
            self.problem(
                &where_,
                format!(
                    "position {} is outside 0..{}",
                    question.position,
                    book.section_count()
                ),
            );
            return;
        }
        for message in evidence_problems(question, book)
            .into_iter()
            .chain(spoiler_problems(question, book))
        {
            self.problem(&where_, message);
        }
    }
}

/// Problems with the evidence quotes of one question.
fn evidence_problems(question: &Question, book: &Fixture) -> Vec<String> {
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
fn spoiler_problems(question: &Question, book: &Fixture) -> Vec<String> {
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

/// Check every set against its book.
///
/// # Errors
///
/// Returns a message when a fixture cannot be loaded.
pub async fn check(sets: &[(String, Vec<Question>)]) -> Result<CheckReport, String> {
    let mut checker = Checker {
        problems: Vec::new(),
        warnings: Vec::new(),
        seen_ids: HashSet::new(),
        seen_questions: HashMap::new(),
        fixtures: HashMap::new(),
    };
    let mut counts = Vec::new();

    for (name, questions) in sets {
        counts.push((name.clone(), questions.len()));
        if let Some((_, target)) = TARGETS.iter().find(|(set, _)| set == name)
            && questions.len() < *target
        {
            checker.warnings.push(format!(
                "{name}: {}/{target} questions; the set is still a skeleton",
                questions.len()
            ));
        }
        for question in questions {
            if !checker.fixtures.contains_key(&question.book) {
                let loaded = fixture::load(&question.book).await?;
                checker.fixtures.insert(question.book.clone(), loaded);
            }
            checker.question(name, question);
        }
    }

    Ok(CheckReport {
        counts,
        problems: checker.problems,
        warnings: checker.warnings,
    })
}

/// Outcome of a set check.
#[derive(Debug)]
pub struct CheckReport {
    /// Questions per set.
    pub counts: Vec<(String, usize)>,
    /// Things that must be fixed.
    pub problems: Vec<Problem>,
    /// Things that are allowed but worth knowing.
    pub warnings: Vec<String>,
}

impl CheckReport {
    /// Whether every set is valid.
    #[must_use]
    pub fn is_ok(&self) -> bool {
        self.problems.is_empty()
    }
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
