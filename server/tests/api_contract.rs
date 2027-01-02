//! API version headers, change log coverage and file range support.

mod common;

use axum::body::{Body, to_bytes};
use axum::http::{Request, Response, StatusCode, header};
use common::{fixture_epub, state};
use libris_server::db::change_log;
use libris_server::routes;
use libris_server::state::AppState;
use serde_json::{Value, json};
use tempfile::TempDir;
use tower::ServiceExt;

const SECRET: &str = "correct horse battery";

fn app(state: &AppState) -> axum::Router {
    state.auth.write_password(SECRET).expect("password");
    routes::router(state.clone())
}

async fn call(router: &axum::Router, request: Request<Body>) -> Response<Body> {
    router.clone().oneshot(request).await.expect("response")
}

async fn login(router: &axum::Router) -> String {
    let response = call(
        router,
        Request::builder()
            .method("POST")
            .uri("/api/auth/login")
            .header(header::CONTENT_TYPE, "application/json")
            .header("x-libris-request", "1")
            .body(Body::from(json!({ "password": SECRET }).to_string()))
            .expect("request"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    response
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .find_map(|value| value.split(';').next())
        .filter(|cookie| cookie.starts_with("libris_session="))
        .expect("session cookie")
        .to_owned()
}

fn authed(builder: axum::http::request::Builder, cookie: &str) -> axum::http::request::Builder {
    builder
        .header(header::COOKIE, cookie)
        .header("x-libris-request", "1")
}

async fn json_body(response: Response<Body>) -> Value {
    let bytes = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body");
    serde_json::from_slice(&bytes).expect("json")
}

async fn import(router: &axum::Router, cookie: &str, name: &str) -> String {
    let response = call(
        router,
        authed(Request::builder(), cookie)
            .method("POST")
            .uri(format!("/api/books?filename={name}"))
            .header(header::CONTENT_TYPE, "application/epub+zip")
            .body(Body::from(fixture_epub()))
            .expect("request"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::CREATED);
    json_body(response).await["id"]
        .as_str()
        .expect("id")
        .to_owned()
}

fn entries(state: &AppState) -> Vec<change_log::Entry> {
    let conn = state.db.conn().expect("conn");
    change_log::since(&conn, 0, 100).expect("log")
}

#[tokio::test]
async fn config_reports_the_api_version() {
    let dir = TempDir::new().expect("tempdir");
    let state = state(&dir);
    let router = app(&state);

    let response = call(
        &router,
        Request::get("/api/config")
            .body(Body::empty())
            .expect("request"),
    )
    .await;
    // Request::new builds a GET with an empty body.
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["api_version"], json!(routes::API_VERSION));
    assert_eq!(
        body["min_client_version"],
        json!(routes::MIN_CLIENT_VERSION)
    );
}

#[tokio::test]
async fn rejects_a_future_api_version() {
    let dir = TempDir::new().expect("tempdir");
    let state = state(&dir);
    let router = app(&state);

    let response = call(
        &router,
        Request::get("/api/config")
            .header("x-libris-api", (routes::API_VERSION + 1).to_string())
            .body(Body::empty())
            .expect("request"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "unsupported_api_version"
    );

    let accepted = call(
        &router,
        Request::get("/api/config")
            .header("x-libris-api", routes::API_VERSION.to_string())
            .body(Body::empty())
            .expect("request"),
    )
    .await;
    assert_eq!(accepted.status(), StatusCode::OK);
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one request per write kind keeps the expected log readable
async fn every_user_write_appends_a_change() {
    let dir = TempDir::new().expect("tempdir");
    let state = state(&dir);
    let router = app(&state);
    let cookie = login(&router).await;
    let book = import(&router, &cookie, "one.epub").await;

    let patch = call(
        &router,
        authed(Request::builder(), &cookie)
            .method("PATCH")
            .uri(format!("/api/books/{book}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({ "title": "Renamed" }).to_string()))
            .expect("request"),
    )
    .await;
    assert_eq!(patch.status(), StatusCode::OK);

    let progress = call(
        &router,
        authed(Request::builder(), &cookie)
            .method("PUT")
            .uri(format!("/api/books/{book}/progress"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({ "cfi": "/6/4!/4", "fraction": 0.3, "updated_at": 0 }).to_string(),
            ))
            .expect("request"),
    )
    .await;
    assert_eq!(progress.status(), StatusCode::OK);
    let stamp = json_body(progress).await["updated_at"]
        .as_i64()
        .expect("stamp");

    let annotation = call(
        &router,
        authed(Request::builder(), &cookie)
            .method("PUT")
            .uri("/api/annotations/note-1")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({
                    "id": "note-1",
                    "book_id": book,
                    "kind": "highlight",
                    "cfi": "/6/4!/4",
                    "fraction": 0.2,
                    "text": "stormy",
                    "created_at": 0,
                    "updated_at": 1
                })
                .to_string(),
            ))
            .expect("request"),
    )
    .await;
    assert_eq!(annotation.status(), StatusCode::OK);

    let settings = call(
        &router,
        authed(Request::builder(), &cookie)
            .method("PUT")
            .uri("/api/settings")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({ "daily_goal_minutes": 45 }).to_string()))
            .expect("request"),
    )
    .await;
    assert_eq!(settings.status(), StatusCode::OK);

    let collection = call(
        &router,
        authed(Request::builder(), &cookie)
            .method("POST")
            .uri("/api/collections")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({ "name": "Shelf" }).to_string()))
            .expect("request"),
    )
    .await;
    assert_eq!(collection.status(), StatusCode::CREATED);
    let collection = json_body(collection).await;

    let added = call(
        &router,
        authed(Request::builder(), &cookie)
            .method("PUT")
            .uri(format!(
                "/api/collections/{}/books/{book}",
                collection["id"].as_str().expect("id")
            ))
            .body(Body::empty())
            .expect("request"),
    )
    .await;
    assert_eq!(added.status(), StatusCode::NO_CONTENT);

    let session = call(
        &router,
        authed(Request::builder(), &cookie)
            .method("POST")
            .uri("/api/reading-sessions")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({ "id": "s1", "book_id": book, "day": "2026-01-02", "seconds": 60 })
                    .to_string(),
            ))
            .expect("request"),
    )
    .await;
    assert_eq!(session.status(), StatusCode::NO_CONTENT);

    let entities: Vec<(String, String, String)> = entries(&state)
        .into_iter()
        .map(|entry| (entry.entity, entry.id, entry.op))
        .collect();
    assert!(entities.contains(&("book".into(), book.clone(), "create".into())));
    assert!(entities.contains(&("book".into(), book.clone(), "update".into())));
    assert!(entities.contains(&("progress".into(), book.clone(), "update".into())));
    assert!(entities.contains(&("annotation".into(), "note-1".into(), "update".into())));
    assert!(entities.contains(&("settings".into(), "1".into(), "update".into())));
    assert!(
        entities
            .iter()
            .any(|(entity, _, op)| entity == "collection" && op == "create")
    );
    assert!(
        entities
            .iter()
            .any(|(entity, _, op)| entity == "collection_item" && op == "create")
    );
    assert!(entities.contains(&("reading_session".into(), "s1".into(), "create".into())));

    // A stale write is not a change and must not be logged.
    let before = entries(&state).len();
    let stale_write = call(
        &router,
        authed(Request::builder(), &cookie)
            .method("PUT")
            .uri(format!("/api/books/{book}/progress"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({ "cfi": "/6/4!/4", "fraction": 0.1, "updated_at": stamp - 1 }).to_string(),
            ))
            .expect("request"),
    )
    .await;
    assert_eq!(stale_write.status(), StatusCode::CONFLICT);
    assert_eq!(entries(&state).len(), before);
}

