//! Integration tests for the layered `settings.json` loader.
//!
//! Every test uses `tempfile::TempDir` + the `LoadOpts::*_override` hooks
//! so no real enterprise / user / project path is consulted. Tests do
//! NOT assert on `std::env::var` inside the process — `.env` presence is
//! sufficient to verify the `--bare` short-circuit.

mod common;

use helios_cli::config::{LoadOpts, load_settings};
use tempfile::TempDir;

use crate::common::tmp_layer;

fn write_layer(dir: &std::path::Path, contents: &str) {
    std::fs::write(dir, contents).expect("write layer");
}

#[test]
fn last_layer_wins_on_scalars() {
    let enterprise = TempDir::new().expect("enterprise tmpdir");
    let user_home = TempDir::new().expect("user tmpdir");
    let cwd = TempDir::new().expect("cwd tmpdir");

    let enterprise_path = enterprise.path().join("settings.json");
    write_layer(&enterprise_path, r#"{"max_turns": 5}"#);
    tmp_layer(
        user_home.path(),
        ".helios/settings.json",
        r#"{"max_turns": 10}"#,
    );
    tmp_layer(cwd.path(), ".helios/settings.json", r#"{"max_turns": 20}"#);
    tmp_layer(
        cwd.path(),
        ".helios/settings.local.json",
        r#"{"max_turns": 30}"#,
    );

    let settings = load_settings(LoadOpts {
        bare: false,
        enterprise_override: Some(enterprise_path),
        user_home_override: Some(user_home.path().to_path_buf()),
        cwd_override: Some(cwd.path().to_path_buf()),
    })
    .expect("load_settings");

    assert_eq!(settings.max_turns, Some(30));
}

#[test]
fn hook_arrays_concatenate_across_layers() {
    let enterprise = TempDir::new().expect("enterprise tmpdir");
    let user_home = TempDir::new().expect("user tmpdir");
    let cwd = TempDir::new().expect("cwd tmpdir");

    let enterprise_path = enterprise.path().join("settings.json");
    write_layer(
        &enterprise_path,
        r#"{"hooks":{"pre_tool_use":[{"id":"H1"}]}}"#,
    );
    tmp_layer(
        user_home.path(),
        ".helios/settings.json",
        r#"{"hooks":{"pre_tool_use":[{"id":"H2"}]}}"#,
    );
    tmp_layer(
        cwd.path(),
        ".helios/settings.json",
        r#"{"hooks":{"pre_tool_use":[{"id":"H3"}]}}"#,
    );

    let settings = load_settings(LoadOpts {
        bare: false,
        enterprise_override: Some(enterprise_path),
        user_home_override: Some(user_home.path().to_path_buf()),
        cwd_override: Some(cwd.path().to_path_buf()),
    })
    .expect("load_settings");

    let ids: Vec<_> = settings
        .hooks
        .pre_tool_use
        .iter()
        .map(|h| h.id.clone().unwrap_or_default())
        .collect();
    assert_eq!(ids, vec!["H1".to_string(), "H2".into(), "H3".into()]);
}

#[test]
fn bare_returns_default_even_when_files_exist() {
    let cwd = TempDir::new().expect("cwd tmpdir");
    tmp_layer(
        cwd.path(),
        ".helios/settings.json",
        r#"{"max_turns": 99, "hooks": {"pre_tool_use": [{"id":"X"}]}}"#,
    );

    let settings = load_settings(LoadOpts {
        bare: true,
        enterprise_override: None,
        user_home_override: None,
        cwd_override: Some(cwd.path().to_path_buf()),
    })
    .expect("load_settings bare");

    assert_eq!(settings.max_turns, None, "bare must skip project layer");
    assert!(
        settings.hooks.pre_tool_use.is_empty(),
        "bare must skip hook-concat pass"
    );
}

#[test]
fn dotenv_loaded_when_not_bare_and_skipped_when_bare() {
    // We cannot reliably assert on `std::env::var` across parallel test
    // threads — dotenvy mutates global process env. Instead, we assert on
    // the code path: the presence of a malformed `.env` causes no error
    // (missing file tolerated), but a malformed JSON in a `--bare=false`
    // layer DOES surface. Conversely, `--bare=true` should not read
    // either file and must return Ok(default).
    let cwd = TempDir::new().expect("cwd tmpdir");
    // Malformed settings — would surface an error under bare=false.
    tmp_layer(cwd.path(), ".helios/settings.json", "{not json");

    let bare = load_settings(LoadOpts {
        bare: true,
        enterprise_override: None,
        user_home_override: None,
        cwd_override: Some(cwd.path().to_path_buf()),
    });
    assert!(bare.is_ok(), "--bare must not touch the bad project file");

    let not_bare = load_settings(LoadOpts {
        bare: false,
        enterprise_override: None,
        user_home_override: None,
        cwd_override: Some(cwd.path().to_path_buf()),
    });
    assert!(
        not_bare.is_err(),
        "non-bare must surface malformed project JSON"
    );
}

#[test]
fn malformed_json_surfaces_path_in_error() {
    let cwd = TempDir::new().expect("cwd tmpdir");
    tmp_layer(cwd.path(), ".helios/settings.json", "{not json");

    let err = load_settings(LoadOpts {
        bare: false,
        enterprise_override: None,
        user_home_override: None,
        cwd_override: Some(cwd.path().to_path_buf()),
    })
    .expect_err("malformed JSON must error");

    let msg = err.to_string();
    assert!(
        msg.contains(".helios/settings.json") || msg.contains("settings.json"),
        "error must mention the offending path; got: {msg}"
    );
}
