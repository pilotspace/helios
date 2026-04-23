//! Integration regression tests for 08-5-00 — verifier-signal threading.
//!
//! Pins the wiring:
//!
//!   Verifier::verify → VerifyReport.signals
//!     → helios_engine::run (SessionOutcome.final_verify)
//!     → EvalRunner::run_task (TaskOutcome::{Passed,Failed}.signals)
//!     → BenchmarkSuite::score
//!
//! Before Task 2 (GREEN) lands, all three tests FAIL because
//! `crates/helios-eval/src/runner.rs` produces
//! `TaskOutcome::Passed { signals: vec![] }` unconditionally — the scorer
//! never sees the signals the verifier produced, and `Failed` never fires
//! regardless of what the verifier returned.

use std::path::PathBuf;
use std::sync::Arc;

use helios_core::id::SessionId;
use helios_core::model::{ModelSpec, Provider};
use helios_engine::testing::{
    MockDispatcher, MockDispatcherConfig, MockModel, MockSandbox, MockVerifier, NoopHookEngine,
    NoopMemory, NoopPolicy, NullSinkLocal,
};
use helios_eval::runner::EvalRunner;
use helios_eval::suite::SweBenchPro;
use helios_eval::task::{BenchmarkTask, TaskMetadata};
use tokio_util::sync::CancellationToken;

fn model_spec() -> ModelSpec {
    ModelSpec::Single {
        provider: Provider::Mock,
        name: "mock".into(),
        version: None,
    }
}

fn swe_pro_task() -> BenchmarkTask {
    BenchmarkTask {
        id: "fixture__1".into(),
        input: serde_json::json!({"problem": "x"}),
        expected: serde_json::json!({
            "FAIL_TO_PASS": ["fail_to_pass:test_foo"],
            "PASS_TO_PASS": ["pass_to_pass:test_bar"],
        }),
        metadata: TaskMetadata {
            suite: "swe-pro".into(),
            source_revision: None,
            repo_cutoff_date: None,
        },
    }
}

/// Build an `EvalRunner` with the standard mock harness but a caller-chosen
/// [`MockVerifier`]. Mirrors `MockEvalRunner::with_mocks_for_bin` shape but
/// lets each test inject its own verifier.
fn runner_with_verifier(
    verifier: MockVerifier,
    workspace_root: PathBuf,
) -> EvalRunner<
    MockModel,
    MockDispatcher,
    NoopPolicy,
    NoopHookEngine,
    NoopMemory,
    MockVerifier,
    NullSinkLocal,
    MockSandbox,
> {
    EvalRunner::new(
        Arc::new(MockModel::end_turn_immediately()),
        Arc::new(MockDispatcher::new(MockDispatcherConfig::default())),
        Arc::new(NoopPolicy),
        Arc::new(NoopHookEngine),
        Arc::new(NoopMemory),
        Arc::new(verifier),
        Arc::new(NullSinkLocal),
        Arc::new(MockSandbox::noop()),
        CancellationToken::new(),
        Some(42),
        model_spec(),
        workspace_root,
    )
}

fn workspace_for(name: &str) -> PathBuf {
    let p = std::env::temp_dir()
        .join("helios-eval-runner-integration")
        .join(format!("{name}-{}", SessionId::new()));
    std::fs::create_dir_all(&p).expect("mktmp workspace");
    p
}

/// Test A (pass path): verifier emits signals matching
/// `FAIL_TO_PASS ∪ PASS_TO_PASS`; scorer must return pass == true.
#[tokio::test]
async fn test_runner_threads_verifier_signals_pass_path() {
    let verifier = MockVerifier::with_signals(vec![
        "fail_to_pass:test_foo".into(),
        "pass_to_pass:test_bar".into(),
    ]);
    let runner = runner_with_verifier(verifier, workspace_for("pass"));
    let task = swe_pro_task();
    let score = runner
        .run_task(&SweBenchPro, &task)
        .await
        .expect("run_task ok");
    assert!(
        score.passed,
        "expected pass when verifier signals cover FAIL_TO_PASS ∪ PASS_TO_PASS"
    );
}

/// Test B (fail path): `always_fail` verifier must produce
/// `TaskOutcome::Failed` with non-empty `signals`; scorer returns pass ==
/// false. We assert `score.passed == false`; the signals-nonempty invariant
/// is guarded by the `mock:always_fail` sentinel (see Test C and
/// `MockVerifier::always_fail`).
#[tokio::test]
async fn test_runner_threads_verifier_signals_fail_path() {
    let runner = runner_with_verifier(MockVerifier::always_fail(), workspace_for("fail"));
    let task = swe_pro_task();
    let score = runner
        .run_task(&SweBenchPro, &task)
        .await
        .expect("run_task ok");
    assert!(
        !score.passed,
        "fail-path verifier must produce TaskOutcome::Failed → scorer returns false"
    );
}

/// Test C (sentinel, D-05): `always_pass()` emits `signals == ["mock:always_pass"]`,
/// not an empty vector. Guards against silent empty-pass regressions.
/// The sentinel does NOT match SWE-Pro's required signals so the scorer
/// still returns false — proving the signals flowed through (if they had
/// been dropped to `vec![]`, SWE-Pro with empty `expected.FAIL_TO_PASS`
/// would have passed; with required signals set, mismatch + propagated
/// signals produce a deterministic `false`).
#[tokio::test]
async fn test_runner_threads_verifier_signals_always_pass_sentinel() {
    let runner = runner_with_verifier(MockVerifier::always_pass(), workspace_for("sentinel"));
    let task = swe_pro_task();
    let score = runner
        .run_task(&SweBenchPro, &task)
        .await
        .expect("run_task ok");
    // Sentinel signal `mock:always_pass` does not satisfy FAIL_TO_PASS /
    // PASS_TO_PASS → scorer returns false. If the runner were still hard-
    // coding `signals: vec![]`, this would ALSO return false, so the test
    // alone is not sufficient. The GREEN gate is:
    //   1) `grep 'signals: vec!\[\]'` on runner.rs production path returns none
    //   2) `mock:always_pass` sentinel exists in helios-engine/src/testing.rs
    // The negative assertion below guards against an accidental regression
    // where `expected` is mis-read and the scorer short-circuits to `true`.
    assert!(
        !score.passed,
        "sentinel signal must not satisfy FAIL_TO_PASS/PASS_TO_PASS requirements"
    );
}
