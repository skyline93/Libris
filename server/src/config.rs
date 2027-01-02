//! Server configuration, read once at startup from the environment.

use std::env;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;

use axum::http::Uri;

use crate::error::{AppError, Result};
use crate::llm::LlmConfig;

/// Runtime configuration.
#[derive(Debug, Clone)]
pub struct Config {
    /// Directory holding the database, books and covers.
    pub data_dir: PathBuf,
    /// Address the HTTP server listens on.
    pub bind: SocketAddr,
    /// Directory with the built frontend assets.
    pub web_dir: PathBuf,
    /// Largest accepted upload, in mebibytes.
    pub max_upload_mb: u64,
    /// Origin the browser should use, when every other host must redirect to it.
    pub canonical_origin: Option<String>,
    /// Whether AI endpoints are exposed. Off unless configured on purpose.
    pub features_ai: bool,
    /// Inference endpoint, when the user configured one.
    pub llm: Option<LlmConfig>,
}

impl Config {
    /// Read the configuration from the environment.
    ///
    /// # Errors
    ///
    /// Returns an error when `LIBRIS_BIND` or `LIBRIS_MAX_UPLOAD_MB` is invalid.
    pub fn from_env() -> Result<Self> {
        let data_dir =
            env::var_os("LIBRIS_DATA_DIR").map_or_else(|| PathBuf::from("./data"), PathBuf::from);
        let bind = env::var("LIBRIS_BIND").map_or(Ok(DEFAULT_BIND), |raw| parse_bind(&raw))?;
        let web_dir = env::var_os("LIBRIS_WEB_DIR")
            .map_or_else(|| PathBuf::from("./web/dist"), PathBuf::from);
        let max_upload_mb = match env::var("LIBRIS_MAX_UPLOAD_MB") {
            Ok(raw) => raw.parse().map_err(|_| {
                AppError::Config(format!("LIBRIS_MAX_UPLOAD_MB is not a number: {raw}"))
            })?,
            Err(_) => DEFAULT_MAX_UPLOAD_MB,
        };
        let canonical_origin = match env::var("LIBRIS_CANONICAL_ORIGIN") {
            Ok(raw) if !raw.trim().is_empty() => Some(parse_canonical_origin(&raw)?),
            _ => None,
        };
        let features_ai = env_flag("LIBRIS_FEATURES_AI");
        let llm = LlmConfig::from_env()?;

        Ok(Self {
            data_dir,
            bind,
            web_dir,
            max_upload_mb,
            canonical_origin,
            features_ai,
            llm,
        })
    }

    /// Host of the canonical origin, without a port.
    #[must_use]
    pub fn canonical_host(&self) -> Option<String> {
        self.canonical_origin.as_deref().and_then(host_of_origin)
    }
}

const DEFAULT_BIND: SocketAddr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 8080);
const DEFAULT_MAX_UPLOAD_MB: u64 = 256;

fn parse_bind(raw: &str) -> Result<SocketAddr> {
    raw.parse()
        .map_err(|_| AppError::Config(format!("LIBRIS_BIND is not a socket address: {raw}")))
}

/// Validate an origin such as `https://libris.example.com` and drop the trailing
/// slash. The browser needs a bare origin so it can be compared to
/// `location.origin` and concatenated with a path.
fn parse_canonical_origin(raw: &str) -> Result<String> {
    let origin = raw.trim().trim_end_matches('/');
    let uri: Uri = origin
        .parse()
        .map_err(|_| AppError::Config(format!("LIBRIS_CANONICAL_ORIGIN is not a URL: {raw}")))?;
    let scheme_is_http = matches!(uri.scheme_str(), Some("http" | "https"));
    if !scheme_is_http || uri.authority().is_none() || uri.query().is_some() {
        return Err(AppError::Config(format!(
            "LIBRIS_CANONICAL_ORIGIN must be an http(s) origin without a path: {raw}"
        )));
    }
    let path = uri.path();
    if !matches!(path, "" | "/") {
        return Err(AppError::Config(format!(
            "LIBRIS_CANONICAL_ORIGIN must not contain a path: {raw}"
        )));
    }
    Ok(origin.to_string())
}

fn env_flag(name: &str) -> bool {
    env::var(name).is_ok_and(|raw| {
        matches!(
            raw.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        )
    })
}

fn host_of_origin(origin: &str) -> Option<String> {
    let uri: Uri = origin.parse().ok()?;
    Some(uri.authority()?.host().to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_socket_address() {
        let addr = parse_bind("127.0.0.1:9000").expect("valid address");
        assert_eq!(addr.port(), 9000);
    }

    #[test]
    fn rejects_a_port_only_value() {
        assert!(parse_bind("9000").is_err());
    }

    #[test]
    fn keeps_a_bare_canonical_origin() {
        assert_eq!(
            parse_canonical_origin("https://libris.example.com/").expect("valid origin"),
            "https://libris.example.com"
        );
        assert_eq!(
            parse_canonical_origin("http://127.0.0.1:8080").expect("valid origin"),
            "http://127.0.0.1:8080"
        );
    }

    #[test]
    fn rejects_a_canonical_origin_with_a_path_or_query() {
        assert!(parse_canonical_origin("https://libris.example.com/app").is_err());
        assert!(parse_canonical_origin("https://libris.example.com?x=1").is_err());
        assert!(parse_canonical_origin("libris.example.com").is_err());
        assert!(parse_canonical_origin("").is_err());
    }
}
