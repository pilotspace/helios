//! Engine-internal test doubles — `Noop*` traits + a configurable
//! `MockDispatcher` for parallel-dispatch tests.
//!
//! These test doubles are minimal impls of every trait in
//! `helios_core::traits` — the ten dependencies `AgentContext` monomorphizes.
//! A production crate wiring would never use them.
//!
//! Future waves may relocate these behind `#[cfg(feature = "testing")]` once
//! the engine has non-test consumers — v1 single-binary shape doesn't need it.

#![allow(clippy::missing_errors_doc)]

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;

use async_trait::async_trait;
use futures::stream::{self, BoxStream, StreamExt};
use serde_json::Value;

use helios_core::error::HeliosResult;
use helios_core::event::{AgentEvent, StreamEvent};
use helios_core::hook::{HookEnvelope, HookEvent, HookOutcome};
use helios_core::id::{HlcStamp, PlanNodeId, SessionId, VerifyReportId};
use helios_core::memory::{
    CompactionReport, Episode, Lsn, RecallQuery, RetrievedEpisode, ScratchpadHit,
};
use helios_core::model::{ModelRequest, ModelSpec, Pricing, Provider};
use helios_core::permission::Decision;
use helios_core::plan::PlanStep;
use helios_core::tool::{SessionSnapshot, ToolCall, ToolCtx, ToolEvent, ToolResult, ToolSchema};
use helios_core::traits::{
    ApprovalPrompt, ApprovalResponse, CancellationToken, Dispatcher, EventSink, HookEngine,
    MemoryPort, Model, Policy, Sandbox, SandboxCommand, SandboxEvent, SandboxLimits,
    ScratchpadPort, SnapshotHandle, Verifier,
};
use helios_core::verify::{VerifyArtifacts, VerifyOutcome, VerifyReport};

// --- Noop model -----------------------------------------------------------

/// Zero-output `Model` — empty stream, zero pricing.
pub struct NoopModel;
#[async_trait]
impl Model for NoopModel {
    async fn stream(
        &self,
        _req: ModelRequest,
        _cancel: CancellationToken,
    ) -> HeliosResult<BoxStream<'static, StreamEvent>> {
        Ok(Box::pin(stream::empty()))
    }
    fn context_window(&self) -> u32 {
        200_000
    }
    fn pricing(&self) -> Pricing {
        Pricing::Single {
            prompt_per_million: 0.0,
            completion_per_million: 0.0,
            cache_write_per_million: None,
            cache_read_per_million: None,
        }
    }
    fn spec(&self) -> &ModelSpec {
        static SPEC: std::sync::OnceLock<ModelSpec> = std::sync::OnceLock::new();
        SPEC.get_or_init(|| ModelSpec::Single {
            provider: Provider::Anthropic,
            name: "noop".into(),
            version: None,
        })
    }
}

// --- Noop policy ----------------------------------------------------------

/// Policy that always returns [`Decision::Allow`].
pub struct NoopPolicy;
#[async_trait]
impl Policy for NoopPolicy {
    async fn evaluate(
        &self,
        _call: &ToolCall,
        _snapshot: &SessionSnapshot,
        _outcomes: &[HookOutcome],
    ) -> HeliosResult<Decision> {
        Ok(Decision::Allow)
    }
}

// --- Noop hook engine -----------------------------------------------------

/// Hook engine that emits no outcomes — the 05-04 `CommandHookEngine` is the
/// production impl. Used in 05-02 tests to verify call-site plumbing.
pub struct NoopHookEngine;
#[async_trait]
impl HookEngine for NoopHookEngine {
    async fn fire(&self, _event: HookEvent, _env: HookEnvelope) -> HeliosResult<Vec<HookOutcome>> {
        Ok(Vec::new())
    }
}

// --- Noop scratchpad + memory --------------------------------------------

