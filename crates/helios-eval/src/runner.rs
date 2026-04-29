//! `EvalRunner` — benchmark-harness orchestration over the Helios engine.
//!
//! # Role
//!
//! Composes the eight template deps an [`AgentContext`] needs, then per task:
//!
//! 1. Allocates a fresh [`SessionId`].
//! 2. Builds a per-task cwd under [`Self::workspace_root`] so `Bash`/tool
//!    edits don't cross-contaminate across eval tasks.
//! 3. Constructs a scoped [`AgentContext`] whose memory is
//!    [`SessionScopedMemory<Mem>`] and whose sink is
//!    [`CostTrackerSink<E>`] — fresh via [`AgentContext::new`] (NOT
//!    clone-then-mutate; the memory generic parameter differs so clone is
//!    type-incompatible).
//! 4. Invokes [`helios_engine::run`] (the canonical Plan → Act → Verify →
//!    Reflect loop).
//! 5. Scores via the supplied [`BenchmarkSuite`] and emits a [`TaskScore`].
//!
//! # Reproducibility (D-29)
//!
//! Each runner captures a [`Reproducibility`] record at construction time
//! from the build-time `HELIOS_LUNARIS_SHA` / `HELIOS_GIT_SHA` env vars the
//! 07-00 `build.rs` populates (via `option_env!`). RNG seed comes from the
//! caller (`Some`) or wall-clock ms (`None`) — the resulting `rng_seed` is
//! surfaced in the scorecard so replay runs (07-03) can reconstitute.
//!
//! # Cost tracking (D-30)
//!
//! The runner wraps the user's `E: EventSink` in [`CostTrackerSink<E>`]
//! bound to `(sid, model_spec)` at per-task construction — observes
//! `AssistantMessage.usage` / `SessionFinished.usage` /
//! `MessageDelta.usage`, records into a shared [`CostTracker`], forwards
//! every event verbatim. Zero `AgentContext` mutation.
//!
//! # Engine integration (08-5-00 / BENCH-01 honesty)
//!
//! `run_task` consumes `helios_engine::SessionOutcome.final_verify` and
//! threads the verifier's `VerifyReport.signals` into
//! `TaskOutcome::{Passed,Failed}`. SWE-Bench Pro's
//! `FAIL_TO_PASS ∪ PASS_TO_PASS` scorer and τ-bench's `"tool:<name>"`
//! predicate both see real evidence — no more empty-signals mock (CONTEXT
//! D-01, D-02, D-03). `None` (the `--skip-verify` short-circuit) falls
//! back to `Passed { signals: vec![] }` and relies on the scorer's
//! required-signals check to reject if the task actually needed evidence.

use std::path::PathBuf;
use std::sync::Arc;

use helios_core::error::HeliosError;
use helios_core::id::{HlcStamp, SessionId};
use helios_core::model::ModelSpec;
use helios_core::session::{Session, state};
use helios_core::traits::{
    CancellationToken, Dispatcher, EventSink, HookEngine, MemoryPort, Model, Policy, Sandbox,
    Verifier,
};
use helios_engine::context::AgentContext;
use parking_lot::Mutex;
use rand::SeedableRng;
use rand::rngs::StdRng;

use crate::cost::{CostTracker, CostTrackerSink};
use crate::repro::Reproducibility;
use crate::scorecard::{AggregateScore, Scorecard};
use crate::session_scope::SessionScopedMemory;
use crate::suite::BenchmarkSuite;
use crate::task::{BenchmarkTask, TaskOutcome, TaskScore};
use crate::{EvalError, EvalResult};

/// Benchmark-harness runner. Owns eight template deps monomorphized at
/// construction; builds a per-task scoped [`AgentContext`] for every
/// [`Self::run_task`] invocation.
///
/// Consumers construct one runner per `helios eval` invocation — the
/// associated [`CostTracker`] + [`Reproducibility`] live on the runner so
/// all tasks in a run share the same cost-aggregation bucket and fingerprint
/// record.
pub struct EvalRunner<M, D, P, H, Mem, V, E, Sb>
where
    M: Model,
    D: Dispatcher,
    P: Policy,
    H: HookEngine,
    Mem: MemoryPort,
    V: Verifier,
    E: EventSink,
    Sb: Sandbox,
{
    model: Arc<M>,
    dispatcher: Arc<D>,
    policy: Arc<P>,
    hooks: Arc<H>,
    memory: Arc<Mem>,
    verifier: Arc<V>,
    sink: Arc<E>,
    sandbox: Arc<Sb>,
    cancel: CancellationToken,
    /// Shared per-run cost tracker. Each per-task [`CostTrackerSink`] holds
    /// an `Arc` clone.
    pub cost: Arc<CostTracker>,
    /// Captured reproducibility metadata — serialised into every scorecard.
    pub repro: Reproducibility,
    /// RNG owned by the runner so future task-selection / shuffle hooks can
    /// consume it. Not consumed today; `#[allow(dead_code)]` acceptable.
    #[allow(dead_code)]
    rng: Mutex<StdRng>,
    /// Target model spec — used for per-task `Session<Idle>` construction
    /// and for `CostTrackerSink`'s `(sid, spec)` binding.
    model_spec: ModelSpec,
    /// Per-task cwd root. Each task gets
    /// `workspace_root.join(format!("helios-eval-{sid}"))` + `create_dir_all`
    /// so `Bash`-tool edits don't cross-contaminate across eval tasks.
    workspace_root: PathBuf,
}

