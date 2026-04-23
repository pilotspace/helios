//! `helios session <action>` end-to-end integration tests (CLI-02).
//!
//! Wave-3 mock path: `list` honors `HELIOS_MOCK_SESSIONS`; `show` parses
//! the id and renders an empty-transcript stub; `fork` + `delete` print
//! their respective deferred notices (SESSION-FORK-01, MEM-DELETE-01)
//! mirroring the D-17 / B-08 resolutions from 08-CONTEXT.md.

use assert_cmd::Command;
use predicates::prelude::*;

fn base() -> Command {
    let mut c = Command::cargo_bin("helios").expect("cargo-bin helios");
    c.env_remove("ANTHROPIC_API_KEY")
        .env_remove("OPENAI_API_KEY")
        .env_remove("HELIOS_MOCK_SESSIONS");
    c
}

const VALID_SID: &str = "sess_018fcdcb-1234-7abc-8def-0123456789ab";

#[test]
fn session_list_empty_emits_deferred_notice_exit_zero() {
    base()
        .args(["session", "list", "--limit", "20"])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"sessions\":[]"))
        .stdout(predicate::str::contains("MEM-LIST-01"));
}

#[test]
fn session_list_honors_mock_env_exit_zero() {
    base()
        .env(
            "HELIOS_MOCK_SESSIONS",
            "sess_00000000-0000-7000-8000-000000000001,sess_00000000-0000-7000-8000-000000000002",
        )
        .args(["session", "list", "--limit", "5"])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "sess_00000000-0000-7000-8000-000000000001",
        ));
}

#[test]
fn session_show_valid_id_emits_empty_transcript_exit_zero() {
    base()
        .args(["session", "show", VALID_SID])
        .assert()
        .success()
        .stdout(predicate::str::contains(VALID_SID))
        .stdout(predicate::str::contains("MEM-SHOW-01"));
}

#[test]
fn session_fork_emits_tracking_notice_exit_zero() {
    base()
        .args(["session", "fork", VALID_SID])
        .assert()
        .success()
        .stdout(predicate::str::contains("SESSION-FORK-01"));
}

#[test]
fn session_delete_valid_id_emits_tracking_notice_exit_zero() {
    base()
        .args(["session", "delete", "-y", VALID_SID])
        .assert()
        .success()
        .stdout(predicate::str::contains("MEM-DELETE-01"));
}

#[test]
fn session_delete_invalid_id_exits_one() {
    base()
        .args(["session", "delete", "not-a-ulid"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("invalid session id"));
}
