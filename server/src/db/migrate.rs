//! Schema migrations, applied in id order and recorded per migration.
//!
//! Migration ids are stable strings, never renumbered. Branches that live for
//! a while can therefore add migrations without coordinating numbers:
//! `main` uses `m001`–`m099`, and the long-lived AI branch reserves
//! `m100`–`m199`. A migration is applied when its id is missing from
//! `schema_migrations`, so merging one branch into another runs exactly the
//! migrations the database has not seen, in id order.
//!
//! `PRAGMA user_version` still holds the number of applied migrations. It is a
//! compatibility mirror and a quick sanity check; the table is the source of
//! truth. Databases created before the registry only have `user_version`, so a
//! non-zero version on an empty `schema_migrations` table is read as "the first
//! N migrations of this registry were applied".

use std::collections::HashSet;

use rusqlite::{Connection, params};

use crate::error::{AppError, Result};

/// One schema migration.
#[derive(Clone)]
pub struct Migration {
    /// Stable id, `m` plus a three-digit number and a short name.
    pub id: &'static str,
    /// SQL applied in one transaction.
    pub sql: &'static str,
}

/// Number of migrations this server knows.
///
/// The registry is a small literal list, so the wrap cannot happen.
#[allow(clippy::cast_possible_wrap)]
pub const LATEST: i64 = MIGRATIONS.len() as i64;

const MIGRATIONS: &[Migration] = &[
    Migration {
        id: "m001_initial_schema",
        sql: m001_initial_schema(),
    },
    Migration {
        id: "m002_book_section_count",
        sql: m002_book_section_count(),
    },
    Migration {
        id: "m003_book_text",
        sql: m003_book_text(),
    },
    Migration {
        id: "m004_auth",
        sql: m004_auth(),
    },
    Migration {
        id: "m005_passages",
        sql: m005_passages(),
    },
    Migration {
        id: "m006_change_log",
        sql: m006_change_log(),
    },
    Migration {
        id: "m100_llm_ledger",
        sql: m100_llm_ledger(),
    },
    Migration {
        id: "m101_passage_embeddings",
        sql: m101_passage_embeddings(),
    },
    Migration {
        id: "m102_kb_versions",
        sql: m102_kb_versions(),
    },
    Migration {
        id: "m103_jobs",
        sql: m103_jobs(),
    },
    Migration {
        id: "m104_story_map",
        sql: m104_story_map(),
    },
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

/// Model usage ledger (AI migration range 100–199).
///
/// One row per completed call. Advisory shape: model, stage and token counts,
/// never prompt or answer text.
const fn m100_llm_ledger() -> &'static str {
    "CREATE TABLE llm_ledger (
       id            TEXT PRIMARY KEY,
       model         TEXT NOT NULL,
       stage         TEXT NOT NULL,
       input_tokens  INTEGER NOT NULL DEFAULT 0,
       output_tokens INTEGER NOT NULL DEFAULT 0,
       created_at    INTEGER NOT NULL
     );
     CREATE INDEX llm_ledger_created ON llm_ledger(created_at);"
}

/// Cached passage vectors (AI migration range 100–199).
///
/// One row per passage and embedding model. Changing the model adds rows under
/// the new name instead of mixing two vector spaces.
const fn m101_passage_embeddings() -> &'static str {
    "CREATE TABLE passage_embeddings (
       passage_id TEXT NOT NULL REFERENCES passages(id) ON DELETE CASCADE,
       model      TEXT NOT NULL,
       dim        INTEGER NOT NULL,
       vector     BLOB NOT NULL,
       created_at INTEGER NOT NULL,
       PRIMARY KEY (passage_id, model)
     );
     CREATE INDEX passage_embeddings_model ON passage_embeddings(model);"
}

/// Knowledge-base versions (AI migration range 100–199).
///
/// `books.kb_version` is the active pointer; a version is only pointed at
/// after its snapshot directory has been written and sealed.
const fn m102_kb_versions() -> &'static str {
    "ALTER TABLE books ADD COLUMN kb_version INTEGER NOT NULL DEFAULT 0;
     CREATE TABLE kb_versions (
       book_id    TEXT NOT NULL REFERENCES books(id) ON DELETE CASCADE,
       version    INTEGER NOT NULL,
       manifest   TEXT NOT NULL DEFAULT '{}',
       created_at INTEGER NOT NULL,
       state      TEXT NOT NULL,
       PRIMARY KEY (book_id, version)
     );"
}

/// Durable work records for knowledge-base builds (AI migration range 100–199).
///
/// A unit is `(book, kind, unit, kb_version)`; repeating a finished unit is a
/// no-op, so an interrupted build resumes instead of starting over.
const fn m103_jobs() -> &'static str {
    "CREATE TABLE jobs (
       id         TEXT PRIMARY KEY,
       book_id    TEXT NOT NULL REFERENCES books(id) ON DELETE CASCADE,
       kind       TEXT NOT NULL,
       unit       TEXT NOT NULL,
       state      TEXT NOT NULL,
       attempts   INTEGER NOT NULL DEFAULT 0,
       reason     TEXT,
       kb_version INTEGER NOT NULL,
       updated_at INTEGER NOT NULL,
       UNIQUE (book_id, kind, unit, kb_version)
     );
     CREATE INDEX jobs_state ON jobs(book_id, kb_version, state);"
}

