//! HTTP routes: JSON API under `/api`, the built frontend for everything else.

mod ai;
mod annotations;
mod books;
mod collections;
mod config_route;
mod health;
mod passages;
pub mod progress;
mod search;
mod settings;
mod stats;

use axum::Router;
use axum::extract::{Request, State};
use axum::http::{HeaderValue, Method, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::get;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;

use crate::auth;
use crate::error::AppError;
use crate::state::AppState;

/// Version of the JSON API this server speaks.
pub const API_VERSION: u32 = 1;
/// Oldest client version the server still accepts.
pub const MIN_CLIENT_VERSION: u32 = 1;
/// Request header that names the client's API version.
pub const API_HEADER: &str = "x-libris-api";

/// Cache policy for the built client.
///
/// Asset names carry a content hash, so they can be cached forever. Everything
/// else, `sw.js` and `index.html` in particular, must be revalidated: a browser
/// that keeps a stale service worker never notices a rebuilt client.
fn cache_control_for(path: &str) -> Option<&'static str> {
    if path.starts_with("/api/") {
        return None;
    }
    if path.starts_with("/assets/") {
        return Some("public, max-age=31536000, immutable");
    }
    Some("no-cache")
}

async fn static_cache_headers(request: Request, next: Next) -> Response {
    let path = request.uri().path().to_owned();
    let mut response = next.run(request).await;
    if let Some(value) = cache_control_for(&path) {
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, HeaderValue::from_static(value));
    }
    response
}

/// Lowercase a `Host` header value and drop its port, keeping IPv6 brackets.
fn host_without_port(value: &str) -> String {
    let trimmed = value.trim();
    if let Some(rest) = trimmed.strip_prefix('[')
        && let Some(end) = rest.find(']')
    {
        return format!("[{}]", &rest[..end]).to_ascii_lowercase();
    }
    trimmed
        .rsplit_once(':')
        .map_or(trimmed, |(host, _)| host)
        .to_ascii_lowercase()
}

fn is_loopback_host(host: &str) -> bool {
    matches!(host, "localhost" | "127.0.0.1" | "[::1]" | "::1")
}

/// Whether a request reaches one of the server's alternate names, such as the
/// Tailscale hostname, instead of the configured canonical origin.
fn is_foreign_host(host_header: &str, canonical_host: Option<&str>) -> bool {
    let Some(canonical_host) = canonical_host else {
        return false;
    };
    let request_host = host_without_port(host_header);
    !is_loopback_host(&request_host) && request_host != canonical_host
}

/// Whether the request is a browser navigating to a page.
///
/// Only navigations are redirected. Assets, the service worker and API calls
/// must stay on the hostname the page was opened on: in particular a service
/// worker script that is answered with a cross-origin redirect can never
/// update, which would leave an already-installed client stuck on its cached
/// shell instead of reaching the new client that performs the redirect.
fn is_page_navigation(request: &Request) -> bool {
    if !matches!(*request.method(), Method::GET | Method::HEAD) {
        return false;
    }
    if request.headers().contains_key("service-worker") {
        return false;
    }
    request
        .headers()
        .get(header::ACCEPT)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| {
            value
                .split(',')
                .any(|part| part.trim().starts_with("text/html"))
        })
}

/// Redirect page navigations on any alternate hostname to the canonical origin.
async fn canonical_redirect(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Response {
    if !is_page_navigation(&request) {
        return next.run(request).await;
    }
    let canonical = state.config.canonical_origin.as_deref();
    let canonical_host = state.config.canonical_host();
    let foreign = request
        .headers()
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|host| is_foreign_host(host, canonical_host.as_deref()));
    match canonical {
        Some(canonical) if foreign => {
            let path = request.uri().path_and_query().map_or("/", |pq| pq.as_str());
            Redirect::permanent(&format!("{canonical}{path}")).into_response()
        }
        _ => next.run(request).await,
    }
}

/// Reject a client that asks for an API version this server does not speak.
///
/// A missing header is a legacy client and is accepted; additions inside one
/// version are always backward compatible.
async fn api_version_guard(request: Request, next: Next) -> Response {
    if request.uri().path().starts_with("/api/")
        && let Some(raw) = request
            .headers()
            .get(API_HEADER)
            .and_then(|value| value.to_str().ok())
        && raw.trim().parse::<u32>() != Ok(API_VERSION)
    {
        return AppError::bad_request(
            "unsupported_api_version",
            format!("this server speaks API version {API_VERSION}"),
        )
        .into_response();
    }
    next.run(request).await
}

/// Build the application router.
pub fn router(state: AppState) -> Router {
    let index = state.config.web_dir.join("index.html");
    let static_files = ServeDir::new(&state.config.web_dir).fallback(ServeFile::new(&index));
    let redirect_state = state.clone();

    let protected = Router::new()
        .nest("/books", books::router())
        .nest("/collections", collections::router())
        .nest("/auth", auth::protected_router())
        .merge(ai::router())
        .merge(annotations::router())
        .merge(search::router())
        .merge(stats::router())
        .merge(settings::router())
        .route_layer(middleware::from_fn_with_state(
            redirect_state.clone(),
            auth::require,
        ));

    let api = Router::new()
        .route("/health", get(health::health))
        .route("/config", get(config_route::config))
        .nest("/auth", auth::public_router())
        .merge(protected);

    Router::new()
        .nest("/api", api)
        .fallback_service(static_files)
        .layer(TraceLayer::new_for_http())
        .layer(middleware::from_fn(static_cache_headers))
        .layer(middleware::from_fn_with_state(
            redirect_state.clone(),
            canonical_redirect,
        ))
        .layer(middleware::from_fn_with_state(
            redirect_state,
            auth::csrf_guard,
        ))
        .layer(middleware::from_fn(api_version_guard))
        .with_state(state)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn treats_the_canonical_host_and_loopback_as_local() {
        let canonical = Some("libris.example.com");
        assert!(!is_foreign_host("libris.example.com", canonical));
        assert!(!is_foreign_host("libris.example.com:443", canonical));
        assert!(!is_foreign_host("localhost:8080", canonical));
        assert!(!is_foreign_host("127.0.0.1:8080", canonical));
        assert!(!is_foreign_host("[::1]:8080", canonical));
    }

    #[test]
    fn detects_alternate_hostnames() {
        let canonical = Some("libris.example.com");
        assert!(is_foreign_host("reader.tailnet.ts.net:8443", canonical));
        assert!(is_foreign_host("10.0.0.5", canonical));
    }

    #[test]
    fn ignores_hosts_without_a_canonical_origin() {
        assert!(!is_foreign_host("anything.example", None));
    }

    fn navigation(accept: &str, extra: &[(&str, &str)]) -> Request {
        let mut builder = Request::builder()
            .method(Method::GET)
            .uri("/library")
            .header(header::ACCEPT, accept);
        for (name, value) in extra {
            builder = builder.header(*name, *value);
        }
        builder.body(axum::body::Body::empty()).expect("request")
    }

    #[test]
    fn redirects_only_browser_navigations() {
        assert!(is_page_navigation(&navigation(
            "text/html,application/xhtml+xml",
            &[]
        )));
        assert!(is_page_navigation(&navigation("text/html", &[])));
    }

    #[test]
    fn leaves_assets_and_service_workers_alone() {
        assert!(!is_page_navigation(&navigation("text/css,*/*;q=0.1", &[])));
        assert!(!is_page_navigation(&navigation(
            "*/*",
            &[("Service-Worker", "script")]
        )));
        assert!(!is_page_navigation(&navigation("*/*", &[])));
    }
}
