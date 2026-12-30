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
use axum::routing::get;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;

use crate::state::AppState;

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
        .with_state(state)
}
