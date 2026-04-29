//! Marketplace adapter: remote plugin registry, sha256 verification, install.
//!
//! # Design for failure
//!
//! - HTTP requests use a 30-second timeout (hard-coded; configurable in future).
//! - sha256 is verified **before** any bytes are written to disk. If the digest
//!   mismatches, the target directory is left untouched.
//! - If extraction fails mid-stream, any partially written files inside
//!   `target_dir` are cleaned up via `fs::remove_dir_all` before returning
//!   the error.
//! - When `registry_url` is `None` (disabled by default), `list_remote()` and
//!   `install()` return `Ok(…)` with empty/no-op results rather than errors.

use std::io::Cursor;
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tracing::{debug, info, warn};

use crate::plugin_manager::PluginManifest;
use crate::{ExtensibilityError, Result};

// ─── HTTP timeout ─────────────────────────────────────────────────────────────

const HTTP_TIMEOUT: Duration = Duration::from_secs(30);

// ─── PluginEntry ─────────────────────────────────────────────────────────────

/// A single entry in the remote marketplace registry index.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginEntry {
    /// Unique plugin name (matches `plugin.toml` `name` field).
    pub name: String,
    /// SemVer version string.
    pub version: String,
    /// One-liner description.
    pub description: String,
    /// URL to the `.tar.gz` tarball.
    pub tarball_url: String,
    /// Expected lowercase hex sha256 digest of the tarball bytes.
    pub sha256: String,
}

// ─── MarketplaceError ────────────────────────────────────────────────────────

/// Marketplace-specific error variants — wraps into [`ExtensibilityError`] via
/// the `From` impl below.
#[derive(Debug, thiserror::Error)]
pub enum MarketplaceError {
    /// sha256 digest of downloaded content did not match the registry entry.
    #[error("sha256 mismatch: expected {expected}, got {actual}")]
    Sha256Mismatch {
        /// The hex digest declared in the registry.
        expected: String,
        /// The hex digest computed from the downloaded bytes.
        actual: String,
    },
    /// An HTTP fetch failed.
    #[error("HTTP fetch from '{url}' failed: {source}")]
    HttpFetch {
        /// The URL that was requested.
        url: String,
        /// The underlying reqwest error.
        #[source]
        source: reqwest::Error,
    },
    /// Tarball extraction failed.
    #[error("tarball extraction failed: {source}")]
    TarballExtract {
        /// The underlying I/O error.
        #[source]
        source: std::io::Error,
    },
    /// `plugin.toml` was missing or malformed inside the tarball.
    #[error("plugin manifest parse error at {path}: {reason}")]
    PluginManifestParse {
        /// Path of the plugin.toml inside the extracted directory.
        path: std::path::PathBuf,
        /// The underlying parse error message.
        reason: String,
    },
}

impl From<MarketplaceError> for ExtensibilityError {
    fn from(e: MarketplaceError) -> Self {
        // Re-use `SettingsParse` for manifest issues; add a catch-all via
        // `Io` for the others. A future refactor can add first-class variants.
        match e {
            MarketplaceError::Sha256Mismatch { expected, actual } => {
                ExtensibilityError::SettingsParse {
                    path: std::path::PathBuf::from("<sha256-check>"),
                    reason: format!("sha256 mismatch: expected {expected}, got {actual}"),
                }
            },
            MarketplaceError::HttpFetch { url, source } => ExtensibilityError::SettingsParse {
                path: std::path::PathBuf::from(url),
                reason: source.to_string(),
            },
            MarketplaceError::TarballExtract { source } => ExtensibilityError::Io {
                path: std::path::PathBuf::from("<tarball>"),
                source,
            },
            MarketplaceError::PluginManifestParse { path, reason } => {
                ExtensibilityError::SettingsParse { path, reason }
            },
        }
    }
}

// ─── MarketplaceAdapter ──────────────────────────────────────────────────────

/// Remote plugin registry adapter.
///
/// When `registry_url` is `None` (the default), the adapter is considered
/// disabled: [`list_remote`] returns `Ok([])` and [`install`] is a no-op.
///
/// # Example
///
/// ```no_run
/// use helios_extensibility::marketplace::MarketplaceAdapter;
///
/// // Disabled — safe default.
/// let adapter = MarketplaceAdapter::new(None);
/// assert!(!adapter.is_enabled());
///
/// // Enabled with a registry.
/// let adapter = MarketplaceAdapter::new(Some("https://plugins.helios.dev".to_string()));
/// let entries = adapter.list_remote().unwrap();
/// ```
#[derive(Debug)]
pub struct MarketplaceAdapter {
    registry_url: Option<String>,
}

impl MarketplaceAdapter {
    /// Create a new adapter.
    ///
    /// Pass `None` (or an empty string) to keep the marketplace disabled
    /// (the project default). Pass `Some(url)` to point at a registry.
    pub fn new(registry_url: Option<String>) -> Self {
        // Treat an empty string the same as None — disabled.
        let registry_url = registry_url.and_then(|u| if u.is_empty() { None } else { Some(u) });
        Self { registry_url }
    }

    /// Returns `true` when a registry URL is configured.
    pub fn is_enabled(&self) -> bool {
        self.registry_url.is_some()
    }

