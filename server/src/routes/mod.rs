//! HTTP routes: JSON API under `/api`, the built frontend for everything else.

mod annotations;
mod books;
mod collections;
mod config_route;
mod health;
pub mod progress;
mod search;
mod settings;
mod stats;

use axum::Router;
use axum::extract::Request;
use axum::http::{HeaderValue, header};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::get;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;

use crate::state::AppState;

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

/// Build the application router.
pub fn router(state: AppState) -> Router {
    let index = state.config.web_dir.join("index.html");
    let static_files = ServeDir::new(&state.config.web_dir).fallback(ServeFile::new(&index));

    let api = Router::new()
        .route("/health", get(health::health))
        .route("/config", get(config_route::config))
        .nest("/books", books::router())
        .nest("/collections", collections::router())
        .merge(annotations::router())
        .merge(search::router())
        .merge(stats::router())
        .merge(settings::router());

    Router::new()
        .nest("/api", api)
        .fallback_service(static_files)
        .layer(TraceLayer::new_for_http())
        .layer(middleware::from_fn(static_cache_headers))
        .with_state(state)
}