/// Empty scratchpad — reads/greps/lists return empty; writes/edits roundtrip
/// via default [`Lsn`].
pub struct NoopScratchpad;
#[async_trait]
impl ScratchpadPort for NoopScratchpad {
    async fn read(&self, _path: &str) -> HeliosResult<Option<String>> {
        Ok(None)
    }
    async fn write(&self, _path: &str, _content: &str) -> HeliosResult<Lsn> {
        Ok(Lsn::default())
    }
    async fn edit(
        &self,
        _path: &str,
        _old: &str,
        _new: &str,
        _replace_all: bool,
    ) -> HeliosResult<Lsn> {
        Ok(Lsn::default())
    }
    async fn grep(&self, _pattern: &str, _k: usize) -> HeliosResult<Vec<ScratchpadHit>> {
        Ok(Vec::new())
    }
    async fn ls(&self, _prefix: Option<&str>) -> HeliosResult<Vec<String>> {
        Ok(Vec::new())
    }
}

/// Empty [`MemoryPort`] — every method returns defaults.
pub struct NoopMemory;
#[async_trait]
impl MemoryPort for NoopMemory {
    async fn project_by_conversation(
        &self,
        _sid: SessionId,
        _cid: helios_core::id::ConversationId,
        _event: &AgentEvent,
    ) -> HeliosResult<Lsn> {
        Ok(Lsn::default())
    }
    async fn build_context_by_conversation(
        &self,
        _sid: SessionId,
        _cid: helios_core::id::ConversationId,
        _budget: u32,
    ) -> HeliosResult<Vec<RetrievedEpisode>> {
        Ok(Vec::new())
    }
    async fn compact_by_conversation(
        &self,
        _cid: helios_core::id::ConversationId,
    ) -> HeliosResult<CompactionReport> {
        Ok(CompactionReport::default())
    }
    async fn as_of_by_conversation(
        &self,
        _cid: helios_core::id::ConversationId,
        _hlc: HlcStamp,
    ) -> HeliosResult<Vec<Episode>> {
        Ok(Vec::new())
    }
    fn scratchpad_by_conversation(
        &self,
        _cid: helios_core::id::ConversationId,
    ) -> Arc<dyn ScratchpadPort> {
        Arc::new(NoopScratchpad)
    }
    async fn recall_by_conversation(
        &self,
        _cid: helios_core::id::ConversationId,
        _q: RecallQuery,
    ) -> HeliosResult<Vec<Episode>> {
        Ok(Vec::new())
    }
    async fn wait_for_compaction_by_conversation(
        &self,
        _cid: helios_core::id::ConversationId,
        _lsn: Lsn,
    ) -> HeliosResult<()> {
        Ok(())
    }
    async fn recall(&self, _q: RecallQuery) -> HeliosResult<Vec<Episode>> {
        Ok(Vec::new())
    }
}

// --- Noop verifier --------------------------------------------------------

/// Verifier that reports [`VerifyOutcome::Pass`] with zero metrics.
pub struct NoopVerifier;
#[async_trait]
impl Verifier for NoopVerifier {
    async fn verify(
        &self,
        _step: &PlanStep,
        _artifacts: &VerifyArtifacts,
    ) -> HeliosResult<VerifyOutcome> {
        Ok(VerifyOutcome::Pass(VerifyReport {
            id: VerifyReportId::new(),
            step_id: PlanNodeId::new(),
            passed: true,
            passed_count: 0,
            failed_count: 0,
            skipped_count: 0,
            failure_excerpts: Vec::new(),
            duration_ms: 0,
            hlc: HlcStamp::from_parts(0, 0, 0),
            signals: Vec::new(),
        }))
    }
}

// --- Null sink ------------------------------------------------------------

/// Engine-local null sink — used by subagents (D-20) and tests.
///
/// Named `NullSinkLocal` to avoid collision with any future Phase 7 `NullSink`
/// in `helios-cli`; this one lives inside `helios-engine` so tests need no
/// extra deps.
pub struct NullSinkLocal;
#[async_trait]
impl EventSink for NullSinkLocal {
    async fn emit(&self, _ev: AgentEvent) {}
    async fn ask_user(&self, _prompt: ApprovalPrompt<'_>) -> ApprovalResponse {
        ApprovalResponse::Deny
    }
}