impl<M, D, P, H, Mem, V, E, Sb> EvalRunner<M, D, P, H, Mem, V, E, Sb>
where
    M: Model,
    D: Dispatcher,
    P: Policy,
    H: HookEngine,
    Mem: MemoryPort,
    V: Verifier,
    E: EventSink,
    Sb: Sandbox,
{
    /// Construct a runner from eight `Arc` template deps + a cancellation
    /// token + optional RNG seed + target [`ModelSpec`] + per-task
    /// `workspace_root`.
    ///
    /// The shared [`CostTracker`] is created here; every per-task sink
    /// shares the same `Arc`. [`Reproducibility::capture`] snapshots the
    /// build-time fingerprints.
    #[allow(clippy::too_many_arguments)]
    #[must_use]
    pub fn new(
        model: Arc<M>,
        dispatcher: Arc<D>,
        policy: Arc<P>,
        hooks: Arc<H>,
        memory: Arc<Mem>,
        verifier: Arc<V>,
        sink: Arc<E>,
        sandbox: Arc<Sb>,
        cancel: CancellationToken,
        seed: Option<u64>,
        model_spec: ModelSpec,
        workspace_root: PathBuf,
    ) -> Self {
        let repro = Reproducibility::capture(seed, model_spec.clone());
        let rng = Mutex::new(StdRng::seed_from_u64(repro.rng_seed));
        let cost = Arc::new(CostTracker::new(model_spec.clone()));
        Self {
            model,
            dispatcher,
            policy,
            hooks,
            memory,
            verifier,
            sink,
            sandbox,
            cancel,
            cost,
            repro,
            rng,
            model_spec,
            workspace_root,
        }
    }

    /// Expose the memory `Arc<Mem>` for in-crate consumers (e.g. the
    /// [`crate::replay`] module's [`MemoryPort::as_of`] read path).
    ///
    /// Kept `pub(crate)` to avoid leaking the runner's internal
    /// representation — the binary and the `replay` module are the only
    /// legitimate callers.
    #[must_use]
    pub(crate) fn memory_arc(&self) -> Arc<Mem> {
        self.memory.clone()
    }

    /// Build a per-task [`AgentContext`] whose `Mem` parameter is
    /// [`SessionScopedMemory<Mem>`] and whose `E` parameter is
    /// [`CostTrackerSink<E>`].
    ///
    /// The per-task context is **not** a clone of a template — the two
    /// AgentContext instantiations have different generic parameters so
    /// `Clone` is type-incompatible. Instead, we construct via
    /// [`AgentContext::new`] reusing the other six `Arc<_>` inputs the
    /// runner stored at construction time.
    #[must_use]
    pub fn build_task_context(
        &self,
        sid: SessionId,
    ) -> AgentContext<M, D, P, H, SessionScopedMemory<Mem>, V, CostTrackerSink<E>, Sb> {
        let scoped_mem = Arc::new(SessionScopedMemory::new(self.memory.clone(), sid));
        let scoped_sink = Arc::new(CostTrackerSink::new(
            self.cost.clone(),
            self.sink.clone(),
            sid,
            self.model_spec.clone(),
        ));
        AgentContext::new(
            self.model.clone(),
            self.dispatcher.clone(),
            self.policy.clone(),
            self.hooks.clone(),
            scoped_mem,
            self.verifier.clone(),
            scoped_sink,
            self.sandbox.clone(),
            self.cancel.clone(),
        )
    }

    /// Execute a single task. Allocates a fresh [`SessionId`], mints a
    /// per-task cwd, builds the scoped context, invokes
    /// [`helios_engine::run`], and collapses the outcome into a
    /// [`TaskScore`].
    ///
    /// # Errors
    ///
    /// - [`EvalError::Io`] — failed to create the per-task cwd.
    /// - [`EvalError::Engine`] — wrapped [`HeliosError`] from the engine
    ///   loop (stream timeout, max turns, cancellation, model / verifier
    ///   errors, memory / sandbox failures).
    pub async fn run_task<S: BenchmarkSuite>(
        &self,
        suite: &S,
        task: &BenchmarkTask,
    ) -> EvalResult<TaskScore> {
        let sid = SessionId::new();
        let ctx = self.build_task_context(sid);
        let start_hlc = now_hlc();

        // Per-task cwd — Phase 1 `Session<Idle>` backward-compat constructor is
        //   Session::<state::Idle>::new_solo(id, model, cwd)
        // (crates/helios-core/src/session.rs). Per-task subdir keeps
        // filesystem edits from crossing task boundaries.
        let cwd = self.workspace_root.join(format!("helios-eval-{sid}"));
        std::fs::create_dir_all(&cwd).map_err(EvalError::from)?;

        let prompt = task_prompt_of(task);
        let session = Session::<state::Idle>::new_solo(sid, self.model_spec.clone(), cwd);
        let outcome_engine = helios_engine::run(session, prompt, &ctx)
            .await
            .map_err(EvalError::from)?;

        let end_hlc = now_hlc();
        // 08-5-00 / BENCH-01 honesty (CONTEXT D-01..D-03): collapse the
        // engine's final `VerifyReport` into a `TaskOutcome`. `None` only
        // fires on `--skip-verify` or compaction-only short-circuits; in
        // that case we default to `Passed { signals: vec![] }` and rely
        // on the scorer's required-signals check to reject if the task
        // actually needed evidence.
        let outcome = match outcome_engine.final_verify {
            Some(report) if report.passed => TaskOutcome::Passed {
                signals: report.signals,
            },
            Some(report) => TaskOutcome::Failed {
                signals: report.signals,
                reason: format!(
                    "{failed} failed, {passed} passed",
                    failed = report.failed_count,
                    passed = report.passed_count
                ),
            },
            None => TaskOutcome::Passed { signals: vec![] }, // --skip-verify path per D-03
        };
        let passed = suite.score(task, &outcome).unwrap_or(false);
        let cost = self.cost.snapshot_for_session(sid);
        let contamination = suite.contamination_risk(task, &self.repro.model);
        Ok(TaskScore {
            task_id: task.id.clone(),
            sid,
            start_hlc,
            end_hlc,
            passed,
            cost,
            contamination,
            tb2_image_digest: None,
        })
    }

    /// Run every task in `tasks` sequentially, accumulating per-task rows
    /// into a [`Scorecard`]. Sequential ordering matches the EVAL-03
    /// isolation contract — parallel eval runs are out of scope until
    /// v0.2.0.
    ///
    /// # Errors
    ///
    /// Surfaces the first [`EvalError`] a per-task run produces. Later
    /// tasks do not execute (short-circuit on error).
    pub async fn run_suite<S: BenchmarkSuite>(
        &self,
        suite: &S,
        tasks: &[BenchmarkTask],
    ) -> EvalResult<Scorecard> {
        let mut per_task = Vec::with_capacity(tasks.len());
        for t in tasks {
            per_task.push(self.run_task(suite, t).await?);
        }
        let passed =
            u32::try_from(per_task.iter().filter(|t| t.passed).count()).unwrap_or(u32::MAX);
        let total = u32::try_from(per_task.len()).unwrap_or(u32::MAX);
        let pass_rate = if total == 0 {
            0.0
        } else {
            f64::from(passed) / f64::from(total)
        };
        Ok(Scorecard {
            suite: suite.id().to_owned(),
            reproducibility: self.repro.clone(),
            aggregate: AggregateScore {
                total,
                passed,
                pass_rate,
                cost: self.cost.snapshot_aggregate(),
            },
            per_task,
        })
    }
}

