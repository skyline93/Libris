//! Read-only library tools.
//!
//! These are the first entries in the registry and demonstrate the shape every
//! later tool follows: a declared schema, manual validation with
//! `invalid_input`, domain calls through the repositories, and JSON data.

use std::sync::LazyLock;

use futures_util::future::BoxFuture;
use serde_json::{Map, Value, json};

use crate::books::repo;
use crate::search;

use super::{Permission, Tool, ToolContext, ToolError, ToolSpec};

const DEFAULT_LIMIT: usize = 20;
const MAX_LIMIT: usize = 200;

static LIST_BOOKS: LazyLock<ToolSpec> = LazyLock::new(|| {
    ToolSpec::new(
        "list_books",
        "List books in the library, newest first, optionally filtered by reading status.",
        json!({
            "type": "object",
            "properties": {
                "limit": { "type": "integer", "minimum": 1, "maximum": MAX_LIMIT },
                "status": { "type": "string", "enum": ["none", "want", "reading", "finished"] }
            },
            "additionalProperties": false
        }),
        Permission::Read,
    )
});

static GET_BOOK: LazyLock<ToolSpec> = LazyLock::new(|| {
    ToolSpec::new(
        "get_book",
        "Fetch one book's metadata, table of contents and reading status.",
        json!({
            "type": "object",
            "properties": { "book_id": { "type": "string" } },
            "required": ["book_id"],
            "additionalProperties": false
        }),
        Permission::Read,
    )
});

static SEARCH_LIBRARY: LazyLock<ToolSpec> = LazyLock::new(|| {
    ToolSpec::new(
        "search_library",
        "Search the text of every book and return passages with book and chapter targets.",
        json!({
            "type": "object",
            "properties": {
                "q": { "type": "string", "minLength": 1 },
                "limit": { "type": "integer", "minimum": 1, "maximum": 50 }
            },
            "required": ["q"],
            "additionalProperties": false
        }),
        Permission::Read,
    )
});

/// List books.
pub struct ListBooks;

impl Tool for ListBooks {
    fn spec(&self) -> &ToolSpec {
        &LIST_BOOKS
    }

    fn call<'a>(
        &'a self,
        context: &'a ToolContext,
        input: Value,
    ) -> BoxFuture<'a, Result<Value, ToolError>> {
        Box::pin(async move {
            let input = object(input)?;
            let status = string(&input, "status")?;
            let conn = context.state.db.conn().map_err(|error| internal(&error))?;
            let books = repo::list(
                &conn,
                &repo::ListQuery {
                    sort: Some("recent".to_owned()),
                    status,
                    collection: None,
                    q: None,
                },
            )
            .map_err(|error| internal(&error))?;
            let limit = limit(&input, DEFAULT_LIMIT)?;
            let books = books.into_iter().take(limit).collect::<Vec<_>>();
            Ok(json!({ "books": books }))
        })
    }
}

/// Fetch one book.
pub struct GetBook;

impl Tool for GetBook {
    fn spec(&self) -> &ToolSpec {
        &GET_BOOK
    }

    fn call<'a>(
        &'a self,
        context: &'a ToolContext,
        input: Value,
    ) -> BoxFuture<'a, Result<Value, ToolError>> {
        Box::pin(async move {
            let input = object(input)?;
            let id = required_string(&input, "book_id")?;
            let conn = context.state.db.conn().map_err(|error| internal(&error))?;
            let book = repo::get(&conn, &id)
                .map_err(|error| internal(&error))?
                .ok_or_else(|| ToolError::not_found(format!("no book with id {id}")))?;
            Ok(json!(book))
        })
    }
}

/// Search the library.
pub struct SearchLibrary;

impl Tool for SearchLibrary {
    fn spec(&self) -> &ToolSpec {
        &SEARCH_LIBRARY
    }

