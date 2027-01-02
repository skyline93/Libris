//! The model-call ledger.
//!
//! One row per completed call: model, pipeline stage and token counts. It holds
//! no prompt or answer text, so it stays small and leak-free.

use super::Usage;
use crate::error::Result;
use crate::state::now_ms;
use rusqlite::{Connection, params};

/// Record one completed call.
pub fn record(conn: &Connection, model: &str, stage: &str, usage: &Usage) -> Result<()> {
    conn.execute(
        "INSERT INTO llm_ledger (id, model, stage, input_tokens, output_tokens, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            uuid::Uuid::now_v7().to_string(),
            model,
            stage,
            i64::try_from(usage.input_tokens).unwrap_or(i64::MAX),
            i64::try_from(usage.output_tokens).unwrap_or(i64::MAX),
            now_ms()
        ],
    )?;
    Ok(())
}

/// Total input and output tokens recorded since a timestamp.
#[allow(dead_code)] // the budget view and the eval harness read it next
pub fn totals_since(conn: &Connection, since: i64) -> Result<(i64, i64)> {
    Ok(conn.query_row(
        "SELECT COALESCE(SUM(input_tokens), 0), COALESCE(SUM(output_tokens), 0)
         FROM llm_ledger WHERE created_at >= ?1",
        [since],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    #[test]
    fn records_and_totals() {
        let db = Db::open_in_memory().expect("database");
        let conn = db.conn().expect("connection");
        record(
            &conn,
            "qwen",
            "synthesize",
            &Usage {
                input_tokens: 10,
                output_tokens: 4,
            },
        )
        .expect("record");
        record(&conn, "bge-m3", "embed", &Usage::default()).expect("record");
        assert_eq!(totals_since(&conn, 0).expect("totals"), (10, 4));
    }
}