/// Recording [`EventSink`] that appends every emitted [`AgentEvent`] to an
/// `Arc<Mutex<Vec<AgentEvent>>>` for assertion in tests (T11).
pub struct RecordingSink {
    /// Accumulated events in emission order.
    pub events: Arc<Mutex<Vec<AgentEvent>>>,
}

impl RecordingSink {
    /// Construct a new recording sink with an empty buffer.
    #[must_use]
    pub fn new() -> Self {
        Self {
            events: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Snapshot the accumulated events (clones the inner vec).
    ///
    /// # Panics
    ///
    /// Panics if the inner mutex is poisoned.
    #[must_use]
    pub fn snapshot(&self) -> Vec<AgentEvent> {
        self.events
            .lock()
            .expect("RecordingSink mutex poisoned")
            .clone()
    }
}

impl Default for RecordingSink {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl EventSink for RecordingSink {
    async fn emit(&self, ev: AgentEvent) {
        self.events
            .lock()
            .expect("RecordingSink mutex poisoned")
            .push(ev);
    }

    async fn ask_user(&self, _prompt: ApprovalPrompt<'_>) -> ApprovalResponse {
        ApprovalResponse::Deny
    }
}

// --- Mock model -----------------------------------------------------------

/// Scripted `Model` for end-to-end engine tests (plan 05-06).
///
/// Accepts a closure that produces the sequence of [`StreamEvent`]s for each
/// call to [`Model::stream`]. Each invocation yields the sequence produced by
/// the closure (stateful — capturing an `Arc<Mutex<_>>` inside the closure
/// lets a test script multi-turn scenarios).
pub struct MockModel {
    script: Arc<dyn Fn() -> Vec<StreamEvent> + Send + Sync + 'static>,
}

impl MockModel {
    /// Construct from an arbitrary closure. Each `stream` call invokes it once.
    #[must_use]
    pub fn from_script<F>(f: F) -> Self
    where
        F: Fn() -> Vec<StreamEvent> + Send + Sync + 'static,
    {
        Self {
            script: Arc::new(f),
        }
    }

    /// Shortcut: a single `MessageStop` with no tool use — model immediately ends.
    /// Used by `loop_overhead` bench (05-06b).
    #[must_use]
    pub fn end_turn_immediately() -> Self {
        Self::from_script(|| {
            vec![
                StreamEvent::MessageDelta {
                    stop_reason: Some(helios_core::model::StopReason::EndTurn),
                    usage: None,
                },
                StreamEvent::MessageStop,
            ]
        })
    }
}

#[async_trait]
impl Model for MockModel {
    async fn stream(
        &self,
        _req: ModelRequest,
        _cancel: CancellationToken,
    ) -> HeliosResult<BoxStream<'static, StreamEvent>> {
        let events = (self.script)();
        Ok(stream::iter(events).boxed())
    }
    fn context_window(&self) -> u32 {
        200_000
    }
    fn pricing(&self) -> Pricing {
        Pricing::Single {
            prompt_per_million: 0.0,
            completion_per_million: 0.0,
            cache_write_per_million: None,
            cache_read_per_million: None,
        }
    }
    fn spec(&self) -> &ModelSpec {
        static SPEC: std::sync::OnceLock<ModelSpec> = std::sync::OnceLock::new();
        SPEC.get_or_init(|| ModelSpec::Single {
            provider: Provider::Mock,
            name: "mock".into(),
            version: None,
        })
    }
}

// --- Mock verifier --------------------------------------------------------

/// Scripted `Verifier` — cycles through a pre-set sequence of `VerifyOutcome`s.
///
/// When the script is exhausted, subsequent calls reuse the last element
/// (sticky). This matches the Reflect-phase branching needs of
/// `test_verify_failure_triggers_reflect` (Fail then Pass on the next turn).
pub struct MockVerifier {
    outcomes: Arc<Mutex<std::collections::VecDeque<VerifyOutcome>>>,
    default: VerifyOutcome,
}

impl MockVerifier {
    /// Construct from an ordered list of outcomes.
    #[must_use]
    pub fn scripted(outcomes: Vec<VerifyOutcome>) -> Self {
        let default = outcomes
            .last()
            .cloned()
            .unwrap_or_else(|| VerifyOutcome::Pass(sample_pass_report()));
        Self {
            outcomes: Arc::new(Mutex::new(outcomes.into())),
            default,
        }
    }

    /// Always returns `Pass` — used by the bench harness.
    ///
    /// Emits the sentinel signal `mock:always_pass` (per 08-5 CONTEXT D-05)
    /// so tests that accidentally leave signals empty are caught by the
    /// regression gate rather than silently pass.
    #[must_use]
    pub fn always_pass() -> Self {
        Self::scripted(vec![VerifyOutcome::Pass(sample_pass_report())])
    }

    /// Always returns `Fail` — companion to [`MockVerifier::always_pass`].
    ///
    /// Emits the sentinel signal `mock:always_fail` so `TaskOutcome::Failed`
    /// callers see a non-empty signals vector.
    #[must_use]
    pub fn always_fail() -> Self {
        Self::scripted(vec![VerifyOutcome::Fail(sample_fail_report())])
    }

    /// Construct a [`MockVerifier`] that yields a single `Pass` whose
    /// `VerifyReport.signals` equals the supplied vector. Used by
    /// 08-5-00 regression tests to pin the runner→scorer wiring.
    #[must_use]
    pub fn with_signals(signals: Vec<String>) -> Self {
        let mut report = sample_pass_report();
        report.signals = signals;
        Self::scripted(vec![VerifyOutcome::Pass(report)])
    }
}

fn sample_pass_report() -> VerifyReport {
    VerifyReport {
        id: VerifyReportId::new(),
        step_id: PlanNodeId::new(),
        passed: true,
        passed_count: 0,
        failed_count: 0,
        skipped_count: 0,
        failure_excerpts: Vec::new(),
        duration_ms: 0,
        hlc: HlcStamp::from_parts(0, 0, 0),
        signals: vec!["mock:always_pass".to_string()],
    }
}

fn sample_fail_report() -> VerifyReport {
    VerifyReport {
        id: VerifyReportId::new(),
        step_id: PlanNodeId::new(),
        passed: false,
        passed_count: 0,
        failed_count: 1,
        skipped_count: 0,
        failure_excerpts: Vec::new(),
        duration_ms: 0,
        hlc: HlcStamp::from_parts(0, 0, 0),
        signals: vec!["mock:always_fail".to_string()],
    }
}

#[async_trait]
impl Verifier for MockVerifier {
    async fn verify(
        &self,
        _step: &PlanStep,
        _artifacts: &VerifyArtifacts,
    ) -> HeliosResult<VerifyOutcome> {
        let next = match self.outcomes.lock() {
            Ok(mut q) => q.pop_front(),
            Err(_) => None,
        };
        Ok(next.unwrap_or_else(|| self.default.clone()))
    }
}

// --- Mock sandbox ---------------------------------------------------------

/// Minimal `Sandbox` that accepts every command and emits an empty event
/// stream. Distinct from [`NoopSandbox`] only in that it records every
/// `exec` call in a log so tests can assert "sandbox was invoked".
pub struct MockSandbox {
    exec_log: Arc<Mutex<Vec<String>>>,
}

impl Default for MockSandbox {
    fn default() -> Self {
        Self {
            exec_log: Arc::new(Mutex::new(Vec::new())),
        }
    }
}

impl MockSandbox {
    /// Convenience constructor matching the bench harness naming.
    #[must_use]
    pub fn noop() -> Self {
        Self::default()
    }

    /// Snapshot of the log of exec argv-head calls.
    #[must_use]
    pub fn exec_log(&self) -> Vec<String> {
        self.exec_log.lock().map(|g| g.clone()).unwrap_or_default()
    }
}

#[async_trait]
impl Sandbox for MockSandbox {
    async fn exec(
        &self,
        cmd: SandboxCommand,
        _limits: SandboxLimits,
    ) -> HeliosResult<BoxStream<'static, SandboxEvent>> {
        if let Ok(mut log) = self.exec_log.lock() {
            log.push(cmd.cmd.clone());
        }
        Ok(Box::pin(stream::empty()))
    }
    async fn snapshot(&self) -> HeliosResult<SnapshotHandle> {
        Ok(SnapshotHandle("mock".into()))
    }
    async fn restore(&self, _h: &SnapshotHandle) -> HeliosResult<()> {
        Ok(())
    }
}

// --- Noop sandbox ---------------------------------------------------------

/// Sandbox that never actually runs anything — returns an empty event stream.
pub struct NoopSandbox;
#[async_trait]
impl Sandbox for NoopSandbox {
    async fn exec(
        &self,
        _cmd: SandboxCommand,
        _limits: SandboxLimits,
    ) -> HeliosResult<BoxStream<'static, SandboxEvent>> {
        Ok(Box::pin(stream::empty()))
    }
    async fn snapshot(&self) -> HeliosResult<SnapshotHandle> {
        Ok(SnapshotHandle("noop".into()))
    }
    async fn restore(&self, _h: &SnapshotHandle) -> HeliosResult<()> {
        Ok(())
    }
}

