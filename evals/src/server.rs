//! Starting a throwaway Libris server for an end-to-end run.

use std::path::PathBuf;
use std::process::Stdio;

use tokio::process::{Child, Command};

/// A running server and the temporary data directory behind it.
pub struct Managed {
    /// Base URL of the server.
    pub base: String,
    child: Child,
    _dir: tempfile::TempDir,
}

impl Drop for Managed {
    fn drop(&mut self) {
        let _ = self.child.start_kill();
    }
}

/// Locate the server binary: `LIBRIS_SERVER_BIN`, then the debug and release
/// builds next to the workspace target directory.
#[must_use]
pub fn find_binary() -> Option<PathBuf> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    [
        std::env::var_os("LIBRIS_SERVER_BIN").map(PathBuf::from),
        Some(root.join("target/debug/libris-server")),
        Some(root.join("target/release/libris-server")),
    ]
    .into_iter()
    .flatten()
    .find(|path| path.is_file())
}

/// A port nothing is listening on.
#[must_use]
pub fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .map_or(0, |address| address.port())
}

/// Start a server with the assistant enabled and pointed at an endpoint.
///
/// # Errors
///
/// Returns a message when the binary is missing, the server does not become
/// healthy, or it exits first.
pub async fn spawn(
    binary: &std::path::Path,
    llm_base: &str,
    secret: &str,
) -> Result<Managed, String> {
    let dir = tempfile::TempDir::new().map_err(|error| error.to_string())?;
    let port = free_port();
    let base = format!("http://127.0.0.1:{port}");
    let child = Command::new(binary)
        .env("LIBRIS_DATA_DIR", dir.path())
        .env("LIBRIS_BIND", format!("127.0.0.1:{port}"))
        .env("LIBRIS_WEB_DIR", dir.path().join("web"))
        .env("LIBRIS_PASSWORD", secret)
        .env("LIBRIS_FEATURES_AI", "1")
        .env("LIBRIS_LLM_BASE_URL", llm_base)
        .env("LIBRIS_LLM_MODEL", "cassette-chat")
        .env("LIBRIS_EMBED_MODEL", "cassette-embed")
        .env("RUST_LOG", "warn")
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .kill_on_drop(true)
        .spawn()
        .map_err(|error| format!("could not start {}: {error}", binary.display()))?;

    let managed = Managed {
        base,
        child,
        _dir: dir,
    };
    for _ in 0..100 {
        if managed.http_health().await {
            return Ok(managed);
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    Err("the server did not become healthy".to_owned())
}

impl Managed {
    async fn http_health(&self) -> bool {
        reqwest::get(format!("{}/api/health", self.base))
            .await
            .is_ok_and(|response| response.status().is_success())
    }
}
