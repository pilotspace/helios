//! Integration tests for `AgentContext` construction.
//!
//! RED phase (plan 05-00 Task 1): these tests reference `AgentContext` and
//! `Mode` before they exist — compilation MUST fail initially. The Task 2 GREEN
//! step introduces the types; Task 3 finishes the wiring.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use futures::stream::{self, BoxStream};

use helios_core::error::HeliosResult;
use helios_core::event::{AgentEvent, StreamEvent};
use helios_core::hook::{HookEnvelope, HookEvent, HookOutcome};
use helios_core::id::{HlcStamp, SessionId};
use helios_core::id::{PlanNodeId, VerifyReportId};
use helios_core::memory::{CompactionReport, Episode, Lsn, RecallQuery, RetrievedEpisode};
use helios_core::model::{ModelRequest, ModelSpec, Pricing, Provider};
use helios_core::permission::Decision;
use helios_core::plan::PlanStep;
use helios_core::tool::{SessionSnapshot, ToolCall, ToolCtx, ToolEvent, ToolSchema};
use helios_core::traits::{
    ApprovalPrompt, ApprovalResponse, CancellationToken, Dispatcher, EventSink, HookEngine,
    MemoryPort, Model, Policy, Sandbox, SandboxCommand, SandboxEvent, SandboxLimits,
    ScratchpadPort, SnapshotHandle, Verifier,
};
use helios_core::verify::{VerifyArtifacts, VerifyOutcome, VerifyReport};

use helios_engine::{AgentContext, Mode};

struct NoopModel;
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

struct NoopDispatcher;
#[async_trait]
impl Dispatcher for NoopDispatcher {
    async fn dispatch(
        &self,
        _call: ToolCall,
        _ctx: ToolCtx,
    ) -> HeliosResult<BoxStream<'static, ToolEvent>> {
        Ok(Box::pin(stream::empty()))
    }
    fn schemas(&self) -> Vec<ToolSchema> {
        Vec::new()
    }
    fn has_tool(&self, _name: &str) -> bool {
        false
    }
}

struct NoopPolicy;
#[async_trait]
impl Policy for NoopPolicy {
    async fn evaluate(
        &self,
        _call: &ToolCall,
        _session_snapshot: &SessionSnapshot,
        _hook_outcomes: &[HookOutcome],
    ) -> HeliosResult<Decision> {
        Ok(Decision::Allow)
    }
}

struct NoopHookEngine;
#[async_trait]
impl HookEngine for NoopHookEngine {
    async fn fire(
        &self,
        _event: HookEvent,
        _envelope: HookEnvelope,
    ) -> HeliosResult<Vec<HookOutcome>> {
        Ok(Vec::new())
    }
}

struct NoopScratchpad;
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
    async fn grep(
        &self,
        _pattern: &str,
        _k: usize,
    ) -> HeliosResult<Vec<helios_core::memory::ScratchpadHit>> {
        Ok(Vec::new())
    }
    async fn ls(&self, _prefix: Option<&str>) -> HeliosResult<Vec<String>> {
        Ok(Vec::new())
    }
}

struct NoopMemory;
#[allow(deprecated)]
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
    fn bridge_conversation_id(
        &self,
        _sid: SessionId,
    ) -> helios_core::id::ConversationId {
        helios_core::id::ConversationId::new_single_session()
    }
    async fn recall(&self, _q: RecallQuery) -> HeliosResult<Vec<Episode>> {
        Ok(Vec::new())
    }
}

struct NoopVerifier;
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

struct NoopSink;
#[async_trait]
impl EventSink for NoopSink {
    async fn emit(&self, _ev: AgentEvent) {}
    async fn ask_user(&self, _prompt: ApprovalPrompt<'_>) -> ApprovalResponse {
        ApprovalResponse::Deny
    }
}

struct NoopSandbox;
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

type TestCtx = AgentContext<
    NoopModel,
    NoopDispatcher,
    NoopPolicy,
    NoopHookEngine,
    NoopMemory,
    NoopVerifier,
    NoopSink,
    NoopSandbox,
>;

fn build() -> TestCtx {
    AgentContext::new(
        Arc::new(NoopModel),
        Arc::new(NoopDispatcher),
        Arc::new(NoopPolicy),
        Arc::new(NoopHookEngine),
        Arc::new(NoopMemory),
        Arc::new(NoopVerifier),
        Arc::new(NoopSink),
        Arc::new(NoopSandbox),
        CancellationToken::new(),
    )
}

#[test]
fn test_agent_context_construct() {
    let ctx = build();
    assert_eq!(Arc::strong_count(&ctx.model), 1);
    assert_eq!(Arc::strong_count(&ctx.dispatcher), 1);
    assert_eq!(Arc::strong_count(&ctx.policy), 1);
    assert_eq!(Arc::strong_count(&ctx.hooks), 1);
    assert_eq!(Arc::strong_count(&ctx.memory), 1);
    assert_eq!(Arc::strong_count(&ctx.verifier), 1);
    assert_eq!(Arc::strong_count(&ctx.sink), 1);
    assert_eq!(Arc::strong_count(&ctx.sandbox), 1);
    assert!(!ctx.cancel.is_cancelled());
}

#[test]
fn test_agent_context_defaults() {
    let ctx = build();
    assert_eq!(ctx.watchdog_duration, Duration::from_secs(45));
    assert!((ctx.compact_threshold - 0.80_f32).abs() < f32::EPSILON);
    assert_eq!(ctx.max_turns, 50);
    assert_eq!(ctx.permission_mode, Mode::Default);
}

#[test]
fn test_agent_context_send_sync() {
    fn assert_send_sync<T: Send + Sync + 'static>() {}
    assert_send_sync::<TestCtx>();
}
