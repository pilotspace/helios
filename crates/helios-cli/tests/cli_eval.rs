//! `helios eval <suite>` end-to-end integration tests (CLI-02).
//!
//! Wave-3 mock path: the `--model mock:canned` provider runs a NoopMemory /
//! NoopVerifier / NoopSandbox-backed `helios_eval::MockEvalRunner` through the
//! shared `CliRunnerBuilder::build_eval_context` entry point and emits a JSON
//! scorecard to stdout.

use assert_cmd::Command;
use predicates::prelude::*;

fn base() -> Command {
    let mut c = Command::cargo_bin("helios").expect("cargo-bin helios");
    c.env_remove("ANTHROPIC_API_KEY")
        .env_remove("OPENAI_API_KEY")
        .env_remove("HELIOS_MOCK_SCRIPT");
    c
}

fn fixtures_root() -> std::path::PathBuf {
    // helios-eval ships the bundled JSONL fixtures; surface to the CLI via
    // the `HELIOS_EVAL_FIXTURES` env var we set on assert_cmd invocations.
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates dir")
        .join("helios-eval/tests/fixtures")
}

#[test]
fn eval_swe_pro_mock_exits_zero_with_json_scorecard() {
    base()
        .env("HELIOS_EVAL_FIXTURES", fixtures_root())
        .args(["--model", "mock:canned"])
        .args(["eval", "swe-pro", "--subset", "1", "--seed", "42"])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"suite\": \"swe-pro\""))
        .stdout(predicate::str::contains("\"rng_seed\": 42"));
}

#[test]
fn eval_tau_retail_mock_exits_zero_with_suite_tag() {
    base()
        .env("HELIOS_EVAL_FIXTURES", fixtures_root())
        .args(["--model", "mock:canned"])
        .args(["eval", "tau-retail", "--subset", "1"])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"suite\": \"tau-retail\""));
}

#[test]
fn eval_unknown_suite_exits_one() {
    base()
        .env("HELIOS_EVAL_FIXTURES", fixtures_root())
        .args(["--model", "mock:canned"])
        .args(["eval", "not-a-suite"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("unknown suite"));
}
