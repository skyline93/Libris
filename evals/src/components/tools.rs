//! Tool contract: the declared schema snapshot and the stable error codes.

use std::path::{Path, PathBuf};

use libris_server::tools::{self, ToolContext, ToolErrorCode};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::ComponentReport;
use crate::fixture::Fixture;

/// One tool as the harness records it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolSnapshot {
    /// Tool name.
    pub name: String,
    /// Description shown to a model.
    pub description: String,
    /// Input schema.
    pub input_schema: serde_json::Value,
    /// Permission required.
    pub permission: String,
    /// Deadline in milliseconds.
    pub timeout_ms: u64,
    /// Whether a call spends model budget.
    pub spends_model_budget: bool,
}

/// Snapshot every tool in the registry, sorted by name.
#[must_use]
pub fn snapshot() -> Vec<ToolSnapshot> {
    tools::builtin()
        .specs()
        .into_iter()
        .map(|spec| ToolSnapshot {
            name: spec.name.to_owned(),
            description: spec.description.to_owned(),
            input_schema: spec.input_schema.clone(),
            permission: format!("{:?}", spec.permission).to_lowercase(),
            timeout_ms: u64::try_from(spec.timeout.as_millis()).unwrap_or(u64::MAX),
            spends_model_budget: spec.spends_model_budget,
        })
        .collect()
}

/// Path of the committed snapshot.
#[must_use]
pub fn gold_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("reading/gold/tools.json")
}

/// Compare the registry with the committed snapshot and exercise error codes.
pub async fn run(fixture: &Fixture) -> ComponentReport {
    let mut report = ComponentReport::new("tools");
    let current = snapshot();

    match std::fs::read_to_string(gold_path()) {
        Ok(text) => match serde_json::from_str::<Vec<ToolSnapshot>>(&text) {
            Ok(gold) if gold == current => {}
            Ok(gold) => {
                for tool in &current {
                    match gold.iter().find(|known| known.name == tool.name) {
                        None => report.fail(format!("{}: tool is not in the snapshot", tool.name)),
                        Some(known) if known != tool => {
                            report.fail(format!("{}: declaration changed", tool.name));
                        }
                        Some(_) => {}
                    }
                }
                for known in &gold {
                    if !current.iter().any(|tool| tool.name == known.name) {
                        report.fail(format!("{}: tool was removed", known.name));
                    }
                }
            }
            Err(error) => report.fail(format!("tools.json is not readable: {error}")),
        },
        Err(error) => report.fail(format!("tools.json is missing: {error}")),
    }

    let context = ToolContext {
        state: fixture.state.clone(),
    };
    let registry = tools::builtin();
    let cases = vec![
        ("no_such_tool", json!({}), ToolErrorCode::NotFound),
        ("get_book", json!({}), ToolErrorCode::InvalidInput),
        (
            "list_books",
            json!({ "limit": 0 }),
            ToolErrorCode::InvalidInput,
        ),
        (
            "get_book",
            json!({ "book_id": "missing" }),
            ToolErrorCode::NotFound,
        ),
        (
            "read_section",
            json!({ "book_id": fixture.book_id, "section": fixture.section_count() }),
            ToolErrorCode::Forbidden,
        ),
    ];
    for (name, input, code) in cases {
        let call = registry.call(name, &context, input).await;
        match call.error {
            Some(error) if error.code == code => {}
            Some(error) => report.fail(format!("{name}: expected {code:?}, got {:?}", error.code)),
            None => report.fail(format!("{name}: expected {code:?}, got a result")),
        }
    }

    report.metric(
        "tool_count",
        f64::from(u32::try_from(current.len()).unwrap_or(u32::MAX)),
        "tools in the registry",
    );
    report
}
