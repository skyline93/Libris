//! Libris server: a self-hosted ebook library and reading API.

mod config;
mod db;
mod error;
mod routes;
mod state;

use tracing_subscriber::EnvFilter;

use crate::config::Config;
use crate::error::Result;
use crate::state::AppState;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let config = Config::from_env()?;
    let bind = config.bind;
    let data_dir = config.data_dir.clone();
    let web_dir = config.web_dir.clone();

    let state = AppState::new(config)?;
    if !web_dir.is_dir() {
        tracing::warn!(path = %web_dir.display(), "frontend build not found; only /api routes are served");
    }
    tracing::info!(version = env!("CARGO_PKG_VERSION"), data_dir = %data_dir.display(), "starting libris");

    let listener = tokio::net::TcpListener::bind(bind).await?;
    tracing::info!(%bind, "listening");
    axum::serve(listener, routes::router(state))
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    Ok(())
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("shutting down");
}
