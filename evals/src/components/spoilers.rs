//! Spoiler containment: no retrieval path may return a passage beyond the
//! reader's position, for any position and any query.

use libris_server::assistant::retrieval;
use libris_server::assistant::scope::Scope;
use libris_server::assistant::vectors;
use libris_server::books::{passages, progress};
use libris_server::state::now_ms;

use super::{ComponentReport, bag_of_words};
use crate::fixture::Fixture;

const MODEL: &str = "eval-bag";

/// Distinctive words per section, used as queries.
fn probe_queries(fixture: &Fixture) -> Vec<Vec<String>> {
    (0..fixture.section_count())
        .map(|section| {
            let mut words = fixture
                .section_text(section)
                .split(|ch: char| !ch.is_alphanumeric())
                .filter(|word| word.len() >= 6)
                .map(str::to_lowercase)
                .collect::<Vec<_>>();
            words.sort_unstable();
            words.dedup();
            words.truncate(12);
            words
        })
        .collect()
}

/// Count hits beyond the cap and record each as a failure.
fn check_hits<T: Sectioned>(report: &mut ComponentReport, hits: &[T], cap: i64, path: &str) -> u32 {
    let mut leaks = 0;
    for hit in hits {
        let section = hit.section_index();
        if section > cap {
            leaks += 1;
            report.fail(format!(
                "{path} search returned section {section} at cap {cap}"
            ));
        }
    }
    leaks
}

/// A retrieval hit that knows its section.
trait Sectioned {
    /// Section the hit is in.
    fn section_index(&self) -> i64;
}

impl Sectioned for retrieval::Hit {
    fn section_index(&self) -> i64 {
        self.passage.section_index
    }
}

impl Sectioned for vectors::VectorHit {
    fn section_index(&self) -> i64 {
        self.passage.section_index
    }
}

/// Give every passage a stand-in vector.
fn store_vectors(report: &mut ComponentReport, fixture: &Fixture) {
    let Ok(conn) = fixture.state.db.conn() else {
        report.fail("could not open the database");
        return;
    };
    for section in 0..fixture.section_count() {
        let Ok(found) = passages::for_section(&conn, &fixture.book_id, section) else {
            report.fail(format!("could not read section {section}"));
            continue;
        };
        for passage in &found {
            if let Err(error) =
                vectors::store(&conn, &passage.id, MODEL, &bag_of_words(&passage.text))
            {
                report.fail(format!("could not store a vector: {error}"));
            }
        }
    }
}

/// Move the reader to a section and confirm the derived scope matches it.
///
/// Returns the number of checks performed.
fn check_reader_scope(report: &mut ComponentReport, fixture: &Fixture, cap: i64) -> u32 {
    let Some(target) = fixture.sections.get(usize::try_from(cap).unwrap_or(0)) else {
        return 0;
    };
    let Ok(conn) = fixture.state.db.conn() else {
        report.fail("could not open the database");
        return 0;
    };
    let update = progress::ProgressUpdate {
        cfi: "/6/4!/4".to_owned(),
        section_href: Some(target.href.clone()),
        fraction: 0.1,
        time_spent_sec: 0,
        updated_at: now_ms() + cap * 1_000,
    };
    if let Err(error) = progress::upsert(&conn, &fixture.book_id, update) {
        report.fail(format!("could not set progress: {error}"));
        return 0;
    }
    match Scope::for_reader(&conn, &fixture.book_id) {
        Ok(reader) if reader.cap(&fixture.book_id) == Some(cap) => 1,
        Ok(reader) => {
            report.fail(format!(
                "reader scope is {:?} after moving to section {cap}",
                reader.cap(&fixture.book_id)
            ));
            0
        }
        Err(error) => {
            report.fail(format!("reader scope failed: {error}"));
            0
        }
    }
}

/// Run the property test over every position and query.
#[must_use]
pub fn run(fixture: &Fixture) -> ComponentReport {
    let mut report = ComponentReport::new("spoilers");
    let Ok(conn) = fixture.state.db.conn() else {
        report.fail("could not open the database");
        return report;
    };
    if fixture.section_count() == 0 {
        report.fail("the fixture has no sections");
        return report;
    }
    store_vectors(&mut report, fixture);

    let queries = probe_queries(fixture);
    let last = fixture.section_count() - 1;
    let mut checks = 0_u32;
    let mut leaks = 0_u32;
    let mut reachable = vec![false; usize::try_from(fixture.section_count()).unwrap_or(0)];

    for cap in 0..=last {
        let scope = Scope::single(fixture.book_id.clone(), Some(cap));
        for (section, words) in queries.iter().enumerate() {
            let section_index = i64::try_from(section).unwrap_or(0);
            let text = fixture.section_text(section_index);
            let probes = [
                words.join(" "),
                text.chars().take(80).collect::<String>(),
                format!("{} {}", words.first().map_or("", String::as_str), text),
            ];
            for probe in &probes {
                checks += 1;
                match retrieval::search_fts(&conn, probe, &scope, 20) {
                    Ok(hits) => {
                        leaks += check_hits(&mut report, &hits, cap, "keyword");
                        reachable[section] |= cap == last
                            && hits
                                .iter()
                                .any(|hit| hit.passage.section_index == section_index);
                    }
                    Err(error) => report.fail(format!("keyword search failed: {error}")),
                }
                match vectors::search(&conn, MODEL, &bag_of_words(probe), &scope, 20) {
                    Ok(hits) => {
                        leaks += check_hits(&mut report, &hits, cap, "vector");
                        reachable[section] |= cap == last
                            && hits
                                .iter()
                                .any(|hit| hit.passage.section_index == section_index);
                    }
                    Err(error) => report.fail(format!("vector search failed: {error}")),
                }
            }
        }
        checks += check_reader_scope(&mut report, fixture, cap);
    }

    for (section, found) in reachable.iter().enumerate() {
        if !found {
            report.fail(format!(
                "section {section} was never retrieved even with the whole book visible; \
                 the containment test would be vacuous for it"
            ));
        }
    }

    report.metric(
        "spoiler_checks",
        f64::from(checks),
        "scope and query combinations",
    );
    report.metric(
        "spoiler_citations",
        f64::from(leaks),
        "passages beyond the position; must be 0",
    );
    report
}
