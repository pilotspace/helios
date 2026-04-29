//! TDD suite — 7 RED tests for `plugin_manager` and `marketplace` modules.
//!
//! All tests are written BEFORE implementation per the project's red/green
//! TDD discipline. They assert the public API contract; implementation must
//! make them green without changing the test bodies.

use std::fs;

use helios_extensibility::{
    marketplace::MarketplaceAdapter,
    plugin_manager::PluginManager,
};
use tempfile::TempDir;

// ─── helpers ─────────────────────────────────────────────────────────────────

fn write(dir: &TempDir, name: &str, content: &str) {
    let path = dir.path().join(name);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(&path, content).unwrap();
}

fn minimal_plugin_toml(name: &str) -> String {
    format!(
        r#"name = "{name}"
version = "1.0.0"
description = "Test plugin"
"#
    )
}

// ─── 1. test_plugin_manager_loads_plugin_toml ────────────────────────────────

/// `PluginManager::load_all()` must discover every `plugin.toml` one level
/// below the plugins root and return a `PluginManifest` per plugin.
#[test]
fn test_plugin_manager_loads_plugin_toml() {
    let root = TempDir::new().unwrap();
    let plugin_dir = root.path().join("my-plugin");
    fs::create_dir_all(&plugin_dir).unwrap();
    fs::write(
        plugin_dir.join("plugin.toml"),
        minimal_plugin_toml("my-plugin"),
    )
    .unwrap();

    let manager = PluginManager::new(root.path());
    let plugins = manager.load_all().unwrap();

    assert_eq!(plugins.len(), 1, "expected one plugin");
    assert_eq!(plugins[0].name, "my-plugin");
    assert_eq!(plugins[0].version, "1.0.0");
    assert_eq!(plugins[0].description, "Test plugin");
}

// ─── 2. test_plugin_manager_registers_bundled_skills_paths ───────────────────

/// A `plugin.toml` that declares `skills = ["skills/"]` must surface that
/// path in the resulting `PluginManifest.skills` field.
#[test]
fn test_plugin_manager_registers_bundled_skills_paths() {
    let root = TempDir::new().unwrap();
    let plugin_dir = root.path().join("bundled-plugin");
    fs::create_dir_all(&plugin_dir).unwrap();
    write(
        &TempDir::new().unwrap(), // ignored — we write manually
        "ignored",
        "",
    );
    fs::write(
        plugin_dir.join("plugin.toml"),
        r#"name = "bundled-plugin"
version = "0.1.0"
description = "Bundled plugin"
skills = ["skills/"]
commands = ["commands/"]
agents = ["agents/"]
"#,
    )
    .unwrap();

    let manager = PluginManager::new(root.path());
    let plugins = manager.load_all().unwrap();

    assert_eq!(plugins.len(), 1);
    let p = &plugins[0];
    assert!(
        p.skills.iter().any(|s| s == "skills/"),
        "expected skills path 'skills/'"
    );
    assert!(
        p.commands.iter().any(|c| c == "commands/"),
        "expected commands path 'commands/'"
    );
    assert!(
        p.agents.iter().any(|a| a == "agents/"),
        "expected agents path 'agents/'"
    );
}

// ─── 3. test_plugin_manager_disable_switch ───────────────────────────────────

/// Plugins with `disabled = true` in their `plugin.toml` must be excluded
/// from the `load_all()` result. `is_disabled()` must also return `true`.
#[test]
fn test_plugin_manager_disable_switch() {
    let root = TempDir::new().unwrap();

    // Active plugin
    let active_dir = root.path().join("active-plugin");
    fs::create_dir_all(&active_dir).unwrap();
    fs::write(
        active_dir.join("plugin.toml"),
        minimal_plugin_toml("active-plugin"),
    )
    .unwrap();

    // Disabled plugin
    let disabled_dir = root.path().join("disabled-plugin");
    fs::create_dir_all(&disabled_dir).unwrap();
    fs::write(
        disabled_dir.join("plugin.toml"),
        r#"name = "disabled-plugin"
version = "1.0.0"
description = "Should not load"
disabled = true
"#,
    )
    .unwrap();

    let manager = PluginManager::new(root.path());
    let plugins = manager.load_all().unwrap();

    assert_eq!(plugins.len(), 1, "disabled plugin must be excluded");
    assert_eq!(plugins[0].name, "active-plugin");
    assert!(manager.is_disabled("disabled-plugin"));
    assert!(!manager.is_disabled("active-plugin"));
}

