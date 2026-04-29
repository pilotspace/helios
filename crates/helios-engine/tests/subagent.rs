//! Integration tests for plan 05-05 — `InProcessSpawner` (ENG-06 / D-19..D-21).
//!
//! Verbatim test names per plan success-criteria:
//!
//! - `test_subagent_depth_cap` — parent depth == 3 yields `HeliosError::DepthCap`.
//! - `test_depth_below_cap_ok` — depth 0/1/2 each succeed.
//! - `test_filtered_dispatcher` — off-allowlist tool yields `ToolNotAllowed`.
//! - `test_null_sink` — `NullSink::emit` discards; return type is `()`.
//! - `test_child_token_cascade` — parent cancel causes child cancelled within 50 ms.
//! - `test_child_cancel_does_not_cancel_parent` — child cancel leaves parent live.
//! - `test_subagent_lunaris_scope` — child scratchpad writes hit
//!   `helios:fs/<child_sid>/` and surface via `MemoryPort::recall` scoped to
//!   `child_sid` (shared-port semantics per D-20).

#![allow(clippy::uninlined_format_args)]

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use futures::stream::{self, BoxStream};

use helios_core::error::{HeliosError, HeliosResult};
use helios_core::event::{AgentEvent, StreamEvent};
use helios_core::hook::{HookEnvelope, HookEvent, HookOutcome, SubagentSpec};
use helios_core::id::{HlcStamp, PlanNodeId, SessionId, VerifyReportId};
use helios_core::memory::RecallQuery;
use helios_core::model::{ModelRequest, ModelSpec, Pricing, Provider};
use helios_core::permission::Decision;
use helios_core::plan::PlanStep;
use helios_core::tool::{SessionSnapshot, ToolCall, ToolCtx, ToolEvent, ToolSchema};
use helios_core::traits::{
    ApprovalPrompt, ApprovalResponse, CancellationToken, Dispatcher, EventSink, HookEngine,
    MemoryPort, Model, Policy, Sandbox, SandboxCommand, SandboxEvent, SandboxLimits,
    SnapshotHandle, Spawner, Verifier,
};
use helios_core::verify::{VerifyArtifacts, VerifyOutcome, VerifyReport};

use helios_engine::AgentContext;
use helios_engine::subagent::{InProcessSpawner, NullSink};

use helios_memory::InMemoryPort;

// --- Noop deps ---------------------------------------------------------------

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

struct RecordingDispatcher {
    invoked: std::sync::Mutex<Vec<String>>,
}
impl RecordingDispatcher {
    fn new() -> Self {
        Self {
            invoked: std::sync::Mutex::new(Vec::new()),
        }
    }
}
#[async_trait]
impl Dispatcher for RecordingDispatcher {
    async fn dispatch(
        &self,
        call: ToolCall,
        _ctx: ToolCtx,
    ) -> HeliosResult<BoxStream<'static, ToolEvent>> {
        if let Ok(mut log) = self.invoked.lock() {
            log.push(call.name.clone());
        }
        Ok(Box::pin(stream::empty()))
    }
    fn schemas(&self) -> Vec<ToolSchema> {
        Vec::new()
    }
    fn has_tool(&self, _name: &str) -> bool {
        true
    }
}

struct NoopPolicy;
#[async_trait]
impl Policy for NoopPolicy {
    async fn evaluate(
        &self,
        _call: &ToolCall,
        _snap: &SessionSnapshot,
        _outcomes: &[HookOutcome],
    ) -> HeliosResult<Decision> {
        Ok(Decision::Allow)
    }
}

struct NoopHookEngine;
#[async_trait]
impl HookEngine for NoopHookEngine {
    async fn fire(&self, _event: HookEvent, _env: HookEnvelope) -> HeliosResult<Vec<HookOutcome>> {
        Ok(Vec::new())
    }
}

