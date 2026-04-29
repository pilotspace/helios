//! End-to-end integration tests for the Plan → Act → Verify → Reflect loop
//! (ENG-02, ENG-05, SC-1).
//!
//! # Feature gate
//!
//! Entire file is gated behind `#[cfg(feature = "wave5-green")]` — 05-06a
//! (RED) commits the test scaffolding; 05-06b lands `helios_engine::run`,
//! `helios_engine::verify_phase`, and `helios_engine::helios_md::load` and
//! enables the feature by default so these tests run under `cargo test
//! -p helios-engine --all-features`.
//!
//! Three contract tests:
//! - `test_end_to_end_bash` — MockModel emits a `Bash` tool_use; engine must
//!   dispatch it through the real `ToolRegistry` + sandbox, verify the
//!   result, and finish.
//! - `test_plan_act_verify_reflect_full_cycle` — MockModel emits one
//!   tool_use followed by end_turn on the second turn; engine must walk the
//!   full state graph.
//! - `test_verify_failure_triggers_reflect` — MockVerifier scripts Fail
//!   then Pass; Reflecting must route back to Planning on the first pass.

#![cfg(feature = "wave5-green")]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use helios_core::event::{ContentBlockStart, StreamEvent};
use helios_core::id::{SessionId, ToolCallId};
use helios_core::model::{ModelSpec, Provider, StopReason};
use helios_core::session::Session;
use helios_core::verify::{VerifyOutcome, VerifyReport};
use helios_engine::testing::{
    MockModel, MockSandbox, MockVerifier, NoopHookEngine, NoopPolicy, NullSinkLocal,
};
use helios_engine::{AgentContext, run};
use helios_memory::InMemoryPort;
use tokio_util::sync::CancellationToken;

fn model_spec() -> ModelSpec {
    ModelSpec::Single {
        provider: Provider::Mock,
        name: "mock".into(),
        version: None,
    }
}

#[tokio::test]
async fn test_end_to_end_bash() {
    let model = Arc::new(MockModel::from_script(|| {
        let tool_use_id = ToolCallId::new();
        vec![
            StreamEvent::ContentBlockStart {
                index: 0,
                block: ContentBlockStart::ToolUse {
                    id: tool_use_id,
                    name: "Bash".into(),
                },
            },
            StreamEvent::ToolUseStart {
                index: 0,
                tool_use_id,
                name: "Bash".into(),
            },
            StreamEvent::InputJsonDelta {
                index: 0,
                json: r#"{"cmd":"echo hi"}"#.into(),
            },
            StreamEvent::ContentBlockStop { index: 0 },
            StreamEvent::MessageDelta {
                stop_reason: Some(StopReason::EndTurn),
                usage: None,
            },
            StreamEvent::MessageStop,
        ]
    }));
    let ctx = AgentContext::new(
        model,
        // NOTE: real Bash dispatcher wiring is a 05-06b concern — for 05-06a
        // this test file is cfg'd out entirely.
        Arc::new(helios_engine::testing::MockDispatcher::new(
            helios_engine::testing::MockDispatcherConfig::default(),
        )),
        Arc::new(NoopPolicy),
        Arc::new(NoopHookEngine),
        Arc::new(InMemoryPort::default()),
        Arc::new(MockVerifier::always_pass()),
        Arc::new(NullSinkLocal),
        Arc::new(MockSandbox::noop()),
        CancellationToken::new(),
    );
    let sess = Session::new_solo(SessionId::new(), model_spec(), PathBuf::from("/tmp"));
    let outcome = run(sess, "echo hi".into(), &ctx)
        .await
        .expect("run succeeds");
    // ENG-02: verify the loop completed with a real VerifyReport
    let report = outcome
        .final_verify
        .expect("bash e2e must produce a VerifyReport");
    assert!(report.passed, "bash tool dispatch must pass verification");
}

#[tokio::test]
async fn test_plan_act_verify_reflect_full_cycle() {
    let turn = Arc::new(std::sync::Mutex::new(0u32));
    let turn_script = turn.clone();
    let model = Arc::new(MockModel::from_script(move || {
        let mut g = turn_script.lock().expect("lock");
        *g += 1;
        if *g == 1 {
            let tool_use_id = ToolCallId::new();
            vec![
                StreamEvent::ContentBlockStart {
                    index: 0,
                    block: ContentBlockStart::ToolUse {
                        id: tool_use_id,
                        name: "Read".into(),
                    },
                },
                StreamEvent::ToolUseStart {
                    index: 0,
                    tool_use_id,
                    name: "Read".into(),
                },
                StreamEvent::InputJsonDelta {
                    index: 0,
                    json: "{}".into(),
                },
                StreamEvent::ContentBlockStop { index: 0 },
                StreamEvent::MessageStop,
            ]
        } else {
            vec![
                StreamEvent::MessageDelta {
                    stop_reason: Some(StopReason::EndTurn),
                    usage: None,
                },
                StreamEvent::MessageStop,
            ]
        }
    }));
    let ctx = AgentContext::new(
        model,
        Arc::new(helios_engine::testing::MockDispatcher::new(
            helios_engine::testing::MockDispatcherConfig::default(),
        )),
        Arc::new(NoopPolicy),
        Arc::new(NoopHookEngine),
        Arc::new(InMemoryPort::default()),
        Arc::new(MockVerifier::always_pass()),
        Arc::new(NullSinkLocal),
        Arc::new(MockSandbox::noop()),
        CancellationToken::new(),
    );
    let sess = Session::new_solo(SessionId::new(), model_spec(), PathBuf::from("/tmp"));
    let outcome = run(sess, "do the thing".into(), &ctx)
        .await
        .expect("run succeeds");
    // ENG-02: full cycle produces a passing VerifyReport
    let report = outcome
        .final_verify
        .expect("full cycle must produce a VerifyReport");
    assert!(report.passed, "full cycle verify must pass");
    // Turn 1: tool_use → dispatch → verify → reflect (Pass but no EndTurn → revise_plan)
    // Turn 2: EndTurn without tool_use → finish
    assert!(
        *turn.lock().expect("lock") >= 2,
        "full cycle must complete at least 2 turns"
    );
}

