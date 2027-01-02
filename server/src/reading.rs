//! Reading sessions and daily reading statistics.

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::error::{AppError, Result};

/// Longest plausible reading time for one session, in seconds.
pub const MAX_SESSION_SECONDS: i64 = 86_400;

/// A reading session sent by a client.
#[derive(Debug, Deserialize)]
pub struct NewSession {
    /// Client-generated id, so a replayed session is stored once.
    pub id: String,
    /// Book that was read.
    pub book_id: String,
    /// Local date of the session, `YYYY-MM-DD`.
    pub day: String,
    /// Seconds read in this session.
    pub seconds: i64,
}

/// Reading time for one day.
#[derive(Debug, Serialize)]
pub struct DayTotal {
    /// Local date, `YYYY-MM-DD`.
    pub day: String,
    /// Total seconds read that day.
    pub seconds: i64,
}

/// Reading time over a date range.
#[derive(Debug, Serialize)]
pub struct Stats {
    /// Days that have reading time, oldest first.
    pub days: Vec<DayTotal>,
    /// Sum of every day in the range.
    pub total_seconds: i64,
}

/// Store a reading session, ignoring one whose id was already stored.
///
/// # Errors
///
/// Returns a `400` error for an invalid day or duration, a `404` error for an
/// unknown book, or an internal error when the insert fails.
pub fn record(conn: &Connection, session: &NewSession) -> Result<bool> {
    if session.id.trim().is_empty() {
        return Err(AppError::bad_request("invalid_id", "a session needs an id"));
    }
    if !valid_day(&session.day) {
        return Err(AppError::bad_request(
            "invalid_day",
            "the day must be YYYY-MM-DD",
        ));
    }
    if session.seconds <= 0 || session.seconds > MAX_SESSION_SECONDS {
        return Err(AppError::bad_request(
            "invalid_seconds",
            "a session must be between 1 second and one day",
        ));
    }
    let book_live: bool = conn
        .query_row(
            "SELECT 1 FROM books WHERE id = ?1 AND deleted_at IS NULL",
            [&session.book_id],
            |_| Ok(true),
        )
        .optional()?
        .unwrap_or(false);
    if !book_live {
        return Err(AppError::not_found("book not found"));
    }

    let inserted = conn.execute(
        "INSERT OR IGNORE INTO reading_sessions (id, book_id, day, seconds)
         VALUES (?1, ?2, ?3, ?4)",
        params![session.id, session.book_id, session.day, session.seconds],
    )?;
    Ok(inserted > 0)
}

/// Total reading time per day between two dates, inclusive.
///
/// Both bounds default to the last seven days in UTC; the client normally
/// sends its own local dates.
///
/// # Errors
///
/// Returns a `400` error for an invalid range, or an internal error when the
/// query fails.
pub fn stats(conn: &Connection, from: Option<&str>, to: Option<&str>) -> Result<Stats> {
    let (from, to) = match (from, to) {
        (Some(from), Some(to)) => (from.to_owned(), to.to_owned()),
        _ => conn.query_row("SELECT date('now', '-6 days'), date('now')", [], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?,
    };
    if !valid_day(&from) || !valid_day(&to) {
        return Err(AppError::bad_request(
            "invalid_range",
            "both bounds must be YYYY-MM-DD",
        ));
    }
    if from > to {
        return Err(AppError::bad_request(
            "invalid_range",
            "the start date is after the end date",
        ));
    }

    let mut stmt = conn.prepare(
        "SELECT day, SUM(seconds) FROM reading_sessions
         WHERE day >= ?1 AND day <= ?2
         GROUP BY day ORDER BY day",
    )?;
    let days = stmt
        .query_map(params![from, to], |row| {
            Ok(DayTotal {
                day: row.get(0)?,
                seconds: row.get(1)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let total_seconds = days.iter().map(|day| day.seconds).sum();

    Ok(Stats {
        days,
        total_seconds,
    })
}

fn valid_day(day: &str) -> bool {
    let bytes = day.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    let digits = |value: &str| !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit());
    let (year, month, date) = (&day[0..4], &day[5..7], &day[8..10]);
    digits(year)
        && digits(month)
        && digits(date)
        && matches!(month.parse::<u32>(), Ok(1..=12))
        && matches!(date.parse::<u32>(), Ok(1..=31))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_iso_days_only() {
        assert!(valid_day("2026-12-30"));
        assert!(!valid_day("2026-13-01"));
        assert!(!valid_day("2026-1-01"));
        assert!(!valid_day("30-12-2026"));
        assert!(!valid_day(""));
    }
}
