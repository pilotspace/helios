//! `helios replay --session <id> --as-of <hlc>` end-to-end integration test
//! (CLI-02).
//!
//! Wave-3 mock path: the shared `CliRunnerBuilder::build_eval_context` wires
//! a `MockEvalRunner` whose `NoopMemory` returns empty `as_of` episodes —
//! the replay path still finds the matching row in the scorecard JSON and
//! emits a valid `ReplayReport`.
//!
//! The scorecard path is passed via `HELIOS_SCORECARD` env because the
//! locked clap derive tree (Wave 1) does not expose a `--scorecard` flag.
//! Drift: see 08-02-SUMMARY.md §Drifts (D-replay-scorecard-env).

use assert_cmd::Command;
use predicates::prelude::*;
use std::path::PathBuf;

fn base() -> Command {
    let mut c = Command::cargo_bin("helios").expect("cargo-bin helios");
    c.env_remove("ANTHROPIC_API_KEY")
        .env_remove("OPENAI_API_KEY")
        .env_remove("HELIOS_MOCK_SCRIPT");
    c
}

fn write_fixture_scorecard(dir: &std::path::Path, sid_uuid: &str) -> PathBuf {
    let scorecard_json = format!(
        r#"{{
  "suite": "mock",
  "reproducibility": {{
    "rng_seed": 1729,
    "model": {{"provider": "mock", "name": "canned", "version": null}},
    "model_version": null,
    "temperature": null,
    "lunaris_fingerprint": "fixture",
    "helios_git_sha": "fixture",
    "cargo_version": "fixture",
    "timestamp": {{"wall_ms": 0, "counter": 0, "node_id": 0}}
  }},
  "aggregate": {{
    "total": 1,
    "passed": 1,
    "pass_rate": 1.0,
    "cost": {{"prompt_tokens": 0, "completion_tokens": 0, "cache_read_tokens": 0, "cache_creation_tokens": 0, "usd_total": 0.0}}
  }},
  "per_task": [{{
    "task_id": "fixture__1",
    "sid": "{sid_uuid}",
    "start_hlc": {{"wall_ms": 0, "counter": 0, "node_id": 0}},
    "end_hlc": {{"wall_ms": 100, "counter": 0, "node_id": 0}},
    "passed": true,
    "cost": {{"prompt_tokens": 0, "completion_tokens": 0, "cache_read_tokens": 0, "cache_creation_tokens": 0, "usd_total": 0.0}},
    "contamination": {{"risk": "low", "reason": "fixture"}}
  }}]
}}"#
    );
    let path = dir.join("scorecard.json");
    std::fs::write(&path, scorecard_json).expect("write scorecard");
    path
}

#[test]
fn replay_from_fixture_scorecard_exits_zero() {
    // Build a known sid, write a fixture scorecard carrying that sid, invoke
    // `helios replay --session <sid> --as-of hlc(100,0,0)` with
    // `HELIOS_SCORECARD=<path>`. The NoopMemory `as_of` returns an empty
    // episodes vec — that is still a well-formed `ReplayReport` with
    // `episode_count = 0`.
    let dir = tempfile::tempdir().expect("tmp");
    // A known-shape UUIDv7 — `SessionId` serializes transparently as the
    // bare UUID while its `FromStr` requires the `sess_` display prefix.
    let sid_uuid = "018fcdcb-1234-7abc-8def-0123456789ab";
    let cli_arg = format!("sess_{sid_uuid}");
    let path = write_fixture_scorecard(dir.path(), sid_uuid);
    base()
        .env("HELIOS_SCORECARD", &path)
        .args(["--model", "mock:canned"])
        .args(["replay", "--session", &cli_arg, "--as-of", "hlc(100,0,0)"])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"episode_count\":0"))
        .stdout(predicate::str::contains("fixture__1"));
}

#[test]
fn replay_missing_scorecard_env_exits_one() {
    base()
        .args(["--model", "mock:canned"])
        .args([
            "replay",
            "--session",
            "sess_00000000-0000-7000-8000-000000000000",
            "--as-of",
            "hlc(0,0,0)",
        ])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("HELIOS_SCORECARD"));
}
