//! Stable tool failures.
//!
//! The codes are part of the contract: an MCP client, the assistant and the
//! CLI branch on them, so they may be added to but never renamed.

use serde::Serialize;

/// Machine-readable failure kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolErrorCode {
    /// The input did not match the tool's schema.
    InvalidInput,
    /// The requested record does not exist, or is not visible.
    NotFound,
    /// The caller lacks the permission the tool requires.
    Forbidden,
    /// The tool did not finish within its timeout.
    Timeout,
    /// The tool failed unexpectedly. Details are logged, not returned.
    Internal,
    /// The model budget for this request is exhausted.
    BudgetExhausted,
}

impl ToolErrorCode {
    /// Name used on the wire.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::InvalidInput => "invalid_input",
            Self::NotFound => "not_found",
            Self::Forbidden => "forbidden",
            Self::Timeout => "timeout",
            Self::Internal => "internal",
            Self::BudgetExhausted => "budget_exhausted",
        }
    }
}

/// A failed tool call.
#[derive(Debug, Clone, Serialize)]
pub struct ToolError {
    /// Stable kind.
    pub code: ToolErrorCode,
    /// Human-readable explanation, safe to show to a user.
    pub message: String,
}

impl ToolError {
    /// Build an error.
    #[must_use]
    pub fn new(code: ToolErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    /// The input was missing or malformed.
    #[must_use]
    pub fn invalid_input(message: impl Into<String>) -> Self {
        Self::new(ToolErrorCode::InvalidInput, message)
    }

    /// The record does not exist.
    #[must_use]
    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(ToolErrorCode::NotFound, message)
    }

    /// The caller may not use this tool.
    #[must_use]
    pub fn forbidden(message: impl Into<String>) -> Self {
        Self::new(ToolErrorCode::Forbidden, message)
    }

    /// The tool ran past its deadline.
    #[must_use]
    pub fn timeout() -> Self {
        Self::new(ToolErrorCode::Timeout, "the tool took too long")
    }

    /// An unexpected failure; the detail stays in the server log.
    #[must_use]
    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(ToolErrorCode::Internal, message)
    }
}

impl std::fmt::Display for ToolError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}: {}", self.code.as_str(), self.message)
    }
}

impl std::error::Error for ToolError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_stable() {
        assert_eq!(ToolErrorCode::InvalidInput.as_str(), "invalid_input");
        assert_eq!(ToolErrorCode::BudgetExhausted.as_str(), "budget_exhausted");
    }
}
