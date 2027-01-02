//! Bearer tokens for MCP clients and scripts.

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use super::secret;
use crate::error::{AppError, Result};

/// Prefix that makes a token recognisable in logs and configuration.
const TOKEN_PREFIX: &str = "libris_";

/// Do not write `last_used_at` on every request.
const TOUCH_INTERVAL_MS: i64 = 60_000;

/// A capability granted to a bearer token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    /// Read books, search and annotations.
    Read,
    /// Create, update and delete library data.
    Write,
    /// Spend the model budget.
    Ai,
    /// Use the MCP endpoint.
    Mcp,
}

impl Scope {
    /// Every scope, in display order.
    pub const ALL: [Self; 4] = [Self::Read, Self::Write, Self::Ai, Self::Mcp];

    /// Parse a scope name.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "read" => Some(Self::Read),
            "write" => Some(Self::Write),
            "ai" => Some(Self::Ai),
            "mcp" => Some(Self::Mcp),
            _ => None,
        }
    }

    /// Name used in storage and JSON.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
            Self::Ai => "ai",
            Self::Mcp => "mcp",
        }
    }
}

/// A token as listed in the client. The secret itself is never returned again.
#[derive(Debug, Serialize)]
pub struct TokenSummary {
    /// Token id.
    pub id: String,
    /// User-chosen name.
    pub name: String,
    /// Scopes as names.
    pub scopes: Vec<&'static str>,
    /// Unix milliseconds.
    pub created_at: i64,
    /// Last request that used the token.
    pub last_used_at: Option<i64>,
    /// When the token was revoked.
    pub revoked_at: Option<i64>,
}

/// A freshly created token: the only time the secret is available.
#[derive(Debug, Serialize)]
pub struct CreatedToken {
    /// Id and metadata.
    #[serde(flatten)]
    pub summary: TokenSummary,
    /// The secret to copy into the client.
    pub token: String,
}

/// Create a token. The secret is returned once and only its hash is stored.
pub fn create(conn: &Connection, name: &str, scopes: &[Scope], now: i64) -> Result<CreatedToken> {
    let name = name.trim();
    if name.is_empty() {
        return Err(AppError::bad_request(
            "invalid_name",
            "a token needs a name",
        ));
    }
    if scopes.is_empty() {
        return Err(AppError::bad_request(
            "invalid_scopes",
            "a token needs at least one scope",
        ));
    }
    let token = format!("{TOKEN_PREFIX}{}", secret::random_hex(32));
    let id = secret::random_hex(16);
    let names: Vec<&str> = Scope::ALL
        .into_iter()
        .filter(|scope| scopes.contains(scope))
        .map(Scope::as_str)
        .collect();
    conn.execute(
        "INSERT INTO api_tokens (id, name, token_hash, scopes, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![id, name, secret::hash(&token), names.join(","), now],
    )?;
    Ok(CreatedToken {
        summary: TokenSummary {
            id,
            name: name.to_owned(),
            scopes: names,
            created_at: now,
            last_used_at: None,
            revoked_at: None,
        },
        token,
    })
}

/// Resolve a bearer token to its id and scopes, refreshing `last_used_at`.
pub fn authenticate(
    conn: &Connection,
    raw: &str,
    now: i64,
) -> Result<Option<(String, Vec<Scope>)>> {
    let row: Option<(String, String, Option<i64>)> = conn
        .query_row(
            "SELECT id, scopes, last_used_at FROM api_tokens
             WHERE token_hash = ?1 AND revoked_at IS NULL",
            [secret::hash(raw)],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let Some((id, scopes, last_used_at)) = row else {
        return Ok(None);
    };
    if last_used_at.is_none_or(|seen| now - seen >= TOUCH_INTERVAL_MS) {
        conn.execute(
            "UPDATE api_tokens SET last_used_at = ?2 WHERE id = ?1",
            params![id, now],
        )?;
    }
    let scopes = scopes
        .split(',')
        .filter_map(Scope::parse)
        .collect::<Vec<_>>();
    Ok(Some((id, scopes)))
}

/// List every token, newest first, including revoked ones.
pub fn list(conn: &Connection) -> Result<Vec<TokenSummary>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, scopes, created_at, last_used_at, revoked_at
         FROM api_tokens ORDER BY created_at DESC",
    )?;
    let rows = stmt
        .query_map([], |row| {
            let scopes: String = row.get(2)?;
            Ok(TokenSummary {
                id: row.get(0)?,
                name: row.get(1)?,
                scopes: scopes
                    .split(',')
                    .filter_map(Scope::parse)
                    .map(Scope::as_str)
                    .collect(),
                created_at: row.get(3)?,
                last_used_at: row.get(4)?,
                revoked_at: row.get(5)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// Revoke a token by id. Revoking an already revoked token is a no-op.
pub fn revoke(conn: &Connection, id: &str, now: i64) -> Result<()> {
    conn.execute(
        "UPDATE api_tokens SET revoked_at = ?2 WHERE id = ?1 AND revoked_at IS NULL",
        params![id, now],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    fn db() -> Db {
        Db::open_in_memory().expect("database")
    }

    #[test]
    fn created_tokens_authenticate_with_their_scopes() {
        let db = db();
        let conn = db.conn().expect("connection");
        let created = create(&conn, "cli", &[Scope::Read, Scope::Ai], 1_000).expect("create");
        assert!(created.token.starts_with(TOKEN_PREFIX));
        let (id, scopes) = authenticate(&conn, &created.token, 2_000)
            .expect("auth")
            .expect("token");
        assert_eq!(id, created.summary.id);
        assert_eq!(scopes, vec![Scope::Read, Scope::Ai]);
    }

    #[test]
    fn revoked_tokens_stop_working() {
        let db = db();
        let conn = db.conn().expect("connection");
        let created = create(&conn, "cli", &[Scope::Read], 1_000).expect("create");
        revoke(&conn, &created.summary.id, 2_000).expect("revoke");
        assert_eq!(
            authenticate(&conn, &created.token, 3_000).expect("auth"),
            None
        );
    }

    #[test]
    fn listing_never_reveals_the_secret() {
        let db = db();
        let conn = db.conn().expect("connection");
        create(&conn, "cli", &[Scope::Read], 1_000).expect("create");
        let listed = list(&conn).expect("list");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].name, "cli");
    }

    #[test]
    fn rejects_blank_names_and_empty_scopes() {
        let db = db();
        let conn = db.conn().expect("connection");
        assert!(create(&conn, "  ", &[Scope::Read], 1_000).is_err());
        assert!(create(&conn, "cli", &[], 1_000).is_err());
    }
}
