//! Deterministic checks of the knowledge layer that need no model.
//!
//! Entity resolution is measured as pairwise precision and recall over the
//! gold alias table: a pair of surface forms from one cluster must resolve to
//! one id, and a pair from different clusters must not. Evidence quotes are
//! re-checked against the fixture, which catches a book or a set drifting away
//! from the gold data. Graph queries are round-tripped through JSON, which is
//! what a model is allowed to choose: a template with slots, never text.

use std::collections::HashMap;

use libris_server::kb::Resolver;
use libris_server::store::graph::GraphQuery;
use libris_server::store::model::Predicate;
use serde::Deserialize;

use super::ComponentReport;
use crate::fixture::Fixture;
use crate::sets::{self, contains_folded};

#[derive(Debug, Deserialize)]
struct Cluster {
    canonical: String,
    names: Vec<String>,
    #[serde(default)]
    aliases: Vec<String>,
}

/// Run the knowledge-layer checks.
#[must_use]
pub fn run(fixture: &Fixture) -> ComponentReport {
    let mut report = ComponentReport::new("knowledge");
    let clusters = match load_clusters() {
        Ok(clusters) => clusters,
        Err(error) => {
            report.fail(error);
            return report;
        }
    };
    resolution(&mut report, &clusters);
    evidence(&mut report, fixture);
    templates(&mut report);
    report
}

fn load_clusters() -> Result<Vec<Cluster>, String> {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("reading/gold/entities-eval-story.json");
    let text =
        std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    serde_json::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))
}

fn resolution(report: &mut ComponentReport, clusters: &[Cluster]) {
    let mut resolver = Resolver::default();
    let mut ids: HashMap<String, String> = HashMap::new();
    for cluster in clusters {
        // The first name carries the cluster's aliases, as extraction would
        // supply them; the other names must then resolve to the same id.
        let first = cluster.names.first().cloned().unwrap_or_default();
        let id = resolver.resolve(&first, &cluster.aliases);
        ids.insert(first.clone(), id.clone());
        for name in cluster.names.iter().skip(1) {
            ids.insert(name.clone(), resolver.resolve(name, &[]));
        }
    }

    let mut merge_true = 0_u32;
    let mut merge_found = 0_u32;
    let mut split_true = 0_u32;
    let mut split_found = 0_u32;
    for (index, left) in clusters.iter().enumerate() {
        for right in clusters.iter().skip(index + 1) {
            for a in &left.names {
                for b in &right.names {
                    let same = ids.get(a) == ids.get(b) && ids.contains_key(a);
                    split_true += 1;
                    if same {
                        report.fail(format!("different clusters merged: {a:?} and {b:?}"));
                    } else {
                        split_found += 1;
                    }
                }
            }
        }
        for (index, a) in left.names.iter().enumerate() {
            for b in left.names.iter().skip(index + 1) {
                let same = ids.get(a) == ids.get(b) && ids.contains_key(a);
                merge_true += 1;
                if same {
                    merge_found += 1;
                } else {
                    report.fail(format!(
                        "cluster {} did not merge {a:?} and {b:?}",
                        left.canonical
                    ));
                }
            }
        }
    }

    report.metric(
        "entity_merge_recall",
        ratio(merge_found, merge_true),
        "same-cluster pairs resolved to one id",
    );
    report.metric(
        "entity_merge_precision",
        ratio(split_found, split_true),
        "different-cluster pairs kept apart",
    );
}

fn evidence(report: &mut ComponentReport, fixture: &Fixture) {
    let Ok(all) = sets::read_all() else {
        report.fail("could not read the question sets");
        return;
    };
    let mut checked = 0_u32;
    let mut supported = 0_u32;
    for (_, questions) in all {
        for question in questions {
            if question.book != fixture.name {
                continue;
            }
            for quote in &question.evidence {
                checked += 1;
                if contains_folded(fixture.section_text(quote.section), &quote.quote) {
                    supported += 1;
                } else {
                    report.fail(format!(
                        "{}: evidence quote is not in section {}",
                        question.id, quote.section
                    ));
                }
            }
        }
    }
    report.metric(
        "evidence_quote_support",
        ratio(supported, checked),
        "gold evidence quotes found verbatim in the book",
    );
}

fn templates(report: &mut ComponentReport) {
    let queries = [
        GraphQuery::Neighbours {
            entity: "mira".into(),
            limit: 5,
        },
        GraphQuery::TwoHop {
            entity: "mira".into(),
            via: Some(Predicate::Knows),
            limit: 5,
        },
        GraphQuery::PathBetween {
            from: "mira".into(),
            to: "tam".into(),
            max_hops: 3,
        },
        GraphQuery::ByPredicate {
            predicate: Predicate::Helps,
            limit: 5,
        },
        GraphQuery::SharedNeighbours {
            left: "mira".into(),
            right: "tam".into(),
        },
        GraphQuery::AcrossBooks {
            entity: "mira".into(),
        },
        GraphQuery::ChapterWindow {
            entity: "mira".into(),
            from_section: 0,
            to_section: 2,
        },
    ];
    let mut survived = 0;
    for query in &queries {
        let Ok(text) = serde_json::to_string(query) else {
            report.fail(format!("{query:?} does not serialize"));
            continue;
        };
        match serde_json::from_str::<GraphQuery>(&text) {
            Ok(back) if back == *query => survived += 1,
            Ok(back) => report.fail(format!("{query:?} came back as {back:?}")),
            Err(error) => report.fail(format!("{query:?} does not parse: {error}")),
        }
    }
    if serde_json::from_str::<GraphQuery>(r#"{"template":"MATCH (n) RETURN n"}"#).is_ok() {
        report.fail("a free-form query was accepted as a template");
    }
    report.metric(
        "graph_templates",
        u32_ratio(survived, queries.len()),
        "templates that round-trip exactly",
    );
}

fn ratio(found: u32, total: u32) -> f64 {
    if total == 0 {
        1.0
    } else {
        f64::from(found) / f64::from(total)
    }
}

fn u32_ratio(found: usize, total: usize) -> f64 {
    if total == 0 {
        1.0
    } else {
        f64::from(u32::try_from(found).unwrap_or(u32::MAX))
            / f64::from(u32::try_from(total).unwrap_or(u32::MAX))
    }
}
