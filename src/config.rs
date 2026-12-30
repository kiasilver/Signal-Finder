//! Persistent application configuration (stored in the user's profile, never in the repo).

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const CONFIG_FILE: &str = "config.json";
pub const DEFAULT_INTERVAL_MS: u64 = 500;
pub const MIN_INTERVAL_MS: u64 = 250;
pub const MAX_INTERVAL_MS: u64 = 5000;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModemConfig {
    #[serde(default = "default_host")]
    pub host: String,
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default = "default_username")]
    pub username: String,
    #[serde(default)]
    pub password: String,
}

fn default_host() -> String {
    "192.168.8.1".to_string()
}
fn default_port() -> u16 {
    80
}
fn default_username() -> String {
    "admin".to_string()
}
fn default_interval() -> u64 {
    DEFAULT_INTERVAL_MS
}

impl Default for ModemConfig {
    fn default() -> Self {
        Self {
            host: default_host(),
            port: default_port(),
            username: default_username(),
            password: String::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    pub modem: ModemConfig,
    #[serde(default = "default_interval")]
    pub poll_interval_ms: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            modem: ModemConfig::default(),
            poll_interval_ms: default_interval(),
        }
    }
}

impl Config {
    pub fn is_configured(&self) -> bool {
        !self.modem.host.trim().is_empty() && !self.modem.password.is_empty()
    }

    pub fn interval_ms(&self) -> u64 {
        self.poll_interval_ms.clamp(MIN_INTERVAL_MS, MAX_INTERVAL_MS)
    }

    pub fn modem_label(&self) -> String {
        if self.modem.port == 80 {
            self.modem.host.clone()
        } else {
            format!("{}:{}", self.modem.host, self.modem.port)
        }
    }
}

/// Chooses where config/places live. An explicit directory or
/// `SIGNAL_FINDER_CONFIG_DIR` overrides the per-user config directory
/// (useful for tests and portable installs).
pub fn resolve_data_dir(explicit: Option<PathBuf>) -> PathBuf {
    if let Some(dir) = explicit {
        return dir;
    }
    if let Ok(dir) = std::env::var("SIGNAL_FINDER_CONFIG_DIR") {
        let dir = dir.trim();
        if !dir.is_empty() {
            return PathBuf::from(dir);
        }
    }
    dirs::config_dir()
        .map(|d| d.join("SignalFinder"))
        .unwrap_or_else(|| PathBuf::from(".signal-finder"))
}

pub fn load_config(data_dir: &Path) -> Option<Config> {
    let path = data_dir.join(CONFIG_FILE);
    let raw = fs::read_to_string(&path).ok()?;
    match serde_json::from_str::<Config>(&raw) {
        Ok(mut cfg) => {
            cfg.poll_interval_ms = cfg.interval_ms();
            if cfg.modem.username.trim().is_empty() {
                cfg.modem.username = default_username();
            }
            if cfg.modem.port == 0 {
                cfg.modem.port = 80;
            }
            Some(cfg)
        }
        Err(e) => {
            eprintln!("[signal-finder] ignoring unreadable config at {}: {e}", path.display());
            None
        }
    }
}

/// Writes config atomically (temp file + rename) and restricts permissions on Unix.
pub fn save_config(data_dir: &Path, cfg: &Config) -> io::Result<()> {
    fs::create_dir_all(data_dir)?;
    let path = data_dir.join(CONFIG_FILE);
    let tmp = data_dir.join(format!("{CONFIG_FILE}.tmp{}", std::process::id()));
    let json = serde_json::to_vec_pretty(cfg).map_err(io::Error::other)?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)?;
        f.write_all(&json)?;
        f.sync_all()?;
    }
    #[cfg(not(unix))]
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(&json)?;
        f.sync_all()?;
    }
    match fs::rename(&tmp, &path) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// Normalises user input like `http://192.168.8.1/` into `(host, port)`.
pub fn normalize_host(input: &str) -> Result<(String, u16), String> {
    let mut t = input.trim();
    if let Some(rest) = t.strip_prefix("http://").or_else(|| t.strip_prefix("https://")) {
        t = rest;
    }
    let t = t.trim_end_matches('/');
    if t.is_empty() {
        return Err("Modem address is empty.".to_string());
    }
    if t.len() > 255 {
        return Err("Modem address is too long.".to_string());
    }
    if t.chars().any(|c| c.is_whitespace() || matches!(c, '/' | '\\' | '@' | '?' | '#')) {
        return Err("Enter only the modem IP/hostname, e.g. 192.168.8.1.".to_string());
    }
    let (host, port) = if let Some((h, p)) = t.rsplit_once(':') {
        if h.contains(':') {
            return Err("IPv6 addresses are not supported; use the modem's IPv4 address.".to_string());
        }
        let port: u16 = p
            .parse()
            .ok()
            .filter(|p| *p > 0)
            .ok_or_else(|| "Invalid port number.".to_string())?;
        (h, port)
    } else {
        (t, 80u16)
    };
    if host.is_empty()
        || !host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        || host.starts_with('.')
        || host.ends_with('.')
        || host.contains("..")
    {
        return Err("Invalid modem address. Example: 192.168.8.1".to_string());
    }
    if host.chars().all(|c| c.is_ascii_digit() || c == '.') && host.parse::<std::net::Ipv4Addr>().is_err() {
        return Err("Invalid IPv4 address.".to_string());
    }
    Ok((host.to_ascii_lowercase(), port))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_hosts() {
        assert_eq!(normalize_host("192.168.8.1").unwrap(), ("192.168.8.1".into(), 80));
        assert_eq!(normalize_host(" http://192.168.8.1/ ").unwrap(), ("192.168.8.1".into(), 80));
        assert_eq!(normalize_host("192.168.8.1:8080").unwrap(), ("192.168.8.1".into(), 8080));
        assert_eq!(normalize_host("My-Modem.local").unwrap(), ("my-modem.local".into(), 80));
        assert!(normalize_host("").is_err());
        assert!(normalize_host("http://192.168.8.1/api").is_err());
        assert!(normalize_host("192.168.8.999").is_err());
        assert!(normalize_host("host name").is_err());
        assert!(normalize_host("::1").is_err());
        assert!(normalize_host("192.168.8.1:0").is_err());
    }

    #[test]
    fn config_is_configured_only_with_password() {
        let mut c = Config::default();
        assert!(!c.is_configured());
        c.modem.password = "secret".into();
        assert!(c.is_configured());
        c.poll_interval_ms = 10;
        assert_eq!(c.interval_ms(), MIN_INTERVAL_MS);
    }

    #[test]
    fn round_trip_config_file() {
        let dir = std::env::temp_dir().join(format!("sf-cfg-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut cfg = Config::default();
        cfg.modem.host = "192.168.8.1".into();
        cfg.modem.password = "p@ss".into();
        cfg.poll_interval_ms = 750;
        save_config(&dir, &cfg).unwrap();
        let loaded = load_config(&dir).unwrap();
        assert_eq!(loaded, cfg);
        let _ = fs::remove_dir_all(&dir);
    }
}
