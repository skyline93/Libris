//! Client bootstrap: server version, feature flags and server time.

use axum::Json;
use axum::extract::State;
use serde::Serialize;

use crate::state::{AppState, now_ms};

/// Values the frontend reads once at startup.
#[derive(Debug, Serialize)]
pub struct ClientConfig {
    /// Server version.
    pub version: &'static str,
    /// Server time in Unix milliseconds, used to correct the local clock.
    pub server_time: i64,
    /// Optional features the server exposes.
    pub features: Features,
}

/// Feature flags. Everything is off until the feature ships.
#[derive(Debug, Serialize)]
pub struct Features {
    /// AI assistant endpoints.
    pub ai: bool,
    /// Notes and knowledge-base export.
    pub notes: bool,
}

/// Return the client bootstrap payload.
pub async fn config(State(_state): State<AppState>) -> Json<ClientConfig> {
    Json(ClientConfig {
        version: env!("CARGO_PKG_VERSION"),
        server_time: now_ms(),
        features: Features {
            ai: false,
            notes: false,
        },
    })
}