// --- Mock dispatcher ------------------------------------------------------

/// Per-call concurrency-safe predicate — `fn(&str) -> bool` keyed by tool name.
type ConcurrencyFn = Arc<dyn Fn(&str) -> bool + Send + Sync + 'static>;

/// Scripted configuration for [`MockDispatcher`].
#[derive(Clone)]
pub struct MockDispatcherConfig {
    /// Artificial delay before the tool's `Finished` event is yielded.
    pub delay: Duration,
    /// Number of intermediate events yielded before `Finished` (so the
    /// per-event cancellation check in `dispatch_one` has work to do).
    pub events_before_finish: usize,
    /// Per-call concurrency-safe predicate. Default returns `false`.
    pub concurrency_safe: ConcurrencyFn,
    /// Log of every call the dispatcher saw (used by tests that verify
    /// dispatcher was actually invoked).
    pub call_log: Arc<Mutex<Vec<String>>>,
}

impl Default for MockDispatcherConfig {
    fn default() -> Self {
        Self {
            delay: Duration::from_millis(0),
            events_before_finish: 0,
            concurrency_safe: Arc::new(|_| false),
            call_log: Arc::new(Mutex::new(Vec::new())),
        }
    }
}

impl MockDispatcherConfig {
    /// Builder: set the total delay before `Finished`.
    #[must_use]
    pub fn with_delay(mut self, d: Duration) -> Self {
        self.delay = d;
        self
    }