#[tokio::test]
async fn the_epub_supports_etags_and_ranges() {
    let dir = TempDir::new().expect("tempdir");
    let state = state(&dir);
    let router = app(&state);
    let cookie = login(&router).await;
    let book = import(&router, &cookie, "one.epub").await;

    let full = call(
        &router,
        Request::get(format!("/api/books/{book}/file"))
            .header(header::COOKIE, &cookie)
            .body(Body::empty())
            .expect("request"),
    )
    .await;
    assert_eq!(full.status(), StatusCode::OK);
    let etag = full.headers()[header::ETAG].clone();
    assert_eq!(full.headers()[header::ACCEPT_RANGES], "bytes");
    let length = full
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<usize>().ok())
        .expect("length");
    assert_eq!(
        to_bytes(full.into_body(), usize::MAX)
            .await
            .expect("body")
            .len(),
        length
    );

    let not_modified = call(
        &router,
        Request::get(format!("/api/books/{book}/file"))
            .header(header::COOKIE, &cookie)
            .header(header::IF_NONE_MATCH, etag)
            .body(Body::empty())
            .expect("request"),
    )
    .await;
    assert_eq!(not_modified.status(), StatusCode::NOT_MODIFIED);

    let partial = call(
        &router,
        Request::get(format!("/api/books/{book}/file"))
            .header(header::COOKIE, &cookie)
            .header(header::RANGE, "bytes=0-9")
            .body(Body::empty())
            .expect("request"),
    )
    .await;
    assert_eq!(partial.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(
        partial.headers()[header::CONTENT_RANGE],
        format!("bytes 0-9/{length}")
    );
    assert_eq!(
        to_bytes(partial.into_body(), usize::MAX)
            .await
            .expect("body")
            .len(),
        10
    );

    let unsatisfiable = call(
        &router,
        Request::get(format!("/api/books/{book}/file"))
            .header(header::COOKIE, &cookie)
            .header(header::RANGE, format!("bytes={length}-"))
            .body(Body::empty())
            .expect("request"),
    )
    .await;
    assert_eq!(unsatisfiable.status(), StatusCode::RANGE_NOT_SATISFIABLE);
    assert_eq!(
        unsatisfiable.headers()[header::CONTENT_RANGE],
        format!("bytes */{length}")
    );
}
