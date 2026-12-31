//! Reading sessions, statistics and user settings.

mod common;

use common::state;
use libris_server::books::repo;
use libris_server::error::AppError;
use libris_server::reading::{self, NewSession};
use libris_server::settings::{self, Update};
use libris_server::state::AppState;
use tempfile::TempDir;

fn add_book(state: &AppState) -> String {
    let conn = state.db.conn().expect("conn");
    let authors = vec!["Ada Lovelace".to_owned()];
    repo::insert(
        &conn,
        &repo::NewBook {
            file_hash: &uuid::Uuid::now_v7().to_string(),
            file_size: 1,
            title: "Test Book",
            authors: &authors,
            language: None,
            publisher: None,
            description: None,
            published_at: None,
            toc: &[],
            cover_ext: None,
            section_count: 1,
        },
    )
    .expect("insert")
    .id
}

fn session(id: &str, book_id: &str, day: &str, seconds: i64) -> NewSession {
    NewSession {
        id: id.to_owned(),
        book_id: book_id.to_owned(),
        day: day.to_owned(),
        seconds,
    }
}

#[test]
fn records_sessions_once_and_totals_days() {
    let dir = TempDir::new().expect("tempdir");
    let app = state(&dir);
    let book = add_book(&app);
    let conn = app.db.conn().expect("conn");

    reading::record(&conn, &session("s1", &book, "2026-12-29", 600)).expect("record");
    // A replayed session keeps the first value.
    reading::record(&conn, &session("s1", &book, "2026-12-29", 999)).expect("replay");
    reading::record(&conn, &session("s2", &book, "2026-12-30", 300)).expect("record");

    let stats = reading::stats(&conn, Some("2026-12-29"), Some("2026-12-30")).expect("stats");
    assert_eq!(stats.total_seconds, 900);
    assert_eq!(stats.days.len(), 2);
    assert_eq!(stats.days[0].day, "2026-12-29");
    assert_eq!(stats.days[0].seconds, 600);

    let one_day = reading::stats(&conn, Some("2026-12-30"), Some("2026-12-30")).expect("stats");
    assert_eq!(one_day.total_seconds, 300);

    let error = reading::stats(&conn, Some("2026-12-31"), Some("2026-12-30")).expect_err("range");
    assert!(matches!(error, AppError::Request { status, .. } if status == 400));

    let error = reading::record(&conn, &session("s3", &book, "30-12-2026", 60)).expect_err("day");
    assert!(matches!(error, AppError::Request { status, .. } if status == 400));

    let error = reading::record(&conn, &session("s4", "missing", "2026-12-30", 60))
        .expect_err("unknown book");
    assert!(matches!(error, AppError::Request { status, .. } if status == 404));
}

#[test]
fn settings_start_with_a_default_goal_and_are_replaced() {
    let dir = TempDir::new().expect("tempdir");
    let app = state(&dir);
    let conn = app.db.conn().expect("conn");

    let defaults = settings::get(&conn).expect("get");
    assert_eq!(defaults.settings.daily_goal_minutes, 30);
    assert_eq!(defaults.updated_at, 0);

    let saved = match settings::save(
        &conn,
        &Update {
            daily_goal_minutes: 45,
            reader: None,
            updated_at: None,
        },
    )
    .expect("save")
    {
        settings::Outcome::Saved(saved) => saved,
        settings::Outcome::Stale(_) => panic!("a fresh write must be saved"),
    };
    assert_eq!(saved.settings.daily_goal_minutes, 45);
    let stored = settings::get(&conn).expect("get");
    assert_eq!(stored.settings.daily_goal_minutes, 45);
    assert!(stored.updated_at > 0);

    let error = settings::save(
        &conn,
        &Update {
            daily_goal_minutes: 0,
            reader: None,
            updated_at: None,
        },
    )
    .expect_err("invalid goal");
    assert!(matches!(error, AppError::Request { status, .. } if status == 400));
}

#[test]
fn settings_keep_the_newest_write() {
    let dir = TempDir::new().expect("tempdir");
    let app = state(&dir);
    let conn = app.db.conn().expect("conn");
    let base = libris_server::state::now_ms();

    settings::save(
        &conn,
        &Update {
            daily_goal_minutes: 30,
            reader: None,
            updated_at: Some(1_000),
        },
    )
    .expect("skewed");
    let stored = settings::get(&conn).expect("get");
    assert_eq!(stored.settings.daily_goal_minutes, 30);
    assert!(stored.updated_at > 1_000_000);

    let newer = settings::save(
        &conn,
        &Update {
            daily_goal_minutes: 45,
            reader: Some(serde_json::json!({ "fontSize": 20 })),
            updated_at: Some(base + 2_000),
        },
    )
    .expect("newer");
    assert!(matches!(newer, settings::Outcome::Saved(_)));

    let older = settings::save(
        &conn,
        &Update {
            daily_goal_minutes: 60,
            reader: None,
            updated_at: Some(base + 1_000),
        },
    )
    .expect("older");
    match older {
        settings::Outcome::Stale(current) => {
            assert_eq!(current.settings.daily_goal_minutes, 45);
            assert_eq!(
                current.settings.reader,
                Some(serde_json::json!({ "fontSize": 20 }))
            );
        }
        settings::Outcome::Saved(_) => panic!("an older write must not replace newer settings"),
    }
}
