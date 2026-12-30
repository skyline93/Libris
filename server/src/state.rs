//! Shared application state handed to every request.

use std::sync::Arc;

use crate::config::Config;
use crate::db::Db;

/// State cloned into each request by the router.
#[derive(Clone)]
pub struct AppState {
    /// Runtime configuration.
    pub config: Arc<Config>,
    /// Database handle.
    pub db: Db,
}

impl AppState {
    /// Build the state for a configuration.
    ///
    /// # Errors
    ///
    /// Returns an error when the database cannot be opened or migrated.
    pub fn new(config: Config) -> crate::error::Result<Self> {
        let db = Db::open(&config.data_dir.join("libris.db"))?;
        Ok(Self {
            config: Arc::new(config),
            db,
        })
    }
}

/// Current server time in Unix milliseconds.
#[must_use]
pub fn now_ms() -> i64 {
    i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis(),
    )
    .unwrap_or_default()
}
