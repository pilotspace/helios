//! Plugin manager: loads `plugin.toml` manifests from a plugins root directory.
//!
//! # Directory layout
//!
//! ```text
//! <plugins_root>/
//!   my-plugin/
//!     plugin.toml
//!     skills/
//!     commands/
//! ```
//!
//! Each subdirectory that contains a `plugin.toml` is treated as one plugin.
//! Plugins with `disabled = true` are excluded from [`PluginManager::load_all`].

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tracing::{debug, warn};

use crate::{ExtensibilityError, Result};

// ─── PluginManifest ──────────────────────────────────────────────────────────

/// The parsed contents of a `plugin.toml` file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    /// Plugin name (must be unique within a scope).
    pub name: String,
    /// SemVer version string.
    pub version: String,
    /// One-liner description shown in the UI.
    pub description: String,
    /// Relative paths to skill directories bundled in this plugin.
    #[serde(default)]
    pub skills: Vec<String>,
    /// Relative paths to command directories bundled in this plugin.
    #[serde(default)]
    pub commands: Vec<String>,
    /// Relative paths to agent directories bundled in this plugin.
    #[serde(default)]
    pub agents: Vec<String>,
    /// Relative paths to hook config files bundled in this plugin.
    #[serde(default)]
    pub hooks: Vec<String>,
    /// Relative paths to output-style directories bundled in this plugin.
    #[serde(default)]
    pub output_styles: Vec<String>,
    /// When `true` the plugin is excluded from loading.
    ///
    /// Users can set this in a per-plugin `plugin.toml` or a local overlay
    /// to suppress a plugin without removing it from disk.
    #[serde(default)]
    pub disabled: bool,
}

// ─── PluginManager ───────────────────────────────────────────────────────────

/// Scans a plugins root directory and loads every `plugin.toml` found exactly
/// one level below the root.
///
/// # Example
///
/// ```no_run
/// use helios_extensibility::plugin_manager::PluginManager;
///
/// let manager = PluginManager::new("~/.helios/plugins");
/// let active_plugins = manager.load_all().unwrap();
/// ```
#[derive(Debug)]
pub struct PluginManager {
    plugins_root: PathBuf,
}

impl PluginManager {
    /// Create a new `PluginManager` rooted at `plugins_root`.
    ///
    /// The directory does not need to exist at construction time; a missing
    /// root is treated as having zero plugins (returns an empty list).
    pub fn new(plugins_root: impl Into<PathBuf>) -> Self {
        Self {
            plugins_root: plugins_root.into(),
        }
    }

    /// Scan the plugins root for subdirectories that contain a `plugin.toml`
    /// and return a manifest for each enabled plugin.
    ///
    /// Plugins with `disabled = true` are silently excluded. Subdirectories
    /// without a `plugin.toml` are skipped with a debug log entry. Parse
    /// failures for individual manifests are logged as warnings and skipped
    /// rather than aborting the whole scan.
    ///
    /// Returns `Ok([])` when the plugins root does not exist.
    pub fn load_all(&self) -> Result<Vec<PluginManifest>> {
        if !self.plugins_root.exists() {
            debug!(
                root = %self.plugins_root.display(),
                "plugins root does not exist — returning empty list"
            );
            return Ok(Vec::new());
        }

        let entries =
            std::fs::read_dir(&self.plugins_root).map_err(|source| ExtensibilityError::Io {
                path: self.plugins_root.clone(),
                source,
            })?;

        let mut manifests = Vec::new();

        for entry in entries {
            let entry = entry.map_err(|source| ExtensibilityError::Io {
                path: self.plugins_root.clone(),
                source,
            })?;
            let subdir = entry.path();

            if !subdir.is_dir() {
                continue;
            }

            let toml_path = subdir.join("plugin.toml");
            if !toml_path.exists() {
                debug!(
                    path = %subdir.display(),
                    "skipping directory: no plugin.toml found"
                );
                continue;
            }

            match Self::load_manifest(&toml_path) {
                Ok(manifest) if manifest.disabled => {
                    debug!(name = %manifest.name, "plugin disabled — skipping");
                },
                Ok(manifest) => {
                    debug!(name = %manifest.name, version = %manifest.version, "loaded plugin");
                    manifests.push(manifest);
                },
                Err(e) => {
                    warn!(path = %toml_path.display(), error = %e, "failed to load plugin.toml — skipping");
                },
            }
        }

        Ok(manifests)
    }

    /// Returns `true` when the named plugin exists on disk with `disabled = true`.
    ///
    /// Returns `false` if the plugin does not exist or is not disabled.
    pub fn is_disabled(&self, name: &str) -> bool {
        let toml_path = self.plugins_root.join(name).join("plugin.toml");
        match Self::load_manifest(&toml_path) {
            Ok(manifest) => manifest.disabled,
            Err(_) => false,
        }
    }

    fn load_manifest(path: &Path) -> Result<PluginManifest> {
        let raw = std::fs::read_to_string(path).map_err(|source| ExtensibilityError::Io {
            path: path.to_path_buf(),
            source,
        })?;

        toml::from_str::<PluginManifest>(&raw).map_err(|e| ExtensibilityError::SettingsParse {
            path: path.to_path_buf(),
            reason: e.to_string(),
        })
    }
}

// ─── unit tests ──────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn write_plugin_toml(dir: &Path, content: &str) {
        std::fs::write(dir.join("plugin.toml"), content).unwrap();
    }

    #[test]
    fn test_load_all_missing_root_returns_empty() {
        let manager = PluginManager::new("/tmp/__nonexistent_helios_plugins_root__");
        let result = manager.load_all().unwrap();
        assert!(result.is_empty());
    }

    #[test]
    fn test_load_all_skips_dirs_without_plugin_toml() {
        let root = TempDir::new().unwrap();
        std::fs::create_dir(root.path().join("empty-dir")).unwrap();
        let manager = PluginManager::new(root.path());
        let result = manager.load_all().unwrap();
        assert!(result.is_empty());
    }

    #[test]
    fn test_is_disabled_returns_false_for_unknown_plugin() {
        let root = TempDir::new().unwrap();
        let manager = PluginManager::new(root.path());
        assert!(!manager.is_disabled("does-not-exist"));
    }

    #[test]
    fn test_load_manifest_parses_all_fields() {
        let root = TempDir::new().unwrap();
        let plugin_dir = root.path().join("full-plugin");
        std::fs::create_dir(&plugin_dir).unwrap();
        write_plugin_toml(
            &plugin_dir,
            r#"name = "full-plugin"
version = "2.3.4"
description = "Full featured plugin"
skills = ["skills/"]
commands = ["commands/"]
agents = ["agents/"]
hooks = ["hooks/hooks.json"]
output_styles = ["output-styles/"]
"#,
        );
        let manager = PluginManager::new(root.path());
        let plugins = manager.load_all().unwrap();
        assert_eq!(plugins.len(), 1);
        let p = &plugins[0];
        assert_eq!(p.version, "2.3.4");
        assert_eq!(p.skills, vec!["skills/"]);
        assert_eq!(p.hooks, vec!["hooks/hooks.json"]);
        assert!(!p.disabled);
    }
}