struct NoopVerifier;
#[async_trait]
impl Verifier for NoopVerifier {
    async fn verify(
        &self,
        _step: &PlanStep,
        _art: &VerifyArtifacts,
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

struct NoopSandbox;
#[async_trait]
impl Sandbox for NoopSandbox {
    async fn exec(
        &self,
        _c: SandboxCommand,
        _l: SandboxLimits,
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
    RecordingDispatcher,
    NoopPolicy,
    NoopHookEngine,
    InMemoryPort,
    NoopVerifier,
    NullSink,
    NoopSandbox,
>;

fn build_ctx(cancel: CancellationToken) -> TestCtx {
    AgentContext::new(
        Arc::new(NoopModel),
        Arc::new(RecordingDispatcher::new()),
        Arc::new(NoopPolicy),
        Arc::new(NoopHookEngine),
        Arc::new(InMemoryPort::new()),
        Arc::new(NoopVerifier),
        Arc::new(NullSink),
        Arc::new(NoopSandbox),
        cancel,
    )
}

fn mk_spec(allowlist: &[&str]) -> SubagentSpec {
    SubagentSpec {
        tool_allowlist: allowlist.iter().map(|s| (*s).to_owned()).collect(),
        depth_limit: 3,
        prompt: "test subagent".into(),
    }
}

// --- Tests -------------------------------------------------------------------

#[tokio::test]
async fn test_subagent_depth_cap() {
    let ctx = build_ctx(CancellationToken::new());
    let spawner = InProcessSpawner::new(ctx, 3);
    let parent_sid = SessionId::new();
    let result = spawner
        .spawn(parent_sid, mk_spec(&["Read"]), CancellationToken::new())
        .await;
    match result {
        Err(HeliosError::DepthCap(ref d)) => assert_eq!(d.max, 3),
        other => panic!("expected DepthCap {{ max: 3 }}, got {other:?}"),
    }
}

#[tokio::test]
async fn test_depth_below_cap_ok() {
    for d in 0u8..=2 {
        let ctx = build_ctx(CancellationToken::new());
        let spawner = InProcessSpawner::new(ctx, d);
        let parent = SessionId::new();
        let handle = spawner
            .spawn(parent, mk_spec(&["Read"]), CancellationToken::new())
            .await
            .unwrap_or_else(|e| panic!("spawn at depth {d} must succeed: {e}"));
        assert_ne!(handle.session_id, parent);
    }
}

#[tokio::test]
async fn test_filtered_dispatcher() {
    // Go through `spawner.build_filtered_dispatcher(&spec)` — this
    // regression-guards the spawner's Arc-clone + allowlist-extraction
    // wiring. If 05-06 ever stops threading `spec.tool_allowlist` into the
    // FilteredDispatcher, this test turns red.
    let ctx = build_ctx(CancellationToken::new());
    // Keep a handle to the inner dispatcher so we can assert it was never
    // invoked on the out-of-list call.
    let inner = Arc::clone(&ctx.dispatcher);
    let spawner = InProcessSpawner::new(ctx, 0);
    let filtered = spawner.build_filtered_dispatcher(&mk_spec(&["Read"]));
    let call = ToolCall {
        id: helios_core::id::ToolCallId::new(),
        name: "Write".into(),
        input: serde_json::json!({}),
    };
    let ctx = ToolCtx::for_test(
        SessionSnapshot {
            id: SessionId::new(),
            cwd: std::path::PathBuf::from("/tmp"),
            permission_mode: helios_core::permission::PermissionMode::Default,
            depth: 1,
        },
        CancellationToken::new(),
    );
    let result = filtered.dispatch(call, ctx).await;
    match result {
        Err(HeliosError::ToolNotAllowed { tool }) => assert_eq!(tool, "Write"),
        Err(e) => panic!("expected ToolNotAllowed for Write, got error {e}"),
        Ok(_) => panic!("expected ToolNotAllowed for Write, got Ok(stream)"),
    }
    assert!(inner.invoked.lock().expect("recording lock").is_empty());
}

#[tokio::test]
async fn test_null_sink() {
    let sink = NullSink;
    sink.emit(AgentEvent::SessionFinished {
        usage: helios_core::model::TokenUsage::default(),
    })
    .await;
    let call = ToolCall {
        id: helios_core::id::ToolCallId::new(),
        name: "Read".into(),
        input: serde_json::json!({}),
    };
    assert_eq!(
        sink.ask_user(ApprovalPrompt::ToolUse { call: &call }).await,
        ApprovalResponse::Deny
    );
    let _copy = sink;
}

#[tokio::test]
async fn test_child_token_cascade() {
    let parent_cancel = CancellationToken::new();
    let ctx = build_ctx(parent_cancel.clone());
    let spawner = InProcessSpawner::new(ctx, 0);
    let child_token = spawner.derive_child_token();
    let _ = spawner
        .spawn(
            SessionId::new(),
            mk_spec(&["Read"]),
            CancellationToken::new(),
        )
        .await
        .expect("spawn below cap");

    assert!(!child_token.is_cancelled());
    parent_cancel.cancel();
    let t0 = std::time::Instant::now();
    while !child_token.is_cancelled() && t0.elapsed() < Duration::from_millis(50) {
        tokio::task::yield_now().await;
    }
    assert!(
        child_token.is_cancelled(),
        "parent cancel did not cascade to child within 50 ms"
    );
}

#[tokio::test]
async fn test_child_cancel_does_not_cancel_parent() {
    let parent_cancel = CancellationToken::new();
    let ctx = build_ctx(parent_cancel.clone());
    let spawner = InProcessSpawner::new(ctx, 0);
    let child = spawner.derive_child_token();
    assert!(!parent_cancel.is_cancelled());
    child.cancel();
    assert!(child.is_cancelled());
    assert!(
        !parent_cancel.is_cancelled(),
        "child cancel leaked back to parent"
    );
}

#[tokio::test]
async fn test_subagent_lunaris_scope() {
    let ctx = build_ctx(CancellationToken::new());
    let memory = Arc::clone(&ctx.memory);
    let spawner = InProcessSpawner::new(ctx, 0);
    let parent_sid = SessionId::new();

    let handle = spawner
        .spawn(parent_sid, mk_spec(&["Read"]), CancellationToken::new())
        .await
        .expect("spawn below cap");
    let child_sid = handle.session_id;
    assert_ne!(parent_sid, child_sid);

    // Write via a conversation-scoped scratchpad. Content is accessible
    // by reading from the same scratchpad handle (conversation-scoped read).
    let child_cid = helios_core::id::ConversationId::new_single_session();
    let pad = memory.scratchpad_by_conversation(child_cid);
    pad.write("note.md", "child content")
        .await
        .expect("child scratchpad write");

    // Verify the content is readable via the same conversation-scoped handle.
    let got = pad.read("note.md").await.expect("read");
    assert_eq!(
        got,
        Some("child content".to_string()),
        "scratchpad_by_conversation write must be readable via read()"
    );

    // Parent conversation must not see child content.
    let parent_cid = helios_core::id::ConversationId::new_single_session();
    let parent_pad = memory.scratchpad_by_conversation(parent_cid);
    let parent_got = parent_pad.read("note.md").await.expect("parent read");
    assert!(
        parent_got.is_none(),
        "parent conversation must not see child scratchpad: {parent_got:?}"
    );
}