    /// Builder: emit `n` intermediate `ToolEvent::Progress` events before
    /// `Finished`. Required by `test_cancel_mid_stream` — the per-event cancel
    /// check runs between events, so at least one intermediate event must
    /// arrive for cooperative cancellation to land mid-stream.
    #[must_use]
    pub fn with_events_before_finish(mut self, n: usize) -> Self {
        self.events_before_finish = n;
        self
    }

    /// Builder: mark all calls as concurrency-safe.
    #[must_use]
    pub fn with_concurrency_safe(mut self, safe: bool) -> Self {
        self.concurrency_safe = Arc::new(move |_| safe);
        self
    }

    /// Builder: per-name concurrency-safe predicate.
    #[must_use]
    pub fn with_concurrency_safe_for<F>(mut self, f: F) -> Self
    where
        F: Fn(&str) -> bool + Send + Sync + 'static,
    {
        self.concurrency_safe = Arc::new(f);
        self
    }
}

/// Scripted `Dispatcher` for engine tests. Yields `Started` then optional
/// `Progress` × N (spaced across `delay / (N+1)`) then `Finished`.
pub struct MockDispatcher {
    cfg: MockDispatcherConfig,
}

impl MockDispatcher {
    /// Construct from a [`MockDispatcherConfig`].
    #[must_use]
    pub fn new(cfg: MockDispatcherConfig) -> Self {
        Self { cfg }
    }
}

