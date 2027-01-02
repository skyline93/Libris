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
    /// A request the server refused, with its status and stable error code.
    #[error("{message}")]
    Request {
        /// HTTP status to send back.
        status: StatusCode,
        /// Stable machine-readable code.
        code: &'static str,
        /// Human-readable message.
        message: String,
    },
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
    /// A malformed or unsupported request body.
    #[must_use]
    pub fn bad_request(code: &'static str, message: impl Into<String>) -> Self {
        Self::Request {
            status: StatusCode::BAD_REQUEST,
            code,
            message: message.into(),
        }
    }

    /// A resource that does not exist.
    #[must_use]
    pub fn not_found(message: impl Into<String>) -> Self {
        Self::Request {
            status: StatusCode::NOT_FOUND,
            code: "not_found",
            message: message.into(),
        }
    }

    /// A body larger than the configured limit.
    #[must_use]
    pub fn payload_too_large(limit_mb: u64) -> Self {
        Self::Request {
            status: StatusCode::PAYLOAD_TOO_LARGE,
            code: "payload_too_large",
            message: format!("file exceeds the {limit_mb} MB upload limit"),
        }
    }

    /// A body whose format the server does not support.
    #[must_use]
    pub fn unsupported_media_type(message: impl Into<String>) -> Self {
        Self::Request {
            status: StatusCode::UNSUPPORTED_MEDIA_TYPE,
            code: "unsupported_media_type",
            message: message.into(),
        }
    }

    /// The request did not carry credentials the server accepts.
    #[must_use]
    pub fn unauthenticated() -> Self {
        Self::Request {
            status: StatusCode::UNAUTHORIZED,
            code: "unauthenticated",
            message: "sign in to use this endpoint".to_owned(),
        }
    }

    /// The credentials are valid but do not grant the required scope.
    #[must_use]
    pub fn forbidden(code: &'static str, message: impl Into<String>) -> Self {
        Self::Request {
            status: StatusCode::FORBIDDEN,
            code,
            message: message.into(),
        }
    }

    /// A conflict with the current state of the server.
    #[must_use]
    pub fn conflict(code: &'static str, message: impl Into<String>) -> Self {
        Self::Request {
            status: StatusCode::CONFLICT,
            code,
            message: message.into(),
        }
    }

    /// An unexpected internal failure with a stable code.
    #[must_use]
    pub fn internal(code: &'static str, message: impl Into<String>) -> Self {
        Self::Request {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            code,
            message: message.into(),
        }
    }

    fn code(&self) -> &'static str {
        match self {
            Self::Request { code, .. } => code,
            Self::Config(_) => "config_error",
            Self::Database(_) | Self::Pool(_) => "database_error",
            Self::Io(_) => "io_error",
        }
    }

    fn status(&self) -> StatusCode {
        match self {
            Self::Request { status, .. } => *status,
            Self::Config(_) | Self::Database(_) | Self::Pool(_) | Self::Io(_) => {
                StatusCode::INTERNAL_SERVER_ERROR
            }
        }
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let status = self.status();
        if status.is_server_error() {
            tracing::error!(error = %self, "request failed");
        }
        let body = json!({ "error": { "code": self.code(), "message": self.to_string() } });
        (status, Json(body)).into_response()
    }
}
