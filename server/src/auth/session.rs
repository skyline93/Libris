//! Browser sessions: an opaque cookie value whose hash is stored in SQLite.

use axum_extra::extract::cookie::{Cookie, SameSite};
use rusqlite::{Connection, OptionalExtension, params};

use super::secret;
use crate::error::Result;

/// Name of the session cookie.
pub const COOKIE_NAME: &str = "libris_session";

/// Do not write `last_seen_at` on every request; a minute of resolution is
/// enough to show activity and keeps the database quiet.
const TOUCH_INTERVAL_MS: i64 = 60_000;

/// Create a session and return the raw cookie value.
pub fn create(
    conn: &Connection,
    now: i64,
    ttl_ms: i64,
    user_agent: Option<&str>,
) -> Result<String> {
    conn.execute(
        "DELETE FROM sessions WHERE expires_at <= ?1 OR revoked_at IS NOT NULL",
        [now],
    )?;
    let raw = secret::random_hex(32);
    let id = secret::random_hex(16);
    conn.execute(
        "INSERT INTO sessions (id, token_hash, created_at, last_seen_at, expires_at, user_agent)
         VALUES (?1, ?2, ?3, ?3, ?4, ?5)",
        params![
            id,
            secret::hash(&raw),
            now,
            now + ttl_ms,
            user_agent.map(|agent| agent.chars().take(512).collect::<String>())
        ],
    )?;
    Ok(raw)
}

/// Resolve a raw cookie value to its session id, refreshing `last_seen_at`.
pub fn authenticate(conn: &Connection, raw: &str, now: i64) -> Result<Option<String>> {
    let row: Option<(String, i64)> = conn
        .query_row(
            "SELECT id, last_seen_at FROM sessions
             WHERE token_hash = ?1 AND revoked_at IS NULL AND expires_at > ?2",
            params![secret::hash(raw), now],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let Some((id, last_seen_at)) = row else {
        return Ok(None);
    };
    if now - last_seen_at >= TOUCH_INTERVAL_MS {
        conn.execute(
            "UPDATE sessions SET last_seen_at = ?2 WHERE id = ?1",
            params![id, now],
        )?;
    }
    Ok(Some(id))
}

/// Revoke one session by its raw cookie value.
pub fn revoke(conn: &Connection, raw: &str) -> Result<()> {
    conn.execute(
        "UPDATE sessions SET revoked_at = ?2 WHERE token_hash = ?1 AND revoked_at IS NULL",
        params![secret::hash(raw), crate::state::now_ms()],
    )?;
    Ok(())
}

/// Revoke every session.
pub fn revoke_all(conn: &Connection) -> Result<()> {
    conn.execute(
        "UPDATE sessions SET revoked_at = ?1 WHERE revoked_at IS NULL",
        [crate::state::now_ms()],
    )?;
    Ok(())
}

/// The `Set-Cookie` value that starts a session.
#[must_use]
pub fn cookie(raw: &str, secure: bool, ttl_ms: i64) -> Cookie<'static> {
    Cookie::build((COOKIE_NAME, raw.to_owned()))
        .http_only(true)
        .same_site(SameSite::Lax)
        .path("/")
        .secure(secure)
        .max_age(::cookie::time::Duration::milliseconds(ttl_ms))
        .build()
}

/// The `Set-Cookie` value that ends a session.
#[must_use]
pub fn clear_cookie(secure: bool) -> Cookie<'static> {
    Cookie::build((COOKIE_NAME, ""))
        .http_only(true)
        .same_site(SameSite::Lax)
        .path("/")
        .secure(secure)
        .max_age(::cookie::time::Duration::ZERO)
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    fn db() -> Db {
        Db::open_in_memory().expect("database")
    }

    #[test]
    fn a_created_session_authenticates_once() {
        let db = db();
        let conn = db.conn().expect("connection");
        let raw = create(&conn, 1_000, 10_000, Some("test")).expect("create");
        let first = authenticate(&conn, &raw, 2_000).expect("auth").expect("id");
        assert_eq!(authenticate(&conn, &raw, 2_000).expect("auth"), Some(first));
        assert_eq!(authenticate(&conn, "nope", 2_000).expect("auth"), None);
        revoke(&conn, &raw).expect("revoke");
        assert_eq!(authenticate(&conn, &raw, 2_000).expect("auth"), None);
    }

    #[test]
    fn expired_sessions_do_not_authenticate_and_are_pruned() {
        let db = db();
        let conn = db.conn().expect("connection");
        let raw = create(&conn, 1_000, 500, None).expect("create");
        assert_eq!(authenticate(&conn, &raw, 2_000).expect("auth"), None);
        create(&conn, 2_000, 500, None).expect("create");
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM sessions", [], |row| row.get(0))
            .expect("count");
        assert_eq!(count, 1);
    }

    #[test]
    fn revoke_all_ends_every_session() {
        let db = db();
        let conn = db.conn().expect("connection");
        let first = create(&conn, 1_000, 10_000, None).expect("create");
        let second = create(&conn, 1_000, 10_000, None).expect("create");
        revoke_all(&conn).expect("revoke");
        assert_eq!(authenticate(&conn, &first, 2_000).expect("auth"), None);
        assert_eq!(authenticate(&conn, &second, 2_000).expect("auth"), None);
    }
}
