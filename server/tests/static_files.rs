//! Cache headers for the built web client.
//!
//! A browser that keeps a stale `sw.js` keeps serving the whole previous
//! client, so the server must let every static response be revalidated except
//! the content-hashed assets.

mod common;

use std::path::PathBuf;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use axum::response::Response;
use libris_server::config::Config;
use libris_server::routes;
use libris_server::state::AppState;
use tempfile::TempDir;
use tower::ServiceExt;

fn state(dir: &TempDir, web_dir: PathBuf) -> AppState {
    let config = Config {
        data_dir: dir.path().to_path_buf(),
        bind: "127.0.0.1:0".parse().expect("addr"),
        web_dir,
        max_upload_mb: 16,
        canonical_origin: None,
        features_ai: false,
        llm: None,
    };
    AppState::new(config).expect("state")
}

fn built_client(dir: &TempDir) -> PathBuf {
    let web = dir.path().join("web");
    std::fs::create_dir_all(web.join("assets")).expect("assets dir");
    std::fs::write(
        web.join("index.html"),
        "<!doctype html><title>Libris</title>",
    )
    .expect("index");
    std::fs::write(
        web.join("sw.js"),
        "self.addEventListener('fetch', () => {})",
    )
    .expect("sw");
    std::fs::write(web.join("assets/app-abc123.js"), "console.log(1)").expect("asset");
    web
}

async fn get(app: &axum::Router, uri: &str) -> Response {
    app.clone()
        .oneshot(
            Request::builder()
                .uri(uri)
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response")
}

#[tokio::test]
async fn service_worker_and_shell_are_always_revalidated() {
    let dir = TempDir::new().expect("tempdir");
    let app = routes::router(state(&dir, built_client(&dir)));

    for uri in ["/sw.js", "/index.html", "/books/1/read"] {
        let response = get(&app, uri).await;
        assert_eq!(response.status(), StatusCode::OK, "{uri}");
        assert_eq!(
            response.headers()[header::CACHE_CONTROL],
            "no-cache",
            "{uri}"
        );
    }
}

#[tokio::test]
async fn hashed_assets_are_cached_forever() {
    let dir = TempDir::new().expect("tempdir");
    let app = routes::router(state(&dir, built_client(&dir)));

    let response = get(&app, "/assets/app-abc123.js").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()[header::CACHE_CONTROL],
        "public, max-age=31536000, immutable"
    );
}

#[tokio::test]
async fn api_responses_keep_their_own_cache_semantics() {
    let dir = TempDir::new().expect("tempdir");
    let app = routes::router(state(&dir, built_client(&dir)));

    let response = get(&app, "/api/health").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(!response.headers().contains_key(header::CACHE_CONTROL));
}
