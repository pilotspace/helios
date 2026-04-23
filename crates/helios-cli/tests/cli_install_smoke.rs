//! `cargo install --path crates/helios-cli` env-gated smoke test.
//!
//! Gated by `HELIOS_INSTALL_SMOKE=1` — skips cleanly otherwise so the
//! default `cargo test -p helios-cli` run stays fast. When enabled, runs
//! `cargo install` into a throwaway `--root <tmp>` dir and executes the
//! resulting `<tmp>/bin/helios --version` to prove the bin exists and
//! boots.

#[test]
fn cargo_install_from_path_succeeds() {
    if std::env::var("HELIOS_INSTALL_SMOKE").ok().as_deref() != Some("1") {
        eprintln!("skipping: HELIOS_INSTALL_SMOKE not set");
        return;
    }
    let tmp = tempfile::tempdir().expect("tmp");
    // Workspace root = two `parent()` hops from the test's `CARGO_MANIFEST_DIR`
    // (which is `crates/helios-cli`).
    let manifest = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest
        .parent()
        .and_then(std::path::Path::parent)
        .expect("workspace root");

    let status = std::process::Command::new(env!("CARGO"))
        .current_dir(workspace_root)
        .args([
            "install",
            "--path",
            "crates/helios-cli",
            "--bin",
            "helios",
            "--force",
            "--root",
        ])
        .arg(tmp.path())
        .status()
        .expect("cargo install spawn");
    assert!(status.success(), "cargo install failed");

    let bin = tmp.path().join("bin").join("helios");
    let out = std::process::Command::new(&bin)
        .arg("--version")
        .output()
        .expect("spawn installed helios --version");
    assert!(
        out.status.success(),
        "--version exited non-zero: stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        String::from_utf8_lossy(&out.stdout).starts_with("helios "),
        "unexpected --version output: {}",
        String::from_utf8_lossy(&out.stdout)
    );
}
