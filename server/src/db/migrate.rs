//! Schema migrations, applied in order and tracked with `PRAGMA user_version`.

use rusqlite::Connection;

use crate::error::Result;

/// Schema version the server expects after migration.
///
/// The migration count is a small literal list, so the wrap cannot happen.
#[allow(clippy::cast_possible_wrap)]
pub const LATEST: i64 = MIGRATIONS.len() as i64;

const MIGRATIONS: &[&str] = &[
    m001_initial_schema(),
    m002_book_section_count(),
    m003_book_text(),
    m004_auth(),
    m005_passages(),
];

/// Single-user authentication: the password hash, browser sessions and
/// bearer tokens for MCP/CLI clients.
///
/// Only hashes are stored. A session id and a token are random secrets that
/// are handed to the client once; the row keeps `sha256(secret)`, so a copy of
/// the database does not grant access.
const fn m004_auth() -> &'static str {
    "CREATE TABLE auth (
       id         INTEGER PRIMARY KEY CHECK (id = 1),
       pass_hash  TEXT NOT NULL,
       created_at INTEGER NOT NULL,
       updated_at INTEGER NOT NULL
     );
     CREATE TABLE sessions (
       id           TEXT PRIMARY KEY,
       token_hash   TEXT NOT NULL UNIQUE,
       created_at   INTEGER NOT NULL,
       last_seen_at INTEGER NOT NULL,
       expires_at   INTEGER NOT NULL,
       user_agent   TEXT,
       revoked_at   INTEGER
     );
     CREATE TABLE api_tokens (
       id           TEXT PRIMARY KEY,
       name         TEXT NOT NULL,
       token_hash   TEXT NOT NULL UNIQUE,
       scopes       TEXT NOT NULL,
       created_at   INTEGER NOT NULL,
       last_used_at INTEGER,
       revoked_at   INTEGER
     );"
}

/// Paragraph-level passages and their full-text index.
///
/// `text_version` records which extraction/splitting version produced a book's
/// passages; startup rebuilds books below the current version. `book_text`
/// stays for one release so a rebuild can fall back to it.
const fn m005_passages() -> &'static str {
    "ALTER TABLE books ADD COLUMN text_version INTEGER NOT NULL DEFAULT 0;
     CREATE TABLE passages (
       id            TEXT PRIMARY KEY,
       book_id       TEXT NOT NULL REFERENCES books(id) ON DELETE CASCADE,
       section_index INTEGER NOT NULL,
       section_href  TEXT NOT NULL,
       section_title TEXT NOT NULL DEFAULT '',
       seq           INTEGER NOT NULL,
       char_start    INTEGER NOT NULL,
       char_end      INTEGER NOT NULL,
       text          TEXT NOT NULL
     );
     CREATE INDEX passages_book ON passages(book_id, section_index, seq);
     CREATE VIRTUAL TABLE passage_fts USING fts5(
       tokens,
       passage_id UNINDEXED,
       book_id UNINDEXED,
       section_index UNINDEXED,
       tokenize = 'unicode61 remove_diacritics 2'
     );"
}

const fn m002_book_section_count() -> &'static str {
    "ALTER TABLE books ADD COLUMN section_count INTEGER NOT NULL DEFAULT 0;"
}

/// Full-text index of chapter text.
///
/// `tokens` holds space-separated jieba tokens, which is what `unicode61`
/// indexes. The raw text is kept only to build result snippets. `indexed_at`
/// records whether a book has been indexed, so books imported before this
/// migration can be indexed once in the background.
const fn m003_book_text() -> &'static str {
    "ALTER TABLE books ADD COLUMN indexed_at INTEGER;
     CREATE VIRTUAL TABLE book_text USING fts5(
       book_id UNINDEXED,
       section_index UNINDEXED,
       section_href UNINDEXED,
       section_title UNINDEXED,
       title,
       tokens,
       raw_text UNINDEXED,
       tokenize = 'unicode61 remove_diacritics 2'
     );"
}

