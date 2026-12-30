//! Server configuration, read once at startup from the environment.

use std::env;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;

use crate::error::{AppError, Result};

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

        Ok(Self {
            data_dir,
            bind,
            web_dir,
            max_upload_mb,
        })
    }
}

const DEFAULT_BIND: SocketAddr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 8080);
const DEFAULT_MAX_UPLOAD_MB: u64 = 256;

fn parse_bind(raw: &str) -> Result<SocketAddr> {
    raw.parse()
        .map_err(|_| AppError::Config(format!("LIBRIS_BIND is not a socket address: {raw}")))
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
}
