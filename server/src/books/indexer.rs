//! Building a book's text indexes: the legacy section index and passages.

use rusqlite::{Connection, params};

use crate::books::epub_text::{self, SectionText};
use crate::books::{book_path, passages};
use crate::error::Result;
use crate::search;
use crate::state::AppState;

/// Index a book's sections and record the passage text version.
///
/// `book_text` is still written so books can fall back to it while passages
/// are being rebuilt. The caller owns the transaction.
pub fn index_book(conn: &Connection, book_id: &str, sections: &[SectionText]) -> Result<()> {
    search::index_book(conn, book_id, sections)?;
    let mut drafts = Vec::new();
    for section in sections {
        drafts.extend(passages::split(
            section.index,
            &section.href,
            &section.title,
            &section.text,
        ));
    }
    passages::replace(conn, book_id, &drafts)?;
    conn.execute(
        "UPDATE books SET text_version = ?2 WHERE id = ?1",
        params![book_id, passages::TEXT_VERSION],
    )?;
    Ok(())
}

/// Live books whose indexes are missing or built by an older text version.
pub fn books_needing_rebuild(conn: &Connection) -> Result<Vec<(String, String)>> {
    let mut stmt = conn.prepare(
        "SELECT id, file_hash FROM books
         WHERE deleted_at IS NULL
           AND (indexed_at IS NULL OR text_version != ?1)
         ORDER BY added_at",
    )?;
    let rows = stmt.query_map([passages::TEXT_VERSION], |row| {
        Ok((row.get(0)?, row.get(1)?))
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// Rebuild every outdated book, one at a time.
///
/// Runs at startup in the background. Each book is committed in a single
/// transaction, so the previous index stays readable until the new one is
/// complete; a failure, including a panic while splitting one book's text,
/// leaves that book on its old version, is logged and does not stop the rest.
pub async fn backfill(state: AppState) {
    let books = match state
        .db
        .conn()
        .and_then(|conn| books_needing_rebuild(&conn))
    {
        Ok(books) => books,
        Err(error) => {
            tracing::warn!(%error, "could not look for books to index");
            return;
        }
    };
    if books.is_empty() {
        return;
    }
    tracing::info!(count = books.len(), "indexing books");

    for (id, file_hash) in books {
        let path = book_path(&state.config.data_dir, &file_hash);
        let sections = tokio::task::spawn_blocking(move || epub_text::sections(&path)).await;
        let sections = match sections {
            Ok(Ok(sections)) => sections,
            Ok(Err(error)) => {
                tracing::warn!(book_id = %id, %error, "could not extract text");
                continue;
            }
            Err(error) => {
                tracing::warn!(book_id = %id, %error, "indexing task failed");
                continue;
            }
        };

        // Indexing a book is blocking work and must not run on a runtime
        // worker; a panic in it must not end the backfill either.
        let section_count = sections.len();
        let indexed = tokio::task::spawn_blocking({
            let state = state.clone();
            let id = id.clone();
            move || {
                state.db.conn().and_then(|conn| {
                    let tx = conn.unchecked_transaction()?;
                    index_book(&tx, &id, &sections)?;
                    crate::books::repo::mark_indexed(&tx, &id)?;
                    tx.commit()?;
                    Ok(())
                })
            }
        })
        .await;
        match indexed {
            Ok(Ok(())) => tracing::info!(
                book_id = %id,
                sections = section_count,
                "indexed book"
            ),
            Ok(Err(error)) => tracing::warn!(book_id = %id, %error, "could not index book"),
            Err(error) => tracing::warn!(book_id = %id, %error, "indexing task failed"),
        }
    }
}