const fn m001_initial_schema() -> &'static str {
    "CREATE TABLE books (
       id               TEXT PRIMARY KEY,
       file_hash        TEXT NOT NULL UNIQUE,
       file_size        INTEGER NOT NULL,
       format           TEXT NOT NULL DEFAULT 'epub',
       title            TEXT NOT NULL,
       sort_title       TEXT NOT NULL,
       authors          TEXT NOT NULL DEFAULT '[]',
       language         TEXT,
       publisher        TEXT,
       published_at     TEXT,
       isbn             TEXT,
       description      TEXT,
       toc              TEXT,
       cover_ext        TEXT,
       status           TEXT NOT NULL DEFAULT 'none',
       reader_overrides TEXT,
       added_at         INTEGER NOT NULL,
       finished_at      INTEGER,
       updated_at       INTEGER NOT NULL,
       deleted_at       INTEGER
     );
     CREATE INDEX books_status ON books(status);
     CREATE INDEX books_sort_title ON books(sort_title);

     CREATE TABLE annotations (
       id            TEXT PRIMARY KEY,
       book_id       TEXT NOT NULL REFERENCES books(id) ON DELETE CASCADE,
       kind          TEXT NOT NULL,
       color         TEXT,
       cfi           TEXT NOT NULL,
       section_href  TEXT,
       fraction      REAL NOT NULL DEFAULT 0,
       text          TEXT NOT NULL DEFAULT '',
       prefix        TEXT,
       suffix        TEXT,
       note          TEXT,
       created_at    INTEGER NOT NULL,
       updated_at    INTEGER NOT NULL,
       deleted_at    INTEGER
     );
     CREATE INDEX annotations_book ON annotations(book_id, created_at);
     CREATE INDEX annotations_updated ON annotations(updated_at);

     CREATE TABLE progress (
       book_id        TEXT PRIMARY KEY REFERENCES books(id) ON DELETE CASCADE,
       cfi            TEXT NOT NULL,
       section_href   TEXT,
       fraction       REAL NOT NULL,
       time_spent_sec INTEGER NOT NULL DEFAULT 0,
       last_opened_at INTEGER NOT NULL,
       updated_at     INTEGER NOT NULL
     );
     CREATE INDEX progress_last_opened ON progress(last_opened_at);

     CREATE TABLE collections (
       id         TEXT PRIMARY KEY,
       name       TEXT NOT NULL,
       sort_order INTEGER NOT NULL DEFAULT 0,
       created_at INTEGER NOT NULL,
       updated_at INTEGER NOT NULL,
       deleted_at INTEGER
     );
     CREATE TABLE collection_items (
       collection_id TEXT NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
       book_id       TEXT NOT NULL REFERENCES books(id) ON DELETE CASCADE,
       position      INTEGER NOT NULL DEFAULT 0,
       PRIMARY KEY (collection_id, book_id)
     ) WITHOUT ROWID;
     CREATE INDEX collection_items_book ON collection_items(book_id);

     CREATE TABLE reading_sessions (
       id      TEXT PRIMARY KEY,
       book_id TEXT NOT NULL,
       day     TEXT NOT NULL,
       seconds INTEGER NOT NULL
     );
     CREATE INDEX reading_sessions_day ON reading_sessions(day);

     CREATE TABLE settings (
       id         INTEGER PRIMARY KEY CHECK (id = 1),
       value      TEXT NOT NULL,
       updated_at INTEGER NOT NULL
     );"
}

/// Apply every migration the database has not seen yet.
///
/// # Errors
///
/// Returns an error when the current version is unknown or a migration fails.
pub fn run(conn: &mut Connection) -> Result<()> {
    let current: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if current > LATEST {
        return Err(crate::error::AppError::Config(format!(
            "database schema version {current} is newer than this server ({LATEST})"
        )));
    }

    for (index, sql) in MIGRATIONS
        .iter()
        .enumerate()
        .skip(usize::try_from(current).unwrap_or(0))
    {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        let version = i64::try_from(index + 1).unwrap_or(LATEST);
        tx.pragma_update(None, "user_version", version)?;
        tx.commit()?;
        tracing::info!(version, "applied migration");
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn running_twice_is_a_no_op() {
        let mut conn = Connection::open_in_memory().expect("open");
        run(&mut conn).expect("first run");
        run(&mut conn).expect("second run");
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .expect("version");
        assert_eq!(version, LATEST);
    }

    #[test]
    fn refuses_a_newer_schema() {
        let mut conn = Connection::open_in_memory().expect("open");
        conn.pragma_update(None, "user_version", LATEST + 1)
            .expect("set version");
        assert!(run(&mut conn).is_err());
    }
}