/// Type-alias for the concrete mock runner returned by
/// [`EvalRunner::with_mocks_for_bin`] — spelled out so the binary can
/// take ownership of it without naming every generic by hand.
pub type MockEvalRunner = EvalRunner<
    helios_engine::testing::MockModel,
    helios_engine::testing::MockDispatcher,
    helios_engine::testing::NoopPolicy,
    helios_engine::testing::NoopHookEngine,
    helios_engine::testing::NoopMemory,
    helios_engine::testing::MockVerifier,
    helios_engine::testing::NullSinkLocal,
    helios_engine::testing::MockSandbox,
>;

impl MockEvalRunner {
    /// Construct a [`MockEvalRunner`] wired to `helios-engine::testing`
    /// mock harness components. Used by the `helios-eval-bin` thin binary
    /// to prove the CLI plumbing end-to-end; Phase 8 swaps in real provider
    /// + sandbox wiring.
    ///
    /// Not gated behind a feature flag — `helios-eval` is a benchmark crate
    /// and the binary lives in the same Cargo package as the lib, so a
    /// plain `pub` visibility is acceptable and avoids a feature-flag
    /// matrix. The name signals "for the thin binary" so integrators do
    /// not mistake it for a production entry point.
    #[must_use]
    pub fn with_mocks_for_bin(
        model_spec: ModelSpec,
        seed: Option<u64>,
        workspace_root: PathBuf,
    ) -> Self {
        use helios_engine::testing::{
            MockDispatcher, MockDispatcherConfig, MockModel, MockSandbox, MockVerifier,
            NoopHookEngine, NoopMemory, NoopPolicy, NullSinkLocal,
        };
        Self::new(
            Arc::new(MockModel::end_turn_immediately()),
            Arc::new(MockDispatcher::new(MockDispatcherConfig::default())),
            Arc::new(NoopPolicy),
            Arc::new(NoopHookEngine),
            Arc::new(NoopMemory),
            Arc::new(MockVerifier::always_pass()),
            Arc::new(NullSinkLocal),
            Arc::new(MockSandbox::noop()),
            CancellationToken::new(),
            seed,
            model_spec,
            workspace_root,
        )
    }
}