/// Chapter maps and entity cards, keyed by knowledge-base version (AI range).
///
/// Derived text, rebuilt with the snapshot. Every bullet inside carries its
/// own passage id and quote, so a read can filter by the reader's position.
const fn m104_story_map() -> &'static str {
    "CREATE TABLE chapter_maps (
       book_id       TEXT NOT NULL REFERENCES books(id) ON DELETE CASCADE,
       kb_version    INTEGER NOT NULL,
       section_index INTEGER NOT NULL,
       map           TEXT NOT NULL,
       model         TEXT NOT NULL,
       prompt_hash   TEXT NOT NULL,
       created_at    INTEGER NOT NULL,
       PRIMARY KEY (book_id, kb_version, section_index)
     );
     CREATE TABLE entity_cards (
       book_id     TEXT NOT NULL REFERENCES books(id) ON DELETE CASCADE,
       kb_version  INTEGER NOT NULL,
       entity_id   TEXT NOT NULL,
       card        TEXT NOT NULL,
       model       TEXT NOT NULL,
       prompt_hash TEXT NOT NULL,
       created_at  INTEGER NOT NULL,
       PRIMARY KEY (book_id, kb_version, entity_id)
     );"
}

/// Append-only record of user-visible writes.
///
/// Every library write adds a row in the same transaction. There is no sync
/// endpoint yet; the table exists so a future client can catch up without a
/// second write path appearing in the repositories.
const fn m006_change_log() -> &'static str {
    "CREATE TABLE change_log (
       seq        INTEGER PRIMARY KEY AUTOINCREMENT,
       entity     TEXT NOT NULL,
       id         TEXT NOT NULL,
       op         TEXT NOT NULL,
       updated_at INTEGER NOT NULL
     );
     CREATE INDEX change_log_entity ON change_log(entity, id);"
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
/// Returns an error when the registry is malformed, the database records a
/// migration this server does not know (it was opened by a newer build), or a
/// migration fails.
pub fn run(conn: &mut Connection) -> Result<()> {
    run_migrations(conn, MIGRATIONS)
}

fn run_migrations(conn: &mut Connection, migrations: &[Migration]) -> Result<()> {
    validate(migrations)?;
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
           id         TEXT PRIMARY KEY,
           applied_at INTEGER NOT NULL
         );",
    )?;

    let mut applied: HashSet<String> = {
        let mut stmt = conn.prepare("SELECT id FROM schema_migrations")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        rows.collect::<rusqlite::Result<HashSet<_>>>()?
    };

    let legacy: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if applied.is_empty() && legacy > 0 {
        bootstrap_legacy(conn, migrations, legacy, &mut applied)?;
    }

    let known: HashSet<&str> = migrations.iter().map(|migration| migration.id).collect();
    if let Some(unknown) = applied.iter().find(|id| !known.contains(id.as_str())) {
        return Err(AppError::Config(format!(
            "database schema has migration {unknown}, which this server does not know; \
             a newer server has opened it"
        )));
    }

    for migration in migrations {
        if applied.contains(migration.id) {
            continue;
        }
        let tx = conn.transaction()?;
        tx.execute_batch(migration.sql)?;
        tx.execute(
            "INSERT INTO schema_migrations (id, applied_at) VALUES (?1, ?2)",
            params![migration.id, crate::state::now_ms()],
        )?;
        tx.commit()?;
        tracing::info!(migration = migration.id, "applied migration");
    }

    let count: i64 = conn.query_row("SELECT COUNT(*) FROM schema_migrations", [], |row| {
        row.get(0)
    })?;
    conn.pragma_update(None, "user_version", count)?;
    Ok(())
}

/// Record the first `legacy` migrations as applied.
///
/// A database created before the registry only has `PRAGMA user_version`. It
/// must never be handed to a registry whose prefix differs, so the caller
/// keeps the registry append-only.
fn bootstrap_legacy(
    conn: &mut Connection,
    migrations: &[Migration],
    legacy: i64,
    applied: &mut HashSet<String>,
) -> Result<()> {
    let count = usize::try_from(legacy)
        .map_err(|_| AppError::Config(format!("unexpected schema version {legacy}")))?;
    if count > migrations.len() {
        return Err(AppError::Config(format!(
            "database schema version {legacy} is newer than this server ({})",
            migrations.len()
        )));
    }
    let tx = conn.transaction()?;
    for migration in migrations.iter().take(count) {
        tx.execute(
            "INSERT OR IGNORE INTO schema_migrations (id, applied_at) VALUES (?1, ?2)",
            params![migration.id, crate::state::now_ms()],
        )?;
        applied.insert(migration.id.to_owned());
    }
    tx.commit()?;
    Ok(())
}