#[async_trait]
impl Dispatcher for MockDispatcher {
    async fn dispatch(
        &self,
        call: ToolCall,
        _ctx: ToolCtx,
    ) -> HeliosResult<BoxStream<'static, ToolEvent>> {
        // Recover from a poisoned lock — `MockDispatcher` is test-only; a
        // panicked peer test must not kill the whole runner.
        if let Ok(mut log) = self.cfg.call_log.lock() {
            log.push(call.name.clone());
        }
        let call_id = call.id;
        let delay = self.cfg.delay;
        let n = self.cfg.events_before_finish;
        let step = if n == 0 {
            delay
        } else {
            delay / u32::try_from(n + 1).unwrap_or(1)
        };
        let name = call.name.clone();

        let s = async_stream::stream! {
            yield ToolEvent::Started { call_id };
            for i in 0..n {
                tokio::time::sleep(step).await;
                yield ToolEvent::Progress {
                    call_id,
                    message: format!("step {i}"),
                };
            }
            tokio::time::sleep(step).await;
            yield ToolEvent::Finished {
                call_id,
                result: ToolResult {
                    call_id,
                    is_error: false,
                    output: serde_json::json!({ "ok": true, "name": name }),
                },
            };
        };
        Ok(s.boxed())
    }

    fn schemas(&self) -> Vec<ToolSchema> {
        Vec::new()
    }

    fn has_tool(&self, _name: &str) -> bool {
        true
    }

    fn is_concurrency_safe(&self, name: &str, _input: &Value) -> bool {
        (self.cfg.concurrency_safe)(name)
    }
}

// --- Ergonomic helper: build a production-ish ToolCtx from SessionSnapshot

/// Construct a [`ToolCtx`] threading `scratchpad`/`sandbox`/`sink`/`cancel`
/// through without leaking helios-engine internals. Used by `dispatch_one`.
#[must_use]
#[doc(hidden)]
pub fn build_tool_ctx(
    snapshot: SessionSnapshot,
    cancel: CancellationToken,
    scratchpad: Option<Arc<dyn ScratchpadPort>>,
    sandbox: Option<Arc<dyn Sandbox>>,
    sink: Option<Arc<dyn EventSink>>,
) -> ToolCtx {
    let cwd: PathBuf = snapshot.cwd.clone();
    ToolCtx {
        session: snapshot,
        cancel,
        cwd,
        scratchpad,
        sandbox,
        sink,
        call_id: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn mock_dispatcher_yields_started_then_finished() {
        let d = MockDispatcher::new(MockDispatcherConfig::default());
        let ctx = ToolCtx::for_test(
            SessionSnapshot {
                id: SessionId::new(),
                cwd: PathBuf::from("/tmp"),
                permission_mode: helios_core::permission::PermissionMode::Default,
                depth: 0,
            },
            CancellationToken::new(),
        );
        let call = ToolCall {
            id: helios_core::id::ToolCallId::new(),
            name: "x".into(),
            input: serde_json::json!({}),
        };
        let mut s = d.dispatch(call, ctx).await.expect("dispatch");
        let first = s.next().await.expect("started");
        assert!(matches!(first, ToolEvent::Started { .. }));
        let last = s.next().await.expect("finished");
        assert!(matches!(last, ToolEvent::Finished { .. }));
        assert!(s.next().await.is_none());
    }

    #[test]
    fn mock_dispatcher_config_concurrency_predicate() {
        let cfg = MockDispatcherConfig::default().with_concurrency_safe_for(|n| n == "safe");
        let d = MockDispatcher::new(cfg);
        assert!(d.is_concurrency_safe("safe", &Value::Null));
        assert!(!d.is_concurrency_safe("unsafe", &Value::Null));
    }
}
