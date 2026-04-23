//! `runner::mock_end_to_end` — EvalRunner smoke test end-to-end with
//! mock-harness components from `helios_engine::testing` + `InMemoryPort`
//! (helios-memory dev-no-lunaris feature).
//!
//! The `MockModel::end_turn_immediately` script terminates the engine loop
//! on the first turn (MessageDelta { stop_reason: EndTurn } + MessageStop),
//! so `helios_engine::run` returns a `Session<Finished>` without tool
//! dispatch or verify — exactly the minimum to prove the eight-generic
//! runner composes and `run_suite` produces a scorecard.
//!
//! Deferred to 07-03 (gated integration): real verify-report → signals
//! wiring + multi-turn tool dispatch. See runner.rs "Engine integration
//! deferred" docblock.

use std::path::PathBuf;
use std::sync::Arc;

use helios_core::model::{ModelSpec, Provider};
use helios_engine::testing::{
    MockDispatcher, MockDispatcherConfig, MockModel, MockSandbox, MockVerifier, NoopHookEngine,
    NoopMemory, NoopPolicy, NullSinkLocal,
};
use helios_eval::runner::EvalRunner;
use helios_eval::suite::BenchmarkSuite;
use helios_eval::task::{BenchmarkTask, TaskMetadata};
use serde_json::json;
use tokio_util::sync::CancellationToken;

fn mock_spec() -> ModelSpec {
    ModelSpec::Single {
        provider: Provider::Mock,
        name: "mock".into(),
        version: None,
    }
}

/// Trivial in-process suite — `score` returns `true` for any Passed outcome.
/// Used to prove runner composes; real suite logic lives in 07-01.
struct PassthroughSuite;

#[async_trait::async_trait]
impl BenchmarkSuite for PassthroughSuite {
    fn id(&self) -> &'static str {
        "mock"
    }
    async fn load_tasks(
        &self,
        _root: &std::path::Path,
        _subset: Option<usize>,
    ) -> helios_eval::EvalResult<Vec<BenchmarkTask>> {
        Ok(vec![])
    }
    fn score(
        &self,
        _task: &BenchmarkTask,
        outcome: &helios_eval::task::TaskOutcome,
    ) -> helios_eval::EvalResult<bool> {
        Ok(matches!(
            outcome,
            helios_eval::task::TaskOutcome::Passed { .. }
        ))
    }
}

#[tokio::test]
async fn mock_end_to_end() {
    let tmp = tempfile::tempdir().expect("tmp");
    let runner = EvalRunner::new(
        Arc::new(MockModel::end_turn_immediately()),
        Arc::new(MockDispatcher::new(MockDispatcherConfig::default())),
        Arc::new(NoopPolicy),
        Arc::new(NoopHookEngine),
        Arc::new(NoopMemory),
        Arc::new(MockVerifier::always_pass()),
        Arc::new(NullSinkLocal),
        Arc::new(MockSandbox::noop()),
        CancellationToken::new(),
        Some(1729),
        mock_spec(),
        PathBuf::from(tmp.path()),
    );

    let task = BenchmarkTask {
        id: "mock__1".into(),
        input: json!({"prompt": "hi"}),
        expected: json!({}),
        metadata: TaskMetadata {
            suite: "mock".into(),
            source_revision: None,
            repo_cutoff_date: None,
        },
    };

    let suite = PassthroughSuite;
    let scorecard = runner
        .run_suite(&suite, &[task])
        .await
        .expect("run_suite ok");

    assert_eq!(scorecard.per_task.len(), 1, "one row per task");
    assert_eq!(scorecard.aggregate.total, 1);
    // Passthrough suite scores the Passed outcome the runner emits as true.
    assert_eq!(scorecard.aggregate.passed, 1);
    assert_eq!(scorecard.reproducibility.rng_seed, 1729);

    // Cost tracker is reachable and snapshot returns a CostBreakdown.
    let agg = runner.cost.snapshot_aggregate();
    assert_eq!(agg.prompt_tokens, 0, "MockModel emits no usage");
}
