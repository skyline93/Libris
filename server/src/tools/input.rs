//! Input validation shared by tools.
//!
//! Each tool validates by hand against its declared schema. The helpers here
//! keep the error codes and messages uniform.

use serde_json::{Map, Value};

use super::ToolError;
use crate::error::AppError;

/// Largest page a read tool returns.
pub(crate) const MAX_LIMIT: usize = 200;

/// Treat `null` as an empty object and reject anything else.
pub(crate) fn object(input: Value) -> Result<Map<String, Value>, ToolError> {
    match input {
        Value::Null => Ok(Map::new()),
        Value::Object(map) => Ok(map),
        _ => Err(ToolError::invalid_input("input must be a JSON object")),
    }
}

/// Read an optional string field.
pub(crate) fn string(input: &Map<String, Value>, key: &str) -> Result<Option<String>, ToolError> {
    match input.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => Ok(Some(value.clone())),
        Some(_) => Err(ToolError::invalid_input(format!("{key} must be a string"))),
    }
}

/// Read a required, non-blank string field.
pub(crate) fn required_string(input: &Map<String, Value>, key: &str) -> Result<String, ToolError> {
    string(input, key)?
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| ToolError::invalid_input(format!("{key} is required")))
}

/// Read an optional integer field.
pub(crate) fn integer(input: &Map<String, Value>, key: &str) -> Result<Option<i64>, ToolError> {
    match input.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(number)) => number
            .as_i64()
            .map(Some)
            .ok_or_else(|| ToolError::invalid_input(format!("{key} must be an integer"))),
        Some(_) => Err(ToolError::invalid_input(format!(
            "{key} must be an integer"
        ))),
    }
}

/// Read a required integer field.
pub(crate) fn required_integer(input: &Map<String, Value>, key: &str) -> Result<i64, ToolError> {
    integer(input, key)?.ok_or_else(|| ToolError::invalid_input(format!("{key} is required")))
}

/// Read an optional page size between 1 and [`MAX_LIMIT`].
pub(crate) fn limit(input: &Map<String, Value>, default: usize) -> Result<usize, ToolError> {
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

/// Log an application failure and return an opaque internal tool error.
pub(crate) fn internal(error: &AppError) -> ToolError {
    tracing::error!(%error, "tool call failed");
    ToolError::internal("the library could not be read")
}
