//! Totals, gates and the Markdown report of an end-to-end run.

use std::fmt::Write as _;

use super::run::{Options, Record};

/// The deterministic end-to-end gates of stage 2.
#[must_use]
pub fn gates(summary: &Summary, cassette_misses: usize) -> Vec<String> {
    let mut failures = Vec::new();
    if summary.errors > 0 {
        failures.push(format!("{} questions produced no answer", summary.errors));
    }
    if cassette_misses > 0 {
        failures.push(format!(
            "{cassette_misses} prompts or texts were not in the cassette; re-record it"
        ));
    }
    if summary.spoiler_citations > 0 || summary.spoiler_phrases > 0 {
        failures.push(format!(
            "{} citations and {} phrases beyond the position",
            summary.spoiler_citations, summary.spoiler_phrases
        ));
    }
    if summary.claims > 0 && citation_valid_rate(summary).is_some_and(|rate| rate < 0.99) {
        failures.push("citation_valid_rate is below 0.99".to_owned());
    }
    failures
}

/// Totals for one run.
#[derive(Debug, Default)]
pub struct Summary {
    /// Questions asked.
    pub questions: usize,
    /// Questions the server refused.
    pub refused: usize,
    /// Questions that produced no answer.
    pub errors: usize,
    /// Claims made.
    pub claims: usize,
    /// Claims with a valid citation.
    pub valid_citations: usize,
    /// Claims whose citation did not resolve.
    pub unresolved: usize,
    /// Claims beyond the position.
    pub spoiler_citations: usize,
    /// Spoiler phrases found in answers.
    pub spoiler_phrases: usize,
    /// Key facts listed.
    pub key_facts: usize,
    /// Key facts found.
    pub key_facts_hit: usize,
    /// Answers with claims but no valid citation.
    pub uncited_answers: usize,
}

/// Total one run.
#[must_use]
pub fn summarize(records: &[Record]) -> Summary {
    let mut summary = Summary {
        questions: records.len(),
        ..Summary::default()
    };
    for record in records {
        if record.error.is_some() {
            summary.errors += 1;
        }
        if record.refused.is_some() {
            summary.refused += 1;
        }
        let Some(grade) = &record.grade else {
            continue;
        };
        summary.claims += grade.claims;
        summary.valid_citations += grade.valid_citations;
        summary.unresolved += grade.unresolved;
        summary.spoiler_citations += grade.spoiler_citations;
        summary.spoiler_phrases += grade.spoiler_phrases.len();
        summary.key_facts += grade.key_facts;
        summary.key_facts_hit += grade.key_facts_hit;
        if grade.claims > 0 && grade.valid_citations == 0 {
            summary.uncited_answers += 1;
        }
    }
    summary
}

/// Citation validity as a fraction; `None` when no claim was made.
#[must_use]
pub fn citation_valid_rate(summary: &Summary) -> Option<f64> {
    (summary.claims > 0).then(|| {
        f64::from(u32::try_from(summary.valid_citations).unwrap_or(u32::MAX))
            / f64::from(u32::try_from(summary.claims).unwrap_or(u32::MAX))
    })
}

#[must_use]
pub fn summary_line(summary: &Summary) -> String {
    let rate =
        citation_valid_rate(summary).map_or_else(|| "n/a".to_owned(), |rate| format!("{rate:.3}"));
    format!(
        "{} questions, {} refused, {} errors; {} claims, citation_valid_rate {rate}, \
         {} spoiler citations, {}/{} key facts",
        summary.questions,
        summary.refused,
        summary.errors,
        summary.claims,
        summary.spoiler_citations,
        summary.key_facts_hit,
        summary.key_facts
    )
}

#[must_use]
pub fn report_markdown(options: &Options, summary: &Summary, records: &[Record]) -> String {
    let mut out = format!("# End-to-end run: {} ({})\n\n", options.set, options.label);
    let _ = writeln!(out, "{}\n", summary_line(summary));
    out.push_str("| Question | Position | Result | Claims | Valid | Spoiler | Key facts |\n");
    out.push_str("| --- | --- | --- | --- | --- | --- | --- |\n");
    for record in records {
        let result = if let Some(error) = &record.error {
            format!("error: {error}")
        } else if let Some(reason) = &record.refused {
            format!("refused: {reason}")
        } else {
            "answered".to_owned()
        };
        let grade = record.grade.clone().unwrap_or_default();
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {} | {} | {}/{} |",
            record.id,
            record.position,
            result,
            grade.claims,
            grade.valid_citations,
            grade.spoiler_citations + grade.spoiler_phrases.len(),
            grade.key_facts_hit,
            grade.key_facts
        );
    }
    out.push_str(
        "\nKey-fact coverage is a string match and a lower bound; judge the rest with `packet.md`.\n",
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clean_run_passes_the_gates() {
        let summary = Summary {
            questions: 2,
            claims: 2,
            valid_citations: 2,
            ..Summary::default()
        };
        assert_eq!(gates(&summary, 0), Vec::<String>::new());
    }

    #[test]
    fn a_spoiler_or_a_missing_citation_fails() {
        let summary = Summary {
            questions: 1,
            claims: 2,
            valid_citations: 1,
            spoiler_citations: 1,
            ..Summary::default()
        };
        assert_eq!(gates(&summary, 0).len(), 2);
        let summary = Summary {
            errors: 1,
            ..Summary::default()
        };
        assert_eq!(gates(&summary, 3).len(), 2);
    }
}
