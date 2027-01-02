//! Deterministic component evaluations.
//!
//! These run in process, need no model and no network, and are what CI
//! executes on every change. End-to-end grading lives in `run`.

pub mod citations;
pub mod knowledge;
pub mod passages;
pub mod spoilers;
pub mod tools;

use serde::Serialize;

use crate::fixture::Fixture;

/// One number produced by a component evaluation.
#[derive(Debug, Clone, Serialize)]
pub struct Metric {
    /// What is measured.
    pub name: &'static str,
    /// The value.
    pub value: f64,
    /// Unit or short explanation.
    pub detail: &'static str,
}

/// The outcome of one component evaluation.
#[derive(Debug, Clone, Serialize)]
pub struct ComponentReport {
    /// Component name.
    pub name: &'static str,
    /// Measured values.
    pub metrics: Vec<Metric>,
    /// Anything that failed; an empty list means the component passed.
    pub failures: Vec<String>,
}

impl ComponentReport {
    /// Start an empty report.
    #[must_use]
    pub fn new(name: &'static str) -> Self {
        Self {
            name,
            metrics: Vec::new(),
            failures: Vec::new(),
        }
    }

    /// Record a metric.
    pub fn metric(&mut self, name: &'static str, value: f64, detail: &'static str) {
        self.metrics.push(Metric {
            name,
            value,
            detail,
        });
    }

    /// Record a failure.
    pub fn fail(&mut self, message: impl Into<String>) {
        self.failures.push(message.into());
    }

    /// Look up a metric by name.
    #[must_use]
    pub fn value(&self, name: &str) -> Option<f64> {
        self.metrics
            .iter()
            .find(|metric| metric.name == name)
            .map(|metric| metric.value)
    }

    /// Whether the component passed.
    #[must_use]
    pub fn passed(&self) -> bool {
        self.failures.is_empty()
    }
}

/// Run every component evaluation against one book.
pub async fn run_all(fixture: &Fixture) -> Vec<ComponentReport> {
    vec![
        citations::run(),
        passages::run(fixture),
        spoilers::run(fixture),
        knowledge::run(fixture),
        tools::run(fixture).await,
    ]
}

/// A bag-of-words vector, used to stand in for an embedding model.
///
/// It is not a semantic embedding: it only makes vector search return
/// something so that scope filtering can be tested on both retrieval paths.
#[must_use]
pub fn bag_of_words(text: &str) -> Vec<f32> {
    const DIM: usize = 16;
    let mut vector = vec![0.0_f32; DIM];
    for word in text
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|word| !word.is_empty())
    {
        let bucket = word.bytes().fold(0_usize, |acc, byte| {
            acc.wrapping_mul(31) + usize::from(byte)
        }) % DIM;
        vector[bucket] += 1.0;
    }
    let norm = vector.iter().map(|value| value * value).sum::<f32>().sqrt();
    if norm > 0.0 {
        for value in &mut vector {
            *value /= norm;
        }
    }
    vector
}
