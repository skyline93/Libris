//! Authentication, CSRF and token scopes over the real router.

mod common;

use axum::body::{Body, to_bytes};
use axum::http::{Request, Response, StatusCode, header};
use libris_server::routes;
use libris_server::state::AppState;
use serde_json::{Value, json};
use tempfile::TempDir;
use tower::ServiceExt;

const SECRET: &str = "correct horse battery";

fn app(dir: &TempDir) -> (AppState, axum::Router) {
    let state = common::state(dir);
    state.auth.write_password(SECRET).expect("password");
    let router = routes::router(state.clone());
    (state, router)
}

async fn call(router: &axum::Router, request: Request<Body>) -> Response<Body> {
    router.clone().oneshot(request).await.expect("response")
}

fn request(method: &str, uri: &str) -> axum::http::request::Builder {
    Request::builder().method(method).uri(uri)
}

async fn body_json(response: Response<Body>) -> Value {
    let bytes = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body");
    serde_json::from_slice(&bytes).expect("json")
}

fn session_cookie(response: &Response<Body>) -> String {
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

async fn login(router: &axum::Router) -> String {
    let response = call(
        router,
        request("POST", "/api/auth/login")
            .header(header::CONTENT_TYPE, "application/json")
            .header("x-libris-request", "1")
            .body(Body::from(json!({ "password": SECRET }).to_string()))
            .expect("request"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    session_cookie(&response)
}

#[tokio::test]
async fn data_requires_a_session() {
    let dir = TempDir::new().expect("tempdir");
    let (_state, router) = app(&dir);

    let response = call(
        &router,
        request("GET", "/api/books")
            .body(Body::empty())
            .expect("req"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let body = body_json(response).await;
    assert_eq!(body["error"]["code"], "unauthenticated");
}

#[tokio::test]
async fn writes_need_the_csrf_header_and_a_trusted_origin() {
    let dir = TempDir::new().expect("tempdir");
    let (_state, router) = app(&dir);

    let login_body = json!({ "password": SECRET }).to_string();
    let without_header = call(
        &router,
        request("POST", "/api/auth/login")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(login_body.clone()))
            .expect("req"),
    )
    .await;
    assert_eq!(without_header.status(), StatusCode::FORBIDDEN);

    let foreign = call(
        &router,
        request("POST", "/api/auth/login")
            .header(header::CONTENT_TYPE, "application/json")
            .header("x-libris-request", "1")
            .header(header::ORIGIN, "https://evil.example")
            .body(Body::from(login_body))
            .expect("req"),
    )
    .await;
    assert_eq!(foreign.status(), StatusCode::FORBIDDEN);
    assert_eq!(body_json(foreign).await["error"]["code"], "origin_rejected");
}

#[tokio::test]
async fn a_wrong_password_is_rejected_and_rate_limited() {
    let dir = TempDir::new().expect("tempdir");
    let (_state, router) = app(&dir);

    for attempt in 0..12 {
        let response = call(
            &router,
            request("POST", "/api/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-libris-request", "1")
                .body(Body::from(
                    json!({ "password": "wrong secret" }).to_string(),
                ))
                .expect("req"),
        )
        .await;
        let expected = if attempt < 10 {
            StatusCode::UNAUTHORIZED
        } else {
            StatusCode::TOO_MANY_REQUESTS
        };
        assert_eq!(response.status(), expected, "attempt {attempt}");
    }
}

#[tokio::test]
async fn tokens_are_scoped_and_revocable() {
    let dir = TempDir::new().expect("tempdir");
    let (_state, router) = app(&dir);
    let cookie = login(&router).await;

    let created = call(
        &router,
        request("POST", "/api/auth/tokens")
            .header(header::CONTENT_TYPE, "application/json")
            .header("x-libris-request", "1")
            .header(header::COOKIE, &cookie)
            .body(Body::from(
                json!({ "name": "cli", "scopes": ["read"] }).to_string(),
            ))
            .expect("req"),
    )
    .await;
    assert_eq!(created.status(), StatusCode::OK);
    let created = body_json(created).await;
    let token = created["token"].as_str().expect("token").to_owned();
    let id = created["id"].as_str().expect("id").to_owned();

    let read = call(
        &router,
        request("GET", "/api/books")
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .body(Body::empty())
            .expect("req"),
    )
    .await;
    assert_eq!(read.status(), StatusCode::OK);

    let write = call(
        &router,
        request("POST", "/api/books?filename=x.epub")
            .header("x-libris-request", "1")
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .body(Body::empty())
            .expect("req"),
    )
    .await;
    assert_eq!(write.status(), StatusCode::FORBIDDEN);
    assert_eq!(
        body_json(write).await["error"]["code"],
        "insufficient_scope"
    );

    let revoked = call(
        &router,
        request("DELETE", &format!("/api/auth/tokens/{id}"))
            .header("x-libris-request", "1")
            .header(header::COOKIE, &cookie)
            .body(Body::empty())
            .expect("req"),
    )
    .await;
    assert_eq!(revoked.status(), StatusCode::NO_CONTENT);

    let after = call(
        &router,
        request("GET", "/api/books")
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .body(Body::empty())
            .expect("req"),
    )
    .await;
    assert_eq!(after.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn logout_and_password_change_end_sessions() {
    let dir = TempDir::new().expect("tempdir");
    let (_state, router) = app(&dir);
    let cookie = login(&router).await;

    let logout = call(
        &router,
        request("POST", "/api/auth/logout")
            .header("x-libris-request", "1")
            .header(header::COOKIE, &cookie)
            .body(Body::empty())
            .expect("req"),
    )
    .await;
    assert_eq!(logout.status(), StatusCode::OK);

    let stale = call(
        &router,
        request("GET", "/api/books")
            .header(header::COOKIE, &cookie)
            .body(Body::empty())
            .expect("req"),
    )
    .await;
    assert_eq!(stale.status(), StatusCode::UNAUTHORIZED);

    let cookie = login(&router).await;
    let changed = call(
        &router,
        request("PUT", "/api/auth/password")
            .header(header::CONTENT_TYPE, "application/json")
            .header("x-libris-request", "1")
            .header(header::COOKIE, &cookie)
            .body(Body::from(
                json!({ "current_password": SECRET, "new_password": "a new long secret" })
                    .to_string(),
            ))
            .expect("req"),
    )
    .await;
    assert_eq!(changed.status(), StatusCode::OK);

    let after = call(
        &router,
        request("GET", "/api/books")
            .header(header::COOKIE, &cookie)
            .body(Body::empty())
            .expect("req"),
    )
    .await;
    assert_eq!(after.status(), StatusCode::UNAUTHORIZED);

    let old = call(
        &router,
        request("POST", "/api/auth/login")
            .header(header::CONTENT_TYPE, "application/json")
            .header("x-libris-request", "1")
            .body(Body::from(json!({ "password": SECRET }).to_string()))
            .expect("req"),
    )
    .await;
    assert_eq!(old.status(), StatusCode::UNAUTHORIZED);
}
