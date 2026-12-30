//! User settings, stored as a single JSON row.

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::error::{AppError, Result};

/// Settings shared by every device.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Daily reading goal in minutes.
    pub daily_goal_minutes: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            daily_goal_minutes: 30,
        }
    }
}

/// Settings together with the time they last changed.
#[derive(Debug, Serialize)]
pub struct Stored {
    /// The settings themselves, flattened into the response.
    #[serde(flatten)]
    pub settings: Settings,
    /// Last write, in Unix milliseconds; zero means never written.
    pub updated_at: i64,
}

/// Fields a client may change.
#[derive(Debug, Deserialize)]
pub struct Update {
    /// Daily reading goal in minutes.
    pub daily_goal_minutes: u32,
}

/// Read the settings, falling back to defaults.
///
/// # Errors
///
/// Returns an error when the query fails.
pub fn get(conn: &Connection) -> Result<Stored> {
    let row = conn
        .query_row(
            "SELECT value, updated_at FROM settings WHERE id = 1",
            [],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)),
        )
        .optional()?;
    Ok(match row {
        Some((value, updated_at)) => Stored {
            settings: serde_json::from_str(&value).unwrap_or_default(),
            updated_at,
        },
        None => Stored {
            settings: Settings::default(),
            updated_at: 0,
        },
    })
}

/// Replace the settings.
///
/// # Errors
///
/// Returns a `400` error when the goal is out of range, or an internal error
/// when the write fails.
pub fn save(conn: &Connection, update: &Update) -> Result<Stored> {
    if !(1..=1440).contains(&update.daily_goal_minutes) {
        return Err(AppError::bad_request(
            "invalid_goal",
            "the daily goal must be between 1 and 1440 minutes",
        ));
    }
    let settings = Settings {
        daily_goal_minutes: update.daily_goal_minutes,
    };
    let value = serde_json::to_string(&settings)
        .map_err(|error| AppError::Config(format!("cannot encode settings: {error}")))?;
    let updated_at = crate::state::now_ms();
    conn.execute(
        "INSERT INTO settings (id, value, updated_at) VALUES (1, ?1, ?2)
         ON CONFLICT(id) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
        params![value, updated_at],
    )?;
    Ok(Stored {
        settings,
        updated_at,
    })
}