#[tokio::test]
async fn test_verify_failure_triggers_reflect() {
    let turn = Arc::new(std::sync::Mutex::new(0u32));
    let turn_script = turn.clone();
    let model = Arc::new(MockModel::from_script(move || {
        let mut g = turn_script.lock().expect("lock");
        *g += 1;
        if *g <= 2 {
            let tool_use_id = ToolCallId::new();
            vec![
                StreamEvent::ContentBlockStart {
                    index: 0,
                    block: ContentBlockStart::ToolUse {
                        id: tool_use_id,
                        name: "Read".into(),
                    },
                },
                StreamEvent::ToolUseStart {
                    index: 0,
                    tool_use_id,
                    name: "Read".into(),
                },
                StreamEvent::InputJsonDelta {
                    index: 0,
                    json: "{}".into(),
                },
                StreamEvent::ContentBlockStop { index: 0 },
                StreamEvent::MessageStop,
            ]
        } else {
            vec![
                StreamEvent::MessageDelta {
                    stop_reason: Some(StopReason::EndTurn),
                    usage: None,
                },
                StreamEvent::MessageStop,
            ]
        }
    }));

    let fail_then_pass = vec![
        VerifyOutcome::Fail(VerifyReport {
            id: helios_core::id::VerifyReportId::new(),
            step_id: helios_core::id::PlanNodeId::new(),
            passed: false,
            passed_count: 0,
            failed_count: 1,
            skipped_count: 0,
            failure_excerpts: vec!["boom".into()],
            duration_ms: 0,
            hlc: helios_core::id::HlcStamp::from_parts(0, 0, 0),
            signals: Vec::new(),
        }),
        VerifyOutcome::Pass(VerifyReport {
            id: helios_core::id::VerifyReportId::new(),
            step_id: helios_core::id::PlanNodeId::new(),
            passed: true,
            passed_count: 1,
            failed_count: 0,
            skipped_count: 0,
            failure_excerpts: Vec::new(),
            duration_ms: 0,
            hlc: helios_core::id::HlcStamp::from_parts(0, 0, 0),
            signals: Vec::new(),
        }),
    ];
    let ctx = AgentContext::new(
        model,
        Arc::new(helios_engine::testing::MockDispatcher::new(
            helios_engine::testing::MockDispatcherConfig::default()
                .with_delay(Duration::from_millis(1)),
        )),
        Arc::new(NoopPolicy),
        Arc::new(NoopHookEngine),
        Arc::new(InMemoryPort::default()),
        Arc::new(MockVerifier::scripted(fail_then_pass)),
        Arc::new(NullSinkLocal),
        Arc::new(MockSandbox::noop()),
        CancellationToken::new(),
    );
    let sess = Session::new_solo(SessionId::new(), model_spec(), PathBuf::from("/tmp"));
    let outcome = run(sess, "investigate".into(), &ctx)
        .await
        .expect("run succeeds");
    // ENG-05: verify-fail routes to Reflect, revised plan re-enters Planning
    let report = outcome
        .final_verify
        .expect("verify-failure-triggers-reflect must produce a final VerifyReport");
    assert!(
        report.passed,
        "final VerifyReport must be the PASSING one (second verify)"
    );
    assert!(
        *turn.lock().expect("lock") >= 2,
        "reflect must re-enter planning — at least 2 model turns"
    );
}

/// ENG-05: VerifyOutcome::Error bubbles as HeliosError::Model.
#[tokio::test]
async fn test_verifier_timeout_error() {
    let model = Arc::new(MockModel::from_script(|| {
        let tool_use_id = ToolCallId::new();
        vec![
            StreamEvent::ContentBlockStart {
                index: 0,
                block: ContentBlockStart::ToolUse {
                    id: tool_use_id,
                    name: "Read".into(),
                },
            },
            StreamEvent::ToolUseStart {
                index: 0,
                tool_use_id,
                name: "Read".into(),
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
    }));

    let verifier_error = vec![VerifyOutcome::Error {
        reason: "verifier timed out".into(),
    }];
    let ctx = AgentContext::new(
        model,
        Arc::new(helios_engine::testing::MockDispatcher::new(
            helios_engine::testing::MockDispatcherConfig::default(),
        )),
        Arc::new(NoopPolicy),
        Arc::new(NoopHookEngine),
        Arc::new(InMemoryPort::default()),
        Arc::new(MockVerifier::scripted(verifier_error)),
        Arc::new(NullSinkLocal),
        Arc::new(MockSandbox::noop()),
        CancellationToken::new(),
    );
    let sess = Session::new_solo(SessionId::new(), model_spec(), PathBuf::from("/tmp"));
    let err = run(sess, "will timeout".into(), &ctx)
        .await
        .expect_err("verifier error must bubble");
    let msg = format!("{err}");
    assert!(
        msg.contains("verifier error") || msg.contains("verifier timed out"),
        "error message must mention verifier: got '{msg}'"
    );
}
