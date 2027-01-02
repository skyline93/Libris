//! Looking tools up and calling them without letting failures escape.

use std::panic::AssertUnwindSafe;

use futures_util::FutureExt;
use serde::Serialize;
use serde_json::Value;

use super::{Tool, ToolContext, ToolError, ToolErrorCode, ToolSpec};

/// The answer to one tool call, exactly as a client should see it.
#[derive(Debug, Serialize)]
pub struct Call {
    /// Whether the tool produced data.
    pub ok: bool,
    /// Result payload, present on success.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
    /// Failure, present when `ok` is false.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ToolError>,
}

impl Call {
    /// A successful call.
    #[must_use]
    pub fn success(data: Value) -> Self {
        Self {
            ok: true,
            data: Some(data),
            error: None,
        }
    }

    /// A failed call.
    #[must_use]
    pub fn failure(error: ToolError) -> Self {
        Self {
            ok: false,
            data: None,
            error: Some(error),
        }
    }
}

/// The tools a server exposes.
#[derive(Default)]
pub struct Registry {
    tools: Vec<Box<dyn Tool>>,
}

impl Registry {
    /// Add a tool. A duplicate name is a programming error and panics.
    pub fn register(&mut self, tool: Box<dyn Tool>) {
        let name = tool.spec().name;
        assert!(
            self.tools.iter().all(|known| known.spec().name != name),
            "duplicate tool name: {name}"
        );
        self.tools.push(tool);
    }

    /// Declarations of every tool, sorted by name.
    #[must_use]
    pub fn specs(&self) -> Vec<&ToolSpec> {
        let mut specs = self
            .tools
            .iter()
            .map(|tool| tool.spec())
            .collect::<Vec<_>>();
        specs.sort_by_key(|spec| spec.name);
        specs
    }

    /// One tool by name.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&dyn Tool> {
        self.tools
            .iter()
            .find(|tool| tool.spec().name == name)
            .map(AsRef::as_ref)
    }

    /// Call a tool, enforcing its timeout and turning panics into errors.
    pub async fn call(&self, name: &str, context: &ToolContext, input: Value) -> Call {
        let Some(tool) = self.get(name) else {
            return Call::failure(ToolError::not_found(format!("no tool named {name}")));
        };
        let spec = tool.spec();
        let future = AssertUnwindSafe(tool.call(context, input)).catch_unwind();
        match tokio::time::timeout(spec.timeout, future).await {
            Err(_) => Call::failure(ToolError::timeout()),
            Ok(Err(panic)) => {
                let detail = panic_message(&panic);
                tracing::error!(tool = spec.name, panic = %detail, "tool panicked");
                Call::failure(ToolError::internal("the tool failed"))
            }
            Ok(Ok(Ok(data))) => Call::success(data),
            Ok(Ok(Err(error))) => {
                if error.code == ToolErrorCode::Internal {
                    tracing::error!(tool = spec.name, error = %error, "tool failed");
                }
                Call::failure(error)
            }
        }
    }
}

fn panic_message(panic: &(dyn std::any::Any + Send)) -> String {
    if let Some(message) = panic.downcast_ref::<&str>() {
        (*message).to_owned()
    } else if let Some(message) = panic.downcast_ref::<String>() {
        message.clone()
    } else {
        "non-string panic".to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::state::AppState;
    use futures_util::future::BoxFuture;
    use std::sync::OnceLock;
    use tempfile::TempDir;

    fn context(dir: &TempDir) -> ToolContext {
        let config = Config {
            data_dir: dir.path().to_path_buf(),
            bind: "127.0.0.1:0".parse().expect("addr"),
            web_dir: dir.path().join("web"),
            max_upload_mb: 16,
            canonical_origin: None,
            features_ai: false,
            llm: None,
        };
        ToolContext {
            state: AppState::new(config).expect("state"),
        }
    }

    struct Panics;
    static PANIC_SPEC: OnceLock<ToolSpec> = OnceLock::new();

    impl Tool for Panics {
        fn spec(&self) -> &ToolSpec {
            PANIC_SPEC.get_or_init(|| {
                ToolSpec::new(
                    "panics",
                    "Always panics",
                    serde_json::json!({ "type": "object" }),
                    super::super::Permission::Read,
                )
            })
        }

        fn call<'a>(
            &'a self,
            _context: &'a ToolContext,
            _input: Value,
        ) -> BoxFuture<'a, Result<Value, ToolError>> {
            Box::pin(async { panic!("boom") })
        }
    }

    #[test]
    fn builtin_tools_are_sorted_and_unique() {
        let registry = super::super::builtin();
        let names = registry
            .specs()
            .into_iter()
            .map(|spec| spec.name)
            .collect::<Vec<_>>();
        assert_eq!(
            names,
            vec![
                "get_book",
                "get_reading_context",
                "list_books",
                "read_section",
                "search_in_book",
                "search_library",
                "verify_quote"
            ]
        );
    }

    #[tokio::test]
    async fn unknown_tools_return_a_not_found_error() {
        let dir = TempDir::new().expect("tempdir");
        let call = super::super::builtin()
            .call("nope", &context(&dir), Value::Null)
            .await;
        assert!(!call.ok);
        assert_eq!(call.error.expect("error").code, ToolErrorCode::NotFound);
    }

    #[tokio::test]
    async fn a_panicking_tool_becomes_an_internal_error() {
        let dir = TempDir::new().expect("tempdir");
        let mut registry = Registry::default();
        registry.register(Box::new(Panics));
        let call = registry.call("panics", &context(&dir), Value::Null).await;
        assert!(!call.ok);
        assert_eq!(call.error.expect("error").code, ToolErrorCode::Internal);
    }
}
