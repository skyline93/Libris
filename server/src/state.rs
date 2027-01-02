//! Shared application state handed to every request.

use std::sync::Arc;

use crate::auth::Auth;
use crate::config::Config;
use crate::db::Db;
use crate::llm::Llm;

/// State cloned into each request by the router.
#[derive(Clone)]
pub struct AppState {
    /// Runtime configuration.
    pub config: Arc<Config>,
    /// Database handle.
    pub db: Db,
    /// Single-user authentication state.
    pub auth: Auth,
    /// Inference client, when an endpoint is configured.
    pub llm: Option<Llm>,
}

impl AppState {
    /// Build the state for a configuration.
    ///
    /// # Errors
    ///
    /// Returns an error when the database cannot be opened or migrated.
    pub fn new(config: Config) -> crate::error::Result<Self> {
        let db = Db::open(&config.data_dir.join("libris.db"))?;
        let auth = Auth::new(db.clone())?;
        let llm = match config.llm.clone() {
            Some(llm) => Some(
                Llm::new(llm, db.clone())
                    .map_err(|error| crate::error::AppError::Config(error.to_string()))?,
            ),
            None => None,
        };
        Ok(Self {
            config: Arc::new(config),
            db,
            auth,
            llm,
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

/// Largest clock difference a client timestamp may have and still be trusted.
pub const MAX_CLOCK_SKEW_MS: i64 = 10 * 60 * 1000;

/// Replace a client timestamp with the server time when the two disagree by
/// more than [`MAX_CLOCK_SKEW_MS`].
///
/// Last-write-wins compares client timestamps, so a badly set client clock
/// would otherwise win or lose every conflict.
#[must_use]
pub fn corrected_timestamp(client_ts: i64, now: i64) -> i64 {
    let skew = (i128::from(client_ts) - i128::from(now)).abs();
    if skew > i128::from(MAX_CLOCK_SKEW_MS) {
        now
    } else {
        client_ts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_timestamps_within_the_allowed_skew() {
        let now = 1_000_000_000;
        assert_eq!(corrected_timestamp(now, now), now);
        assert_eq!(
            corrected_timestamp(now + MAX_CLOCK_SKEW_MS, now),
            now + MAX_CLOCK_SKEW_MS
        );
        assert_eq!(
            corrected_timestamp(now - MAX_CLOCK_SKEW_MS, now),
            now - MAX_CLOCK_SKEW_MS
        );
    }

    #[test]
    fn replaces_timestamps_beyond_the_allowed_skew() {
        let now = 1_000_000_000;
        assert_eq!(corrected_timestamp(now + MAX_CLOCK_SKEW_MS + 1, now), now);
        assert_eq!(corrected_timestamp(now - MAX_CLOCK_SKEW_MS - 1, now), now);
        assert_eq!(corrected_timestamp(0, now), now);
    }
}
