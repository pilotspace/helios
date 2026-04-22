//! End-to-end test: synthetic workspace with a deliberate D-20 tier
//! violation. `cargo xtask check-layers` MUST exit non-zero with a
//! violation message that mentions both the offending crate and its
//! forbidden target.
//!
//! Strategy: build a minimal workspace in a `tempdir`, spawn the xtask
//! binary via `CARGO_BIN_EXE_xtask`, point it at the fixture through
//! `HELIOS_WORKSPACE_ROOT`, and assert on `std::process::Output`.

use std::fs;
use std::path::Path;
use std::process::Command;

/// Write a three-crate synthetic workspace:
///
/// - `helios-core` (tier 0) — no deps
/// - `helios-engine` (tier 2) — depends on helios-core (legal)
/// - `helios-memory` (tier 1) — depends on helios-core AND helios-engine
///   (illegal: tier 1 cannot depend on tier 2)
fn write_violation_fixture(root: &Path) {
    fs::create_dir_all(root.join("crates/helios-core")).expect("mkdir core");
    fs::create_dir_all(root.join("crates/helios-memory")).expect("mkdir memory");
    fs::create_dir_all(root.join("crates/helios-engine")).expect("mkdir engine");

    let root_manifest = "\
[workspace]
members = [\"crates/helios-core\", \"crates/helios-memory\", \"crates/helios-engine\"]
resolver = \"3\"

[workspace.package]
version = \"0.0.0\"
edition = \"2024\"
";
    fs::write(root.join("Cargo.toml"), root_manifest).expect("write root");

    fs::write(
        root.join("crates/helios-core/Cargo.toml"),
        "[package]\nname = \"helios-core\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\n[dependencies]\n",
    )
    .expect("write core");

    fs::write(
        root.join("crates/helios-engine/Cargo.toml"),
        "[package]\nname = \"helios-engine\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\n\
         [dependencies]\nhelios-core = { path = \"../helios-core\" }\n",
    )
    .expect("write engine");

    // VIOLATION: memory (tier 1) depends on engine (tier 2).
    fs::write(
        root.join("crates/helios-memory/Cargo.toml"),
        "[package]\nname = \"helios-memory\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\n\
         [dependencies]\nhelios-core = { path = \"../helios-core\" }\n\
         helios-engine = { path = \"../helios-engine\" }\n",
    )
    .expect("write memory");
}

/// Write a clean three-crate workspace with no violations.
fn write_clean_fixture(root: &Path) {
    fs::create_dir_all(root.join("crates/helios-core")).expect("mkdir core");
    fs::create_dir_all(root.join("crates/helios-memory")).expect("mkdir memory");
    fs::create_dir_all(root.join("crates/helios-engine")).expect("mkdir engine");

    fs::write(
        root.join("Cargo.toml"),
        "[workspace]\nmembers = [\"crates/helios-core\", \"crates/helios-memory\", \
         \"crates/helios-engine\"]\nresolver = \"3\"\n",
    )
    .expect("write root");

    for (name, extra_deps) in [
        ("helios-core", ""),
        (
            "helios-memory",
            "helios-core = { path = \"../helios-core\" }\n",
        ),
        (
            "helios-engine",
            "helios-core = { path = \"../helios-core\" }\n\
             helios-memory = { path = \"../helios-memory\" }\n",
        ),
    ] {
        let body = format!(
            "[package]\nname = \"{name}\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\n\
             [dependencies]\n{extra_deps}"
        );
        fs::write(root.join(format!("crates/{name}/Cargo.toml")), body).expect("write member");
    }
}

/// Write a workspace with a deliberately malformed member manifest to
/// exercise the fuzz-safe soft-violation path.
fn write_malformed_fixture(root: &Path) {
    fs::create_dir_all(root.join("crates/helios-core")).expect("mkdir core");
    fs::create_dir_all(root.join("crates/helios-memory")).expect("mkdir memory");

    fs::write(
        root.join("Cargo.toml"),
        "[workspace]\nmembers = [\"crates/helios-core\", \"crates/helios-memory\"]\nresolver = \"3\"\n",
    )
    .expect("write root");

    fs::write(
        root.join("crates/helios-core/Cargo.toml"),
        "[package]\nname = \"helios-core\"\nversion = \"0.0.0\"\nedition = \"2024\"\n",
    )
    .expect("write core");

    // Garbled member: missing closing quote, stray bytes.
    fs::write(
        root.join("crates/helios-memory/Cargo.toml"),
        "[package\nname = \"helios-memory\nversion =\n",
    )
    .expect("write malformed member");
}

fn xtask_bin() -> &'static str {
    env!("CARGO_BIN_EXE_xtask")
}

#[test]
fn synthetic_tier_violation_exits_nonzero_with_offender_named() {
    let tmp = tempfile::tempdir().expect("tempdir");
    write_violation_fixture(tmp.path());

    let output = Command::new(xtask_bin())
        .arg("check-layers")
        .env("HELIOS_WORKSPACE_ROOT", tmp.path())
        .output()
        .expect("spawn xtask");

    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();

    assert!(
        !output.status.success(),
        "xtask should have failed on violation; stdout={stdout}; stderr={stderr}"
    );
    assert!(
        stderr.contains("helios-memory"),
        "stderr must mention the offender: {stderr}"
    );
    assert!(
        stderr.contains("helios-engine"),
        "stderr must mention the forbidden target: {stderr}"
    );
    assert!(
        stderr.contains("violation") || stderr.contains("forbidden"),
        "stderr should describe the violation: {stderr}"
    );
}

#[test]
fn clean_synthetic_workspace_exits_zero() {
    let tmp = tempfile::tempdir().expect("tempdir");
    write_clean_fixture(tmp.path());

    let output = Command::new(xtask_bin())
        .arg("check-layers")
        .env("HELIOS_WORKSPACE_ROOT", tmp.path())
        .output()
        .expect("spawn xtask");

    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();

    assert!(
        output.status.success(),
        "clean workspace should exit 0; stderr={stderr}"
    );
}

#[test]
fn malformed_member_manifest_is_soft_violation_not_panic() {
    let tmp = tempfile::tempdir().expect("tempdir");
    write_malformed_fixture(tmp.path());

    let output = Command::new(xtask_bin())
        .arg("check-layers")
        .env("HELIOS_WORKSPACE_ROOT", tmp.path())
        .output()
        .expect("spawn xtask");

    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();

    // Exit code 1 (soft violations) NOT 2 (hard error / panic). The linter
    // stayed alive and reported the parse error as a violation.
    assert_eq!(
        output.status.code(),
        Some(1),
        "malformed member must be a soft violation (exit 1), \
         got code {:?}; stderr={stderr}",
        output.status.code()
    );
    assert!(
        stderr.contains("parse"),
        "stderr should name the parse failure: {stderr}"
    );
    assert!(
        stderr.contains("helios-memory"),
        "stderr should reference the malformed member path: {stderr}"
    );
}

#[test]
fn unknown_subcommand_prints_help_and_fails() {
    let output = Command::new(xtask_bin())
        .arg("nonexistent-command")
        .output()
        .expect("spawn xtask");
    assert!(!output.status.success(), "unknown subcommand must fail");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("unknown subcommand"), "stderr: {stderr}");
}
