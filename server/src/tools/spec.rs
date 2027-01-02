//! Tool declarations: what a tool is called, needs and may spend.

use std::time::Duration;

use futures_util::future::BoxFuture;
use serde_json::Value;

use crate::state::AppState;

use super::ToolError;

/// The authority a tool needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permission {
    /// Reads library data.
    Read,
    /// Changes library data.
    Write,
    /// Spends the model budget.
    Ai,
}

/// Everything a caller needs to list a tool.
#[derive(Debug, Clone)]
pub struct ToolSpec {
    /// Stable name, used by MCP and the CLI.
    pub name: &'static str,
    /// One sentence explaining what the tool does.
    pub description: &'static str,
    /// JSON Schema of the input object.
    pub input_schema: Value,
    /// Authority the caller must hold.
    pub permission: Permission,
    /// Deadline for one call.
    pub timeout: Duration,
    /// Whether a call may spend model budget.
    pub spends_model_budget: bool,
}

impl ToolSpec {
    /// Build a spec.
    #[must_use]
    pub fn new(
        name: &'static str,
        description: &'static str,
        input_schema: Value,
        permission: Permission,
    ) -> Self {
        let timeout = if permission == Permission::Ai {
            Duration::from_secs(120)
        } else {
            Duration::from_secs(10)
        };
        Self {
            name,
            description,
            input_schema,
            permission,
            timeout,
            spends_model_budget: permission == Permission::Ai,
        }
    }
}

/// What a tool may use while answering one call.
///
/// Tools run in-process next to the server. A future remote or read-only
/// deployment can narrow this struct without changing tool signatures.
#[derive(Clone)]
pub struct ToolContext {
    /// The live server state: database and configuration.
    pub state: AppState,
}

/// A tool implementation.
pub trait Tool: Send + Sync {
    /// Declaration shared with every entry point.
    fn spec(&self) -> &ToolSpec;

    /// Run the tool.
    ///
    /// The input is the raw JSON object sent by the caller; the tool validates
    /// it against its schema. Failures must be returned as [`ToolError`].
    fn call<'a>(
        &'a self,
        context: &'a ToolContext,
        input: Value,
    ) -> BoxFuture<'a, Result<Value, ToolError>>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ai_tools_get_a_longer_timeout_and_spend_budget() {
        let read = ToolSpec::new("x", "x", Value::Null, Permission::Read);
        assert_eq!(read.timeout, Duration::from_secs(10));
        assert!(!read.spends_model_budget);
        let ai = ToolSpec::new("y", "y", Value::Null, Permission::Ai);
        assert_eq!(ai.timeout, Duration::from_secs(120));
        assert!(ai.spends_model_budget);
    }
}
