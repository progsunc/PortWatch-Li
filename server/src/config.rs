//! Server configuration from environment variables.

use std::fmt;
use std::net::SocketAddr;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub bind: SocketAddr,
    pub database_url: String,
    pub watch_dir: Option<PathBuf>,
    pub poll_seconds: u64,
    pub max_upload_mb: u64,
    /// `None` means use the frontend assets embedded in the binary; `Some`
    /// (explicit `WEB_DIR`) serves the built frontend from disk instead.
    pub web_dir: Option<PathBuf>,
    pub backup_dir: PathBuf,
    pub allow_non_loopback: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError(pub String);

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ConfigError {}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_get(|key| std::env::var(key).ok())
    }

    pub fn from_get(get: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let bind_text = non_empty(get("BIND")).unwrap_or_else(|| "127.0.0.1:8080".to_string());
        let bind: SocketAddr = bind_text.parse().map_err(|error| {
            ConfigError(format!(
                "BIND '{bind_text}' is not a valid IP:port address: {error}"
            ))
        })?;
        let allow_non_loopback = get("ALLOW_NON_LOOPBACK").as_deref() == Some("1");
        if !bind.ip().is_loopback() && !allow_non_loopback {
            return Err(ConfigError(format!(
                "refusing to bind to non-loopback address {bind}; set ALLOW_NON_LOOPBACK=1 to allow it"
            )));
        }

        let database_url =
            non_empty(get("DATABASE_URL")).unwrap_or_else(|| "sqlite://portwatch.db".to_string());
        let watch_dir = non_empty(get("WATCH_DIR")).map(PathBuf::from);

        let poll_seconds = parse_positive_u64(
            "POLL_SECONDS",
            non_empty(get("POLL_SECONDS")).unwrap_or_else(|| "10".to_string()),
        )?;
        let max_upload_mb = parse_positive_u64(
            "MAX_UPLOAD_MB",
            non_empty(get("MAX_UPLOAD_MB")).unwrap_or_else(|| "256".to_string()),
        )?;
        let web_dir = non_empty(get("WEB_DIR")).map(PathBuf::from);
        let backup_dir =
            PathBuf::from(non_empty(get("BACKUP_DIR")).unwrap_or_else(|| "./backups".to_string()));

        Ok(Self {
            bind,
            database_url,
            watch_dir,
            poll_seconds,
            max_upload_mb,
            web_dir,
            backup_dir,
            allow_non_loopback,
        })
    }

    pub fn max_upload_bytes(&self) -> usize {
        usize::try_from(self.max_upload_mb.saturating_mul(1024 * 1024)).unwrap_or(usize::MAX)
    }
}

fn non_empty(value: Option<String>) -> Option<String> {
    value
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
}

fn parse_positive_u64(name: &str, value: String) -> Result<u64, ConfigError> {
    let parsed: u64 = value
        .parse()
        .map_err(|error| ConfigError(format!("{name} '{value}' is not a whole number: {error}")))?;
    if parsed == 0 {
        return Err(ConfigError(format!("{name} must be at least 1")));
    }
    Ok(parsed)
}