    fn call<'a>(
        &'a self,
        context: &'a ToolContext,
        input: Value,
    ) -> BoxFuture<'a, Result<Value, ToolError>> {
        Box::pin(async move {
            let input = object(input)?;
            let query = required_string(&input, "q")?;
            let limit = limit(&input, DEFAULT_LIMIT)?;
            let conn = context.state.db.conn().map_err(|error| internal(&error))?;
            let hits = search::search(&conn, &query, limit).map_err(|error| internal(&error))?;
            Ok(json!({ "hits": hits }))
        })
    }
}

fn object(input: Value) -> Result<Map<String, Value>, ToolError> {
    match input {
        Value::Null => Ok(Map::new()),
        Value::Object(map) => Ok(map),
        _ => Err(ToolError::invalid_input("input must be a JSON object")),
    }
}

fn string(input: &Map<String, Value>, key: &str) -> Result<Option<String>, ToolError> {
    match input.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => Ok(Some(value.clone())),
        Some(_) => Err(ToolError::invalid_input(format!("{key} must be a string"))),
    }
}

fn required_string(input: &Map<String, Value>, key: &str) -> Result<String, ToolError> {
    string(input, key)?
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| ToolError::invalid_input(format!("{key} is required")))
}

fn limit(input: &Map<String, Value>, default: usize) -> Result<usize, ToolError> {
    match input.get("limit") {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Number(number)) => {
            let value = number
                .as_u64()
                .and_then(|value| usize::try_from(value).ok())
                .filter(|value| (1..=MAX_LIMIT).contains(value))
                .ok_or_else(|| {
                    ToolError::invalid_input(format!("limit must be between 1 and {MAX_LIMIT}"))
                })?;
            Ok(value)
        }
        Some(_) => Err(ToolError::invalid_input("limit must be an integer")),
    }
}

fn internal(error: &crate::error::AppError) -> ToolError {
    tracing::error!(%error, "tool call failed");
    ToolError::internal("the library could not be read")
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
        };
        let state = AppState::new(config).expect("state");
        // Use the test fixture through the public common module is not
        // possible inside the crate; build the smallest book row instead.
        let conn = state.db.conn().expect("conn");
        repo::insert(
            &conn,
            &repo::NewBook {
                file_hash: "hash",
                file_size: 10,
                title: "Tool Book",
                authors: &["Ada".to_owned()],
                language: None,
                publisher: None,
                description: None,
                published_at: None,
                toc: &[],
                cover_ext: None,
                section_count: 1,
            },
        )
        .expect("insert");
        ToolContext { state }
    }

    #[tokio::test]
    async fn list_books_returns_library_rows() {
        let dir = TempDir::new().expect("tempdir");
        let context = context(&dir);
        let call = super::super::builtin()
            .call("list_books", &context, json!({ "limit": 10 }))
            .await;
        assert!(call.ok, "{:?}", call.error);
        let data = call.data.expect("data");
        assert_eq!(data["books"][0]["title"], "Tool Book");
    }

    #[tokio::test]
    async fn invalid_input_names_the_field() {
        let dir = TempDir::new().expect("tempdir");
        let context = context(&dir);
        let call = super::super::builtin()
            .call("get_book", &context, json!({}))
            .await;
        assert!(!call.ok);
        let error = call.error.expect("error");
        assert_eq!(error.code, super::super::ToolErrorCode::InvalidInput);
        assert!(error.message.contains("book_id"));

        let call = super::super::builtin()
            .call("list_books", &context, json!({ "limit": 0 }))
            .await;
        assert!(!call.ok);
        assert_eq!(
            call.error.expect("error").code,
            super::super::ToolErrorCode::InvalidInput
        );
    }

    #[tokio::test]
    async fn missing_books_are_not_found() {
        let dir = TempDir::new().expect("tempdir");
        let context = context(&dir);
        let call = super::super::builtin()
            .call("get_book", &context, json!({ "book_id": "nope" }))
            .await;
        assert!(!call.ok);
        assert_eq!(
            call.error.expect("error").code,
            super::super::ToolErrorCode::NotFound
        );
    }
}
