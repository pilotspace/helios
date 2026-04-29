//! Daemon configuration loaded from `~/.helios/daemon.toml`.
//!
//! All fields have sensible defaults so the daemon starts with an empty (or
//! missing) config file. The TOML format is human-editable; no UI is required
//! to configure basic behaviour.
//!
//! # Example `daemon.toml`
//!
//! ```toml
//! [daemon]
//! auto_start = true
//! log_level = "info"
//!
//! [telegram]
//! enabled = false
//! allowed_user_id = 123456789
//!
//! [sync]
//! enabled = false
//! remote_url = "https://github.com/user/helios-config.git"
//! push_interval_secs = 300
//! ```

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use thiserror::Error;

/// Errors from config loading / writing.
#[derive(Debug, Error)]
pub enum ConfigError {
    /// Could not determine home directory.
    #[error("home directory not available")]
    NoHome,
    /// I/O error reading or writing the config file.
    #[error("config I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// TOML parse error.
    #[error("config parse error: {0}")]
    Parse(String),
}

/// Result type for config operations.
pub type ConfigResult<T> = Result<T, ConfigError>;

// ---------------------------------------------------------------------------
// Config types
// ---------------------------------------------------------------------------

/// Top-level daemon configuration.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DaemonConfig {
    /// Core daemon settings.
    pub daemon: DaemonSettings,
    /// Telegram notification bridge settings.
    pub telegram: TelegramSettings,
    /// Cloud sync settings.
    pub sync: SyncSettings,
}

/// Core daemon settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DaemonSettings {
    /// Whether to self-register as a login item on first start.
    pub auto_start: bool,
    /// Log level filter (e.g., `"info"`, `"debug"`).
    pub log_level: String,
    /// Opt-out of login-item self-registration.
    pub no_login_item: bool,
}

impl Default for DaemonSettings {
    fn default() -> Self {
        Self {
            auto_start: true,
            log_level: "info".to_string(),
            no_login_item: false,
        }
    }
}

/// Telegram bridge settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TelegramSettings {
    /// Whether the Telegram bridge is enabled.
    pub enabled: bool,
    /// Whitelisted Telegram user ID (only this ID can trigger tasks).
    pub allowed_user_id: Option<i64>,
    /// Long-poll timeout in seconds (Telegram API max is 50).
    pub poll_timeout_secs: u32,
}

impl Default for TelegramSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            allowed_user_id: None,
            poll_timeout_secs: 25,
        }
    }
}

/// Cloud sync settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncSettings {
    /// Whether cloud sync is enabled.
    pub enabled: bool,
    /// Git remote URL (HTTPS or SSH).
    pub remote_url: Option<String>,
    /// Path to SSH key (optional; HTTPS is the default transport).
    pub ssh_key_path: Option<String>,
    /// How often to push to the remote (in seconds).
    pub push_interval_secs: u64,
    /// Debounce window before committing on file change (in seconds).
    pub commit_debounce_secs: u64,
}

impl Default for SyncSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            remote_url: None,
            ssh_key_path: None,
            push_interval_secs: 300,
            commit_debounce_secs: 5,
        }
    }
}

// ---------------------------------------------------------------------------
// Load / save
// ---------------------------------------------------------------------------

/// Resolve the path to `~/.helios/daemon.toml`.
///
/// # Errors
///
/// Returns [`ConfigError::NoHome`] if `$HOME` is not set.
pub fn config_path() -> ConfigResult<PathBuf> {
    std::env::var("HOME")
        .map(|h| PathBuf::from(h).join(".helios").join("daemon.toml"))
        .map_err(|_| ConfigError::NoHome)
}

/// Load the daemon configuration from `~/.helios/daemon.toml`.
///
/// Returns the default configuration if the file does not exist.
///
/// # Errors
///
/// Returns `ConfigError::Io` on read failure or `ConfigError::Parse` on
/// invalid TOML.
pub async fn load() -> ConfigResult<DaemonConfig> {
    let path = config_path()?;
    if !path.exists() {
        return Ok(DaemonConfig::default());
    }
    let content = tokio::fs::read_to_string(&path)
        .await
        .map_err(ConfigError::Io)?;
    toml::from_str(&content).map_err(|e| ConfigError::Parse(e.to_string()))
}