/// The registry must be sorted by id and free of duplicates, because the
/// order decides which migration runs first.
fn validate(migrations: &[Migration]) -> Result<()> {
    for pair in migrations.windows(2) {
        let [left, right] = pair else {
            continue;
        };
        if left.id >= right.id {
            return Err(AppError::Config(format!(
                "migrations must be sorted by id: {} came before {}",
                left.id, right.id
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn migration(id: &'static str, sql: &'static str) -> Migration {
        Migration { id, sql }
    }

    fn registry_ids() -> Vec<String> {
        MIGRATIONS
            .iter()
            .map(|migration| migration.id.to_owned())
            .collect()
    }

    fn applied(conn: &Connection) -> Vec<String> {
        let mut stmt = conn
            .prepare("SELECT id FROM schema_migrations ORDER BY id")
            .expect("prepare");
        stmt.query_map([], |row| row.get(0))
            .expect("query")
            .collect::<rusqlite::Result<Vec<_>>>()
            .expect("rows")
    }

    #[test]
    fn running_twice_is_a_no_op() {
        let mut conn = Connection::open_in_memory().expect("open");
        run(&mut conn).expect("first run");
        run(&mut conn).expect("second run");
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .expect("version");
        assert_eq!(version, LATEST);
        assert_eq!(applied(&conn), registry_ids());
    }

    #[test]
    fn refuses_a_newer_schema() {
        let mut conn = Connection::open_in_memory().expect("open");
        conn.pragma_update(None, "user_version", LATEST + 1)
            .expect("set version");
        assert!(run(&mut conn).is_err());
    }

    #[test]
    fn upgrades_a_database_from_before_the_registry() {
        let mut conn = Connection::open_in_memory().expect("open");
        conn.execute_batch(m001_initial_schema())
            .expect("initial schema");
        conn.execute_batch(m002_book_section_count())
            .expect("section count");
        conn.pragma_update(None, "user_version", 2)
            .expect("set version");
        run(&mut conn).expect("run");
        assert_eq!(applied(&conn), registry_ids());
    }

    #[test]
    fn two_branches_can_each_add_a_migration() {
        let base = [
            migration("m001_a", "CREATE TABLE a (id INTEGER);"),
            migration("m002_b", "CREATE TABLE b (id INTEGER);"),
        ];
        let main_only = migration("m004_main", "CREATE TABLE main_only (id INTEGER);");
        let ai_only = migration("m100_ai", "CREATE TABLE ai_only (id INTEGER);");

        // After merging, the registry knows both migrations.
        let merged = [
            base[0].clone(),
            base[1].clone(),
            main_only.clone(),
            ai_only.clone(),
        ];

        // A database created on main only needs the branch migration.
        let mut main_db = Connection::open_in_memory().expect("open");
        run_migrations(&mut main_db, &base).expect("base");
        run_migrations(&mut main_db, &[base[0].clone(), base[1].clone(), main_only]).expect("main");
        run_migrations(&mut main_db, &merged).expect("merge");
        assert_eq!(
            applied(&main_db),
            vec!["m001_a", "m002_b", "m004_main", "m100_ai"]
        );

        // A database created on the branch needs the main migration too.
        let mut branch_db = Connection::open_in_memory().expect("open");
        run_migrations(&mut branch_db, &base).expect("base");
        run_migrations(&mut branch_db, &[base[0].clone(), base[1].clone(), ai_only])
            .expect("branch");
        run_migrations(&mut branch_db, &merged).expect("merge");
        assert_eq!(applied(&branch_db), applied(&main_db));
    }

    #[test]
    fn refuses_a_database_with_an_unknown_migration() {
        let mut conn = Connection::open_in_memory().expect("open");
        let branch = [
            migration("m001_a", "CREATE TABLE a (id INTEGER);"),
            migration("m100_ai", "CREATE TABLE ai_only (id INTEGER);"),
        ];
        run_migrations(&mut conn, &branch).expect("branch");
        let main = [migration("m001_a", "CREATE TABLE a (id INTEGER);")];
        assert!(run_migrations(&mut conn, &main).is_err());
    }

    #[test]
    fn rejects_unsorted_or_duplicate_ids() {
        let unsorted = [
            migration("m002_b", "CREATE TABLE b (id INTEGER);"),
            migration("m001_a", "CREATE TABLE a (id INTEGER);"),
        ];
        assert!(validate(&unsorted).is_err());
        let duplicate = [
            migration("m001_a", "CREATE TABLE a (id INTEGER);"),
            migration("m001_a", "CREATE TABLE a (id INTEGER);"),
        ];
        assert!(validate(&duplicate).is_err());
    }

    #[test]
    fn real_registry_is_sorted_and_unique() {
        validate(MIGRATIONS).expect("valid registry");
    }
}
