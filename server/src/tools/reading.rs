//! Reading tools: passages, in-book search and quote verification.

use std::sync::LazyLock;

use futures_util::future::BoxFuture;
use serde_json::{Value, json};

use super::input::{integer, internal, limit, object, required_integer, required_string};
use super::{Permission, Tool, ToolContext, ToolError, ToolSpec};
use crate::assistant::citation::{self, Citation};
use crate::assistant::retrieval;
use crate::assistant::scope::Scope;
use crate::books::{passages, progress, repo};
use crate::state::now_ms;

const DEFAULT_LIMIT: usize = 20;

static READ_SECTION: LazyLock<ToolSpec> = LazyLock::new(|| {
    ToolSpec::new(
        "read_section",
        "Read one chapter as passages, up to the reader's current position.",
        json!({
            "type": "object",
            "properties": {
                "book_id": { "type": "string" },
                "section": { "type": "integer", "minimum": 0 }
            },
            "required": ["book_id", "section"],
            "additionalProperties": false
        }),
        Permission::Read,
    )
});

static SEARCH_IN_BOOK: LazyLock<ToolSpec> = LazyLock::new(|| {
    ToolSpec::new(
        "search_in_book",
        "Search one book's passages, limited to the reader's current position.",
        json!({
            "type": "object",
            "properties": {
                "book_id": { "type": "string" },
                "q": { "type": "string", "minLength": 1 },
                "limit": { "type": "integer", "minimum": 1, "maximum": 50 }
            },
            "required": ["book_id", "q"],
            "additionalProperties": false
        }),
        Permission::Read,
    )
});

static READING_CONTEXT: LazyLock<ToolSpec> = LazyLock::new(|| {
    ToolSpec::new(
        "get_reading_context",
        "Return a book's metadata, progress and the passages around the reader's position.",
        json!({
            "type": "object",
            "properties": {
                "book_id": { "type": "string" },
                "section": { "type": "integer", "minimum": 0 }
            },
            "required": ["book_id"],
            "additionalProperties": false
        }),
        Permission::Read,
    )
});

static VERIFY_QUOTE: LazyLock<ToolSpec> = LazyLock::new(|| {
    ToolSpec::new(
        "verify_quote",
        "Check that a quote appears verbatim in a passage and return its citation.",
        json!({
            "type": "object",
            "properties": {
                "passage_id": { "type": "string" },
                "quote": { "type": "string", "minLength": 1 }
            },
            "required": ["passage_id", "quote"],
            "additionalProperties": false
        }),
        Permission::Read,
    )
});

/// Read one chapter as passages.
pub struct ReadSection;

impl Tool for ReadSection {
    fn spec(&self) -> &ToolSpec {
        &READ_SECTION
    }

    fn call<'a>(
        &'a self,
        context: &'a ToolContext,
        input: Value,
    ) -> BoxFuture<'a, Result<Value, ToolError>> {
        Box::pin(async move {
            let input = object(input)?;
            let book_id = required_string(&input, "book_id")?;
            let section = required_integer(&input, "section")?;
            let conn = context.state.db.conn().map_err(|error| internal(&error))?;
            ensure_book(&conn, &book_id)?;
            let scope = Scope::for_reader(&conn, &book_id).map_err(|error| internal(&error))?;
            if !scope.sees(&book_id, section) {
                return Err(ToolError::forbidden(
                    "the section is beyond the reader's position",
                ));
            }
            let found = passages::for_section(&conn, &book_id, section)
                .map_err(|error| internal(&error))?;
            Ok(json!({ "book_id": book_id, "section": section, "passages": found }))
        })
    }
}

/// Search one book within the reader's scope.
pub struct SearchInBook;

impl Tool for SearchInBook {
    fn spec(&self) -> &ToolSpec {
        &SEARCH_IN_BOOK
    }

