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

use helios_core::event::{ContentBlockStart, StreamEvent};
use helios_core::id::{SessionId, ToolCallId};
use helios_core::model::{ModelSpec, Provider, StopReason};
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

/// Mock model that emits a single tool_use block then ends the turn — forces
/// the engine through the Verify phase so the verifier actually fires and
/// populates `SessionOutcome.final_verify`. `end_turn_immediately` skips the
/// tool-use branch entirely which would short-circuit before Verify.
fn tool_use_then_end_turn() -> MockModel {
    MockModel::from_script(|| {
        let tool_use_id = ToolCallId::new();
        vec![
            StreamEvent::ContentBlockStart {
                index: 0,
                block: ContentBlockStart::ToolUse {
                    id: tool_use_id,
                    name: "Noop".into(),
                },
            },
            StreamEvent::ToolUseStart {
                index: 0,
                tool_use_id,
                name: "Noop".into(),
            },
            StreamEvent::InputJsonDelta {
                index: 0,
                json: "{}".into(),
            },
            StreamEvent::ContentBlockStop { index: 0 },
            StreamEvent::MessageDelta {
                stop_reason: Some(StopReason::EndTurn),
                usage: None,
            },
            StreamEvent::MessageStop,
        ]
    })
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
        Arc::new(tool_use_then_end_turn()),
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

/// Test B (fail path): verifier returns `Fail` on turn 1; the engine
/// captures the fail report + revises the plan. Turn 2 emits no tool-use
/// so the loop takes the `_ => Ok(SessionOutcome { ..., final_verify })`
/// fallthrough, surfacing the captured fail report. The runner must then
/// collapse it into `TaskOutcome::Failed` with the verifier's signals
/// propagated (NOT `vec![]`) and the scorer must return `false`.
#[tokio::test]
async fn test_runner_threads_verifier_signals_fail_path() {
    use helios_core::id::{HlcStamp, PlanNodeId, VerifyReportId};
    use helios_core::verify::{VerifyOutcome, VerifyReport};
    use std::sync::Mutex;

    // Stateful model: turn 1 emits tool_use → forces Verify to run.
    // Turn 2 emits only MessageStop → no tool-use → loop takes the
    // `streaming.finish()` return path with the captured fail report.
    let turn_counter = Arc::new(Mutex::new(0u32));
    let counter = turn_counter.clone();
    let model = MockModel::from_script(move || {
        let mut n = counter.lock().expect("lock");
        *n += 1;
        if *n == 1 {
            let tool_use_id = ToolCallId::new();
            vec![
                StreamEvent::ContentBlockStart {
                    index: 0,
                    block: ContentBlockStart::ToolUse {
                        id: tool_use_id,
                        name: "Noop".into(),
                    },
                },
                StreamEvent::ToolUseStart {
                    index: 0,
                    tool_use_id,
                    name: "Noop".into(),
                },
                StreamEvent::InputJsonDelta {
                    index: 0,
                    json: "{}".into(),
                },
                StreamEvent::ContentBlockStop { index: 0 },
                StreamEvent::MessageDelta {
                    stop_reason: Some(StopReason::EndTurn),
                    usage: None,
                },
                StreamEvent::MessageStop,
            ]
        } else {
            vec![StreamEvent::MessageStop]
        }
    });

    // Single scripted Fail. Once consumed the MockVerifier falls back to
    // the sticky default (same Fail), but the loop should not re-enter
    // the Verify phase on turn 2.
    let fail_report = VerifyReport {
        id: VerifyReportId::new(),
        step_id: PlanNodeId::new(),
        passed: false,
        passed_count: 0,
        failed_count: 1,
        skipped_count: 0,
        failure_excerpts: vec!["synthetic test failure".into()],
        duration_ms: 0,
        hlc: HlcStamp::from_parts(0, 0, 0),
        signals: vec!["fail:tests::synthetic".into()],
    };
    let verifier = MockVerifier::scripted(vec![VerifyOutcome::Fail(fail_report)]);

    let runner = EvalRunner::new(
        Arc::new(model),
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
        workspace_for("fail"),
    );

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