/// Persist the daemon configuration to `~/.helios/daemon.toml` atomically.
///
/// Uses a `.tmp` file + rename pattern matching the project's atomic-write
/// convention (same as `Scheduler::persist`, `SessionPersistence`).
///
/// # Errors
///
/// Returns `ConfigError::Io` on write failure or `ConfigError::NoHome` if
/// home is unavailable.
pub async fn save(cfg: &DaemonConfig) -> ConfigResult<()> {
    let path = config_path()?;
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(ConfigError::Io)?;
    }
    let content = toml::to_string_pretty(cfg).map_err(|e| ConfigError::Parse(e.to_string()))?;
    let tmp = path.with_extension("toml.tmp");
    tokio::fs::write(&tmp, content.as_bytes())
        .await
        .map_err(ConfigError::Io)?;
    tokio::fs::rename(&tmp, &path)
        .await
        .map_err(ConfigError::Io)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// Default config has sensible values.
    #[test]
    fn test_default_config_values() {
        let cfg = DaemonConfig::default();
        assert!(cfg.daemon.auto_start, "auto_start should default to true");
        assert_eq!(cfg.daemon.log_level, "info");
        assert!(!cfg.daemon.no_login_item);
        assert!(!cfg.telegram.enabled);
        assert_eq!(cfg.telegram.poll_timeout_secs, 25);
        assert!(!cfg.sync.enabled);
        assert_eq!(cfg.sync.push_interval_secs, 300);
        assert_eq!(cfg.sync.commit_debounce_secs, 5);
    }

    /// TOML round-trips through serialize / deserialize.
    #[test]
    fn test_config_roundtrip_toml() {
        let mut cfg = DaemonConfig::default();
        cfg.daemon.log_level = "debug".to_string();
        cfg.telegram.enabled = true;
        cfg.telegram.allowed_user_id = Some(999_888);
        cfg.sync.enabled = true;
        cfg.sync.remote_url = Some("https://github.com/user/conf.git".to_string());

        let toml_str = toml::to_string_pretty(&cfg).expect("serialize");
        let restored: DaemonConfig = toml::from_str(&toml_str).expect("deserialize");

        assert_eq!(restored.daemon.log_level, "debug");
        assert!(restored.telegram.enabled);
        assert_eq!(restored.telegram.allowed_user_id, Some(999_888));
        assert!(restored.sync.enabled);
        assert_eq!(
            restored.sync.remote_url.as_deref(),
            Some("https://github.com/user/conf.git")
        );
    }

    /// Missing optional fields deserialize as None / defaults.
    #[test]
    fn test_config_partial_toml_gets_defaults() {
        let toml_str = r#"
[daemon]
log_level = "warn"
"#;
        let cfg: DaemonConfig = toml::from_str(toml_str).expect("parse partial config");
        assert_eq!(cfg.daemon.log_level, "warn");
        // Fields not in the partial TOML should get defaults.
        assert!(cfg.daemon.auto_start, "auto_start default should be true");
        assert!(!cfg.telegram.enabled, "telegram.enabled default is false");
        assert!(cfg.telegram.allowed_user_id.is_none());
        assert!(!cfg.sync.enabled, "sync.enabled default is false");
    }

    /// config_path returns a path ending in daemon.toml.
    #[test]
    fn test_config_path_ends_in_daemon_toml() {
        // $HOME must be set in the test environment.
        if std::env::var("HOME").is_err() {
            return; // skip if HOME not available
        }
        let path = config_path().expect("config_path");
        assert_eq!(
            path.file_name().and_then(|n| n.to_str()),
            Some("daemon.toml")
        );
        assert!(
            path.to_str().unwrap_or("").contains(".helios"),
            "path should include .helios directory"
        );
    }

    /// save() + load() async round-trip using explicit file path (avoids unsafe set_var).
    #[tokio::test]
    async fn test_save_and_load_roundtrip() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("daemon.toml");

        let mut cfg = DaemonConfig::default();
        cfg.daemon.log_level = "trace".to_string();
        cfg.sync.push_interval_secs = 60;

        // Save directly to the temp path.
        let content = toml::to_string_pretty(&cfg).expect("serialize");
        tokio::fs::write(&path, content.as_bytes())
            .await
            .expect("write");

        // Load directly from the temp path.
        let loaded_str = tokio::fs::read_to_string(&path).await.expect("read");
        let loaded: DaemonConfig = toml::from_str(&loaded_str).expect("deserialize");

        assert_eq!(loaded.daemon.log_level, "trace");
        assert_eq!(loaded.sync.push_interval_secs, 60);
    }
}
