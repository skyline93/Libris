//! User settings, stored as a single JSON row.

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{AppError, Result};
use crate::state::{corrected_timestamp, now_ms};

/// Settings shared by every device.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Daily reading goal in minutes.
    pub daily_goal_minutes: u32,
    /// Default reader appearance, opaque to the server.
    pub reader: Option<Value>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            daily_goal_minutes: 30,
            reader: None,
        }
    }
}

/// Settings together with the time they last changed.
#[derive(Debug, Clone, Serialize)]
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
    /// Default reader appearance.
    #[serde(default)]
    pub reader: Option<Value>,
    /// Time of the edit, from the client's corrected clock. Defaults to the
    /// server time when absent.
    #[serde(default)]
    pub updated_at: Option<i64>,
}

/// What happened to a settings write.
#[derive(Debug)]
pub enum Outcome {
    /// The write was stored.
    Saved(Stored),
    /// The write was older than the stored settings; the current row is returned.
    Stale(Stored),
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

/// Replace the settings, keeping the newest write.
///
/// # Errors
///
/// Returns a `400` error when the goal is out of range, or an internal error
/// when the write fails.
pub fn save(conn: &Connection, update: &Update) -> Result<Outcome> {
    if !(1..=1440).contains(&update.daily_goal_minutes) {
        return Err(AppError::bad_request(
            "invalid_goal",
            "the daily goal must be between 1 and 1440 minutes",
        ));
    }
    let now = now_ms();
    let updated_at = corrected_timestamp(update.updated_at.unwrap_or(now), now);
    let current = get(conn)?;
    if current.updated_at > 0 && updated_at < current.updated_at {
        return Ok(Outcome::Stale(current));
    }

    let settings = Settings {
        daily_goal_minutes: update.daily_goal_minutes,
        reader: update.reader.clone(),
    };
    let value = serde_json::to_string(&settings)
        .map_err(|error| AppError::Config(format!("cannot encode settings: {error}")))?;
    conn.execute(
        "INSERT INTO settings (id, value, updated_at) VALUES (1, ?1, ?2)
         ON CONFLICT(id) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
        params![value, updated_at],
    )?;
    Ok(Outcome::Saved(Stored {
        settings,
        updated_at,
    }))
}
