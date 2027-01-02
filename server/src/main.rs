//! Libris server: a self-hosted ebook library and reading API.

use libris_server::config::Config;
use libris_server::error::Result;
use libris_server::routes;
use libris_server::state::AppState;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<()> {
    let args = std::env::args().collect::<Vec<_>>();
    match args.get(1).map(String::as_str) {
        Some("ask") => return libris_server::cli::ask(&args[2..]).await,
        Some("process") => return libris_server::cli::process(&args[2..]).await,
        Some("storymap") => return libris_server::cli::storymap(&args[2..]).await,
        _ => {}
    }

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
    tokio::spawn(libris_server::books::indexer::backfill(state.clone()));
    if !web_dir.is_dir() {
        tracing::warn!(path = %web_dir.display(), "frontend build not found; only /api routes are served");
    }
    tracing::info!(version = env!("CARGO_PKG_VERSION"), data_dir = %data_dir.display(), "starting libris");

    let listener = tokio::net::TcpListener::bind(bind).await?;
    tracing::info!(%bind, "listening");
    axum::serve(
        listener,
        routes::router(state).into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await?;

    Ok(())
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("shutting down");
}
