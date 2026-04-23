//! `helios --version` + `helios --help` smoke tests.

use assert_cmd::Command;
use predicates::str::contains;

#[test]
fn version_flag_exits_zero_and_starts_with_helios() {
    let mut cmd = Command::cargo_bin("helios").expect("locate helios binary");
    cmd.arg("--version");
    let assert = cmd.assert().success();
    let output = assert.get_output();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.starts_with("helios "),
        "expected stdout to start with 'helios '; got: {stdout}"
    );
}

#[test]
fn help_flag_exits_zero_and_lists_subcommands() {
    let mut cmd = Command::cargo_bin("helios").expect("locate helios binary");
    cmd.arg("--help");
    cmd.assert()
        .success()
        .stdout(contains("eval"))
        .stdout(contains("replay"))
        .stdout(contains("session"));
}
