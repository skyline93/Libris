//! Tests for the module above.

use super::*;
use crate::config::Config;
use crate::state::AppState;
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

#[test]
fn the_reading_tools_are_declared() {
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
async fn missing_books_and_sections_are_errors() {
    let dir = TempDir::new().expect("tempdir");
    let context = context(&dir);
    let call = super::super::builtin()
        .call(
            "read_section",
            &context,
            json!({ "book_id": "nope", "section": 0 }),
        )
        .await;
    assert!(!call.ok);
    assert_eq!(
        call.error.expect("error").code,
        super::super::ToolErrorCode::NotFound
    );

    let call = super::super::builtin()
        .call("verify_quote", &context, json!({ "quote": "x" }))
        .await;
    assert!(!call.ok);
    assert_eq!(
        call.error.expect("error").code,
        super::super::ToolErrorCode::InvalidInput
    );
}
