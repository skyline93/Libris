//! Application error type and its HTTP representation.

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::json;

/// Result alias used across the server.
pub type Result<T> = std::result::Result<T, AppError>;

/// Failures that can end a request or abort startup.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    /// Invalid configuration.
    #[error("configuration error: {0}")]
    Config(String),
    /// Database failure.
    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),
    /// Database pool failure.
    #[error("database pool error: {0}")]
    Pool(#[from] r2d2::Error),
    /// Filesystem failure.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

impl AppError {
    fn code(&self) -> &'static str {
        match self {
            Self::Config(_) => "config_error",
            Self::Database(_) | Self::Pool(_) => "database_error",
            Self::Io(_) => "io_error",
        }
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        tracing::error!(error = %self, "request failed");
        let body = json!({ "error": { "code": self.code(), "message": self.to_string() } });
        (StatusCode::INTERNAL_SERVER_ERROR, Json(body)).into_response()
    }
}
