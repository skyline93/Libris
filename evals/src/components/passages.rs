//! Passage splitting: boundaries, ids and sizes.

use libris_server::books::passages;

use super::ComponentReport;
use crate::fixture::Fixture;

/// Largest passage the splitter aims for.
const MAX_CHARS: usize = 1500;

/// Check that passages cover their section exactly and respect the layout.
#[must_use]
pub fn run(fixture: &Fixture) -> ComponentReport {
    let mut report = ComponentReport::new("passages");
    let Ok(conn) = fixture.state.db.conn() else {
        report.fail("could not open the database");
        return report;
    };

    let mut sizes = Vec::new();
    for section in 0..fixture.section_count() {
        let found = match passages::for_section(&conn, &fixture.book_id, section) {
            Ok(found) => found,
            Err(error) => {
                report.fail(format!("section {section}: {error}"));
                continue;
            }
        };
        if found.is_empty() {
            report.fail(format!("section {section} has no passages"));
            continue;
        }
        let text = fixture.section_text(section);
        let joined = found
            .iter()
            .map(|passage| passage.text.as_str())
            .collect::<Vec<_>>()
            .join("\n\n");
        if joined != text {
            report.fail(format!(
                "section {section}: passages do not rebuild the section text"
            ));
        }
        for (index, passage) in found.iter().enumerate() {
            let expected_id = format!("{book}:{section}:{index}", book = fixture.book_id);
            if passage.id != expected_id {
                report.fail(format!(
                    "section {section}: id {} is not {expected_id}",
                    passage.id
                ));
            }
            let (Ok(start), Ok(end)) = (
                usize::try_from(passage.char_start),
                usize::try_from(passage.char_end),
            ) else {
                report.fail(format!("section {section}: negative offsets"));
                continue;
            };
            if text.get(start..end) != Some(passage.text.as_str()) {
                report.fail(format!("section {section}: offsets do not match the text"));
            }
            if passage.text.starts_with(char::is_whitespace)
                || passage.text.ends_with(char::is_whitespace)
            {
                report.fail(format!(
                    "section {section}: passage {} has edge whitespace",
                    passage.id
                ));
            }
            if passage.text.len() > MAX_CHARS {
                report.fail(format!(
                    "section {section}: passage {} is {} characters",
                    passage.id,
                    passage.text.len()
                ));
            }
            sizes.push(passage.text.len());
        }
    }

    sizes.sort_unstable();
    let count = sizes.len();
    let median = sizes.get(count / 2).copied().unwrap_or(0);
    let max = sizes.last().copied().unwrap_or(0);
    let min = sizes.first().copied().unwrap_or(0);
    report.metric(
        "passage_count",
        f64::from(u32::try_from(count).unwrap_or(u32::MAX)),
        "passages in the fixture",
    );
    report.metric(
        "passage_median_chars",
        f64::from(u32::try_from(median).unwrap_or(u32::MAX)),
        "median passage length",
    );
    report.metric(
        "passage_max_chars",
        f64::from(u32::try_from(max).unwrap_or(u32::MAX)),
        "longest passage",
    );
    report.metric(
        "passage_min_chars",
        f64::from(u32::try_from(min).unwrap_or(u32::MAX)),
        "shortest passage",
    );
    report
}