    fn call<'a>(
        &'a self,
        context: &'a ToolContext,
        input: Value,
    ) -> BoxFuture<'a, Result<Value, ToolError>> {
        Box::pin(async move {
            let input = object(input)?;
            let book_id = required_string(&input, "book_id")?;
            let query = required_string(&input, "q")?;
            let limit = limit(&input, DEFAULT_LIMIT)?;
            let conn = context.state.db.conn().map_err(|error| internal(&error))?;
            ensure_book(&conn, &book_id)?;
            let scope = Scope::for_reader(&conn, &book_id).map_err(|error| internal(&error))?;
            let hits = retrieval::search_fts(&conn, &query, &scope, limit)
                .map_err(|error| internal(&error))?;
            Ok(json!({
                "book_id": book_id,
                "through_section": scope.cap(&book_id),
                "passages": hits
                    .into_iter()
                    .map(|hit| json!({ "passage": hit.passage, "score": hit.score }))
                    .collect::<Vec<_>>()
            }))
        })
    }
}

/// Metadata, progress and the visible passages of one section.
pub struct ReadingContext;

impl Tool for ReadingContext {
    fn spec(&self) -> &ToolSpec {
        &READING_CONTEXT
    }

    fn call<'a>(
        &'a self,
        context: &'a ToolContext,
        input: Value,
    ) -> BoxFuture<'a, Result<Value, ToolError>> {
        Box::pin(async move {
            let input = object(input)?;
            let book_id = required_string(&input, "book_id")?;
            let requested = integer(&input, "section")?;
            let conn = context.state.db.conn().map_err(|error| internal(&error))?;
            let book = repo::get(&conn, &book_id)
                .map_err(|error| internal(&error))?
                .ok_or_else(|| ToolError::not_found(format!("no book with id {book_id}")))?;
            let scope = Scope::for_reader(&conn, &book_id).map_err(|error| internal(&error))?;
            let section = requested.unwrap_or_else(|| scope.cap(&book_id).unwrap_or(0));
            if !scope.sees(&book_id, section) {
                return Err(ToolError::forbidden(
                    "the section is beyond the reader's position",
                ));
            }
            let found = passages::for_section(&conn, &book_id, section)
                .map_err(|error| internal(&error))?;
            let progress = progress::get(&conn, &book_id).map_err(|error| internal(&error))?;
            Ok(json!({
                "book": book,
                "progress": progress,
                "through_section": scope.cap(&book_id),
                "section": section,
                "passages": found,
                "now": now_ms(),
            }))
        })
    }
}

/// Check a quote and turn it into a citation.
pub struct VerifyQuote;

impl Tool for VerifyQuote {
    fn spec(&self) -> &ToolSpec {
        &VERIFY_QUOTE
    }

    fn call<'a>(
        &'a self,
        context: &'a ToolContext,
        input: Value,
    ) -> BoxFuture<'a, Result<Value, ToolError>> {
        Box::pin(async move {
            let input = object(input)?;
            let passage_id = required_string(&input, "passage_id")?;
            let quote = required_string(&input, "quote")?;
            let book_id = passage_id
                .split(':')
                .next()
                .filter(|book| !book.is_empty())
                .ok_or_else(|| ToolError::invalid_input("passage_id is malformed"))?
                .to_owned();
            let conn = context.state.db.conn().map_err(|error| internal(&error))?;
            let found = passages::get(&conn, &book_id, &passage_id)
                .map_err(|error| internal(&error))?
                .ok_or_else(|| ToolError::not_found(format!("no passage {passage_id}")))?;
            let scope = Scope::for_reader(&conn, &book_id).map_err(|error| internal(&error))?;
            let version = passages::text_version(&conn, &book_id)
                .map_err(|error| internal(&error))?
                .unwrap_or(0);
            let citation = Citation::new(&found, version, quote);
            match citation::validate(&citation, &found, &scope) {
                Ok(()) => {
                    let https = context
                        .state
                        .config
                        .canonical_origin
                        .as_deref()
                        .map(|origin| citation.https_uri(origin));
                    Ok(json!({
                        "valid": true,
                        "citation": citation,
                        "uri": citation.uri(),
                        "https_uri": https,
                    }))
                }
                Err(problem) => Ok(json!({
                    "valid": false,
                    "reason": problem.as_str(),
                })),
            }
        })
    }
}

fn ensure_book(conn: &rusqlite::Connection, book_id: &str) -> Result<(), ToolError> {
    let found = repo::get(conn, book_id).map_err(|error| internal(&error))?;
    match found {
        Some(_) => Ok(()),
        None => Err(ToolError::not_found(format!("no book with id {book_id}"))),
    }
}

#[cfg(test)]
mod tests {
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
}