// ─── 4. test_marketplace_adapter_returns_empty_when_no_url ───────────────────

/// When the registry URL is `None`, `list_remote()` must succeed and return
/// an empty list rather than erroring.
#[test]
fn test_marketplace_adapter_returns_empty_when_no_url() {
    let adapter = MarketplaceAdapter::new(None);
    let entries = adapter.list_remote().unwrap();
    assert!(
        entries.is_empty(),
        "list_remote() must return empty when no registry URL configured"
    );
}

// ─── 5. test_marketplace_sha256_verification_rejects_tampered ────────────────

/// `install_from_tarball()` must reject content whose sha256 does not match
/// the expected hex string and return `Err` without writing any files.
#[test]
fn test_marketplace_sha256_verification_rejects_tampered() {
    let target = TempDir::new().unwrap();
    let fake_tarball = b"not a real tarball and definitely tampered";
    let wrong_sha = "0000000000000000000000000000000000000000000000000000000000000000";

    let result = helios_extensibility::marketplace::install_from_tarball(
        fake_tarball,
        wrong_sha,
        target.path(),
    );

    assert!(
        result.is_err(),
        "install_from_tarball must reject tampered content"
    );
    // Target directory must remain untouched (no partial writes).
    let entries: Vec<_> = fs::read_dir(target.path()).unwrap().collect();
    assert!(
        entries.is_empty(),
        "no files must be written when sha256 verification fails"
    );
}

// ─── 6. test_marketplace_install_creates_plugin_dir ──────────────────────────

/// `install_from_tarball()` with a valid tarball and matching sha256 must
/// create the plugin directory and return a parsed `PluginManifest`.
#[test]
fn test_marketplace_install_creates_plugin_dir() {
    use flate2::write::GzEncoder;
    use flate2::Compression;
    use sha2::{Digest, Sha256};

    let target = TempDir::new().unwrap();

    // Build a minimal valid tarball in memory containing plugin.toml.
    let plugin_toml_content = minimal_plugin_toml("remote-plugin");
    let mut tar_buf = Vec::new();
    {
        let enc = GzEncoder::new(&mut tar_buf, Compression::fast());
        let mut ar = tar::Builder::new(enc);

        let bytes = plugin_toml_content.as_bytes();
        let mut header = tar::Header::new_gnu();
        header.set_path("plugin.toml").unwrap();
        header.set_size(bytes.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();

        ar.append(&header, bytes).unwrap();
        ar.into_inner().unwrap().finish().unwrap();
    }

    // Compute sha256 of the valid tarball.
    let mut hasher = Sha256::new();
    hasher.update(&tar_buf);
    let digest = format!("{:x}", hasher.finalize());

    let result = helios_extensibility::marketplace::install_from_tarball(
        &tar_buf,
        &digest,
        target.path(),
    );

    assert!(result.is_ok(), "install_from_tarball failed: {:?}", result);
    let manifest = result.unwrap();
    assert_eq!(manifest.name, "remote-plugin");
    assert!(
        target.path().join("plugin.toml").exists(),
        "plugin.toml must be extracted to target dir"
    );
}

// ─── 7. test_marketplace_registry_disabled_by_default ────────────────────────

/// The `MarketplaceAdapter` constructed with `None` URL represents the
/// "disabled by default" state. Calling `list_remote()` returns `Ok([])`
/// and calling `is_enabled()` returns `false`.
#[test]
fn test_marketplace_registry_disabled_by_default() {
    let adapter = MarketplaceAdapter::new(None);
    assert!(
        !adapter.is_enabled(),
        "marketplace must be disabled when no registry URL is set"
    );
    let result = adapter.list_remote();
    assert!(result.is_ok(), "list_remote on disabled adapter must not error");
    assert!(result.unwrap().is_empty());
}