    /// Fetch the remote registry index.
    ///
    /// Returns `Ok([])` when the adapter is disabled (no registry URL).
    /// Otherwise performs `GET <registry_url>/index.json` with a 30-second
    /// timeout and deserialises the result as `Vec<PluginEntry>`.
    pub fn list_remote(&self) -> Result<Vec<PluginEntry>> {
        let url = match &self.registry_url {
            None => {
                debug!("marketplace disabled — returning empty plugin list");
                return Ok(Vec::new());
            },
            Some(u) => format!("{}/index.json", u.trim_end_matches('/')),
        };

        info!(%url, "fetching remote plugin registry");

        let client = reqwest::blocking::Client::builder()
            .timeout(HTTP_TIMEOUT)
            .build()
            .map_err(|source| MarketplaceError::HttpFetch {
                url: url.clone(),
                source,
            })?;

        let response = client
            .get(&url)
            .send()
            .map_err(|source| MarketplaceError::HttpFetch {
                url: url.clone(),
                source,
            })?;

        let entries: Vec<PluginEntry> =
            response
                .json()
                .map_err(|source| MarketplaceError::HttpFetch {
                    url: url.clone(),
                    source,
                })?;

        Ok(entries)
    }

    /// Download a plugin tarball, verify its sha256, and extract it to
    /// `target_dir`.
    ///
    /// On success returns the parsed [`PluginManifest`] from the extracted
    /// `plugin.toml`. If the adapter is disabled this is a no-op returning
    /// `Err` with a clear message.
    pub fn install(&self, entry: &PluginEntry, target_dir: &Path) -> Result<PluginManifest> {
        let url = match &self.registry_url {
            None => {
                return Err(ExtensibilityError::SettingsParse {
                    path: std::path::PathBuf::from("<marketplace>"),
                    reason: "marketplace registry is disabled — set registry_url to enable"
                        .to_string(),
                });
            },
            Some(_) => &entry.tarball_url,
        };

        info!(%url, name = %entry.name, "downloading plugin tarball");

        let client = reqwest::blocking::Client::builder()
            .timeout(HTTP_TIMEOUT)
            .build()
            .map_err(|source| MarketplaceError::HttpFetch {
                url: url.clone(),
                source,
            })?;

        let response = client
            .get(url)
            .send()
            .map_err(|source| MarketplaceError::HttpFetch {
                url: url.clone(),
                source,
            })?;

        let bytes = response
            .bytes()
            .map_err(|source| MarketplaceError::HttpFetch {
                url: url.clone(),
                source,
            })?;

        install_from_tarball(&bytes, &entry.sha256, target_dir)
    }
}

// ─── Pure helpers (testable offline) ─────────────────────────────────────────

/// Verify that `bytes` match `expected_sha256_hex`, extract the `.tar.gz`
/// archive into `target_dir`, and return the parsed `PluginManifest`.
///
/// This function is the pure/offline core of the install pipeline.
/// It is called by [`MarketplaceAdapter::install`] after the download, and
/// directly by tests (no network required).
///
/// # Failure semantics
///
/// 1. sha256 is verified **before** any I/O touches `target_dir`.
/// 2. If extraction fails mid-stream, `target_dir` is cleaned up via
///    `fs::remove_dir_all` to avoid leaving partial state.
/// 3. If `plugin.toml` is absent from the archive, `Err` is returned.
pub fn install_from_tarball(
    bytes: &[u8],
    expected_sha256_hex: &str,
    target_dir: &Path,
) -> Result<PluginManifest> {
    // ── Step 1: verify sha256 before any I/O ─────────────────────────────────
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let actual = format!("{:x}", hasher.finalize());

    if actual != expected_sha256_hex {
        return Err(MarketplaceError::Sha256Mismatch {
            expected: expected_sha256_hex.to_string(),
            actual,
        }
        .into());
    }

    debug!("sha256 verified — extracting tarball");

    // ── Step 2: extract .tar.gz into target_dir ───────────────────────────────
    std::fs::create_dir_all(target_dir).map_err(|source| ExtensibilityError::Io {
        path: target_dir.to_path_buf(),
        source,
    })?;

    let cursor = Cursor::new(bytes);
    let decoder = flate2::read::GzDecoder::new(cursor);
    let mut archive = tar::Archive::new(decoder);

    if let Err(source) = archive.unpack(target_dir) {
        // Rollback: remove partially extracted files.
        warn!(
            path = %target_dir.display(),
            error = %source,
            "tarball extraction failed — cleaning up partial output"
        );
        let _ = std::fs::remove_dir_all(target_dir);
        return Err(MarketplaceError::TarballExtract { source }.into());
    }

    // ── Step 3: parse plugin.toml from extracted directory ────────────────────
    let manifest_path = target_dir.join("plugin.toml");
    let raw = std::fs::read_to_string(&manifest_path).map_err(|source| ExtensibilityError::Io {
        path: manifest_path.clone(),
        source,
    })?;

    let manifest = toml::from_str::<PluginManifest>(&raw).map_err(|e| {
        MarketplaceError::PluginManifestParse {
            path: manifest_path.clone(),
            reason: e.to_string(),
        }
    })?;

    info!(name = %manifest.name, version = %manifest.version, "plugin installed successfully");
    Ok(manifest)
}

// ─── unit tests ──────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_adapter_disabled_by_default_is_not_enabled() {
        let adapter = MarketplaceAdapter::new(None);
        assert!(!adapter.is_enabled());
    }

    #[test]
    fn test_adapter_empty_string_treated_as_disabled() {
        let adapter = MarketplaceAdapter::new(Some(String::new()));
        assert!(!adapter.is_enabled());
    }

    #[test]
    fn test_adapter_with_url_is_enabled() {
        let adapter = MarketplaceAdapter::new(Some("https://plugins.helios.dev".to_string()));
        assert!(adapter.is_enabled());
    }

    #[test]
    fn test_verify_sha256_mismatch_returns_error() {
        let bytes = b"some content";
        let wrong = "0000000000000000000000000000000000000000000000000000000000000000";
        let target = tempfile::tempdir().unwrap();
        let result = install_from_tarball(bytes, wrong, target.path());
        assert!(result.is_err());
    }
}
