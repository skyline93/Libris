//! CSRF protection for state-changing API calls.
//!
//! The session lives in a cookie, so a page on another origin could make the
//! browser send it. Two checks stop that: a custom header a cross-origin form
//! cannot set, and an `Origin` header that must name this server.

use axum::extract::{Request, State};
use axum::http::{Method, Uri, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::error::AppError;
use crate::state::AppState;

/// Header the web client sends on every write.
pub const REQUEST_HEADER: &str = "x-libris-request";

/// Reject writes that do not carry the CSRF header and a trusted origin.
pub async fn guard(State(state): State<AppState>, request: Request, next: Next) -> Response {
    if is_safe(request.method()) || !request.uri().path().starts_with("/api/") {
        return next.run(request).await;
    }

    let sent_header = request
        .headers()
        .get(REQUEST_HEADER)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.trim() == "1");
    if !sent_header {
        return AppError::forbidden("csrf_header_missing", "missing X-Libris-Request header")
            .into_response();
    }

    if let Some(origin) = request
        .headers()
        .get(header::ORIGIN)
        .and_then(|value| value.to_str().ok())
    {
        let host = request
            .headers()
            .get(header::HOST)
            .and_then(|value| value.to_str().ok());
        if !origin_allowed(origin, host, state.config.canonical_origin.as_deref()) {
            return AppError::forbidden("origin_rejected", "the request origin is not this server")
                .into_response();
        }
    }

    next.run(request).await
}

fn is_safe(method: &Method) -> bool {
    matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS)
}

/// Accept an origin that names the canonical origin or the host of the request.
fn origin_allowed(origin: &str, host: Option<&str>, canonical: Option<&str>) -> bool {
    let origin = origin.trim();
    if let Some(canonical) = canonical
        && origin.eq_ignore_ascii_case(canonical)
    {
        return true;
    }
    let Some(host) = host else {
        return false;
    };
    let Ok(uri) = origin.parse::<Uri>() else {
        return false;
    };
    if !matches!(uri.scheme_str(), Some("http" | "https")) {
        return false;
    }
    uri.authority()
        .is_some_and(|authority| authority.as_str().eq_ignore_ascii_case(host.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_the_request_host_and_the_canonical_origin() {
        assert!(origin_allowed(
            "https://libris.example.com",
            Some("libris.example.com"),
            None
        ));
        assert!(origin_allowed(
            "http://127.0.0.1:8080",
            Some("127.0.0.1:8080"),
            Some("https://libris.example.com")
        ));
        assert!(origin_allowed(
            "https://libris.example.com",
            Some("libris.example.com:443"),
            Some("https://libris.example.com")
        ));
    }

    #[test]
    fn rejects_other_origins_and_garbage() {
        assert!(!origin_allowed(
            "https://evil.example",
            Some("libris.example.com"),
            Some("https://libris.example.com")
        ));
        assert!(!origin_allowed("null", Some("libris.example.com"), None));
        assert!(!origin_allowed(
            "file:///tmp/x",
            Some("libris.example.com"),
            None
        ));
        assert!(!origin_allowed("https://libris.example.com", None, None));
    }
}
