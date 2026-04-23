//! Headless `helios -p` end-to-end integration tests (CLI-01).
//!
//! Wave-2 scope: only the `mock:<script>` provider path runs a full engine
//! loop. The real-Anthropic path exits 1 on a missing `ANTHROPIC_API_KEY`
//! before any registry/memory/sandbox wiring — asserted below.

use assert_cmd::Command;
use predicates::prelude::*;

/// Isolate from the ambient environment so CI + developer machines both
/// reach the same error paths regardless of `~/.anthropic` state.
fn base() -> Command {
    let mut c = Command::cargo_bin("helios").expect("cargo-bin helios");
    c.env_remove("ANTHROPIC_API_KEY")
        .env_remove("OPENAI_API_KEY")
        .env_remove("HELIOS_MOCK_SCRIPT");
    c
}

#[test]
fn mock_canned_prompt_exits_zero_with_ndjson() {
    // The binary emits at least one NDJSON line wrapping an AgentEvent
    // (UserPrompt, SessionFinished, …) under the schema_version envelope.
    base()
        .arg("-p")
        .arg("smoke")
        .args(["--model", "mock:canned"])
        .args(["--output-format", "stream-json"])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"schema_version\":\"0.1.0\""))
        .stdout(predicate::str::contains("\"type\":\"session_finished\""));
}

#[test]
fn missing_anthropic_api_key_exits_one() {
    base()
        .arg("-p")
        .arg("needs-key")
        .args(["--model", "anthropic:claude-opus-4-7"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("ANTHROPIC_API_KEY"));
}

#[test]
fn openrouter_prefix_returns_phase9_error() {
    base()
        .arg("-p")
        .arg("any")
        .args(["--model", "openrouter:deepseek-v3.2:free"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("OpenRouter"))
        .stderr(predicate::str::contains("Phase 9"));
}

#[test]
fn debug_helios_md_exits_zero() {
    // Composed markdown may be empty on CI if no HELIOS.md files exist —
    // we only assert successful exit, not stdout content.
    base().arg("--debug-helios-md").assert().success();
}

#[test]
fn default_stream_json_on_non_tty() {
    // When stdout is piped (assert_cmd always pipes), default output
    // format is stream-json — we assert the envelope appears without
    // passing --output-format explicitly.
    base()
        .arg("-p")
        .arg("auto-format")
        .args(["--model", "mock:canned"])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"schema_version\":\"0.1.0\""));
}
