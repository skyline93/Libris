//! Liveness endpoint for deployment checks.

use axum::Json;
use serde_json::{Value, json};

/// Return a fixed status payload.
pub async fn health() -> Json<Value> {
    Json(json!({
        "status": "ok",
        "version": env!("CARGO_PKG_VERSION"),
    }))
}