/// Type-alias for a runner that wires a **live model** (`Arc<dyn Model>`)
/// but keeps all other slots as mock/noop. Used by Phase 9b to thread a
/// real `OpenRouterModel` through the eval loop while deferring real
/// dispatcher / verifier / sandbox wiring to Phase 9c+.
///
/// # Honest-measurement caveat
///
/// `MockVerifier::always_pass()` means every task will report `passed = true`
/// regardless of model output. The resulting scorecard pass-rate is a
/// **loop-wiring smoke signal only** — not a real benchmark measurement.
/// Do not compare against the ≥50 % ship-gate.
pub type LiveModelMockStackEvalRunner = EvalRunner<
    Arc<dyn helios_core::traits::Model>,
    helios_engine::testing::MockDispatcher,
    helios_engine::testing::NoopPolicy,
    helios_engine::testing::NoopHookEngine,
    helios_engine::testing::NoopMemory,
    helios_engine::testing::MockVerifier,
    helios_engine::testing::NullSinkLocal,
    helios_engine::testing::MockSandbox,
>;

impl LiveModelMockStackEvalRunner {
    /// Construct a [`LiveModelMockStackEvalRunner`] with a live `model` in the
    /// `M` slot and all other 7 deps wired to `helios-engine::testing` mocks.
    ///
    /// `model_spec` is the canonical spec stored in the runner and used to
    /// build per-task `Session<Idle>` — must match `model.spec()`.
    #[must_use]
    pub fn with_live_model_mock_stack(
        model: Arc<dyn helios_core::traits::Model>,
        model_spec: ModelSpec,
        seed: Option<u64>,
        workspace_root: PathBuf,
    ) -> Self {
        use helios_engine::testing::{
            MockDispatcher, MockDispatcherConfig, MockSandbox, MockVerifier, NoopHookEngine,
            NoopMemory, NoopPolicy, NullSinkLocal,
        };
        // `EvalRunner::new` takes `Arc<M>` where `M = Arc<dyn Model>`, so
        // the field type is `Arc<Arc<dyn Model>>`. The blanket
        // `impl<M: Model + ?Sized> Model for Arc<M>` in helios-core makes
        // `Arc<Arc<dyn Model>>` implement `Model` — the double-wrap is sound.
        Self::new(
            Arc::new(model),
            Arc::new(MockDispatcher::new(MockDispatcherConfig::default())),
            Arc::new(NoopPolicy),
            Arc::new(NoopHookEngine),
            Arc::new(NoopMemory),
            Arc::new(MockVerifier::always_pass()),
            Arc::new(NullSinkLocal),
            Arc::new(MockSandbox::noop()),
            CancellationToken::new(),
            seed,
            model_spec,
            workspace_root,
        )
    }
}

/// Current wall-clock as an [`HlcStamp`] with `counter = node_id = 0`.
/// Used for task start/end markers in scorecards. Not a full HLC — the
/// loop itself produces real HLCs via Lunaris; this stamp is just a
/// monotonic wall marker.
fn now_hlc() -> HlcStamp {
    use std::time::{SystemTime, UNIX_EPOCH};
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0);
    HlcStamp::from_parts(ms, 0, 0)
}

/// Serialise `task.input` as the prompt. Suites today pack their prompt
/// into the `input` JSON; a v0.2.0 refactor may add an explicit
/// `task.prompt` field on [`BenchmarkTask`].
fn task_prompt_of(task: &BenchmarkTask) -> String {
    serde_json::to_string(&task.input).unwrap_or_else(|_| task.id.clone())
}

// Silence unused-import warnings in configurations where these types
// appear only inside trait-bound impl blocks.
#[allow(dead_code)]
fn _type_assertions() {
    let _: fn(HeliosError) -> EvalError = EvalError::from;
}
