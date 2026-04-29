//! Trait contracts — the 10 abstract-injection points the four-phase loop
//! composes.
//!
//! # What lives here
//!
//! The ten object-safe async traits every downstream phase injects through
//! `AgentContext`:
//!
//! - [`Model`] — streaming LLM facade (returns `BoxStream<StreamEvent>`).
//! - [`Dispatcher`] — tool dispatch (returns `BoxStream<ToolEvent>`).
//! - [`Policy`] — permission cascade (`deny > hook > allow > mode > ask`).
//! - [`HookEngine`] — command-type hook firing.
//! - [`MemoryPort`] — canonical retrieval surface
//!   (`recall(query) -> Vec<Episode>` + `as_of` + `compact`).
//! - [`Verifier`] — mandatory per-step verify gate
//!   (`verify(step, artifacts) -> VerifyOutcome`).
//! - [`EventSink`] — agent-event fan-out (TUI / SDK / NDJSON).
//! - [`Spawner`] — subagent spawning with depth cap.
//! - [`Sandbox`] — exec isolation (`CubeSandbox` / `LocalPtySandbox`).
//! - [`Tool`] — individual-tool contract keyed into the
//!   `HashMap<String, Arc<dyn Tool>>` registry.
//!
//! Supporting value types that only the trait surface needs are also defined
//! here (see [`SubagentHandle`], [`SandboxCommand`], [`SandboxLimits`],
//! [`SandboxEvent`], [`SnapshotHandle`]).
//!
//! # Posture — `Send + Sync + 'static`, `#[async_trait]`, object-safe
//!
//! Every trait is `Send + Sync + 'static`. Every `async` trait is decorated
//! with [`async_trait::async_trait`] so it stays object-safe: `Arc<dyn Model>`,
//! `Arc<dyn Tool>`, `Vec<Arc<dyn EventSink>>`, and similar registry patterns
//! must all compile (D-19).
//!
//! Rust 1.75+ stabilized `async fn` in trait bodies (RPITIT), BUT the resulting
//! trait is not object-safe. Phase 3's `ProviderRegistry` and Phase 4's
//! `ToolRegistry` need `dyn` dispatch, so `#[async_trait]` is mandatory despite
//! the one-heap-allocation-per-call overhead. Hot-path usage (`AgentContext`)
//! is generic (`M: Model`), which works identically — `#[async_trait]` does
//! not change the surface shape.
//!
//! # Cancellation
//!
//! [`CancellationToken`] is re-exported from [`tokio_util::sync`] so consumer
//! crates (every tier-1 adapter + `helios-engine`) do not need to depend on
//! `tokio-util` directly — this keeps the adapter blast radius small.
//!
//! All trait methods that perform I/O accept a [`CancellationToken`] or are
//! invoked under one threaded through [`ToolCtx`]; implementations MUST
//! observe `cancelled()` cooperatively.

use std::path::PathBuf;

use async_trait::async_trait;
use futures::stream::BoxStream;
use serde::{Deserialize, Serialize};
pub use tokio_util::sync::CancellationToken;

use crate::error::HeliosResult;
use crate::event::{AgentEvent, StreamEvent};
use crate::hook::{HookEnvelope, HookEvent, HookOutcome, SubagentSpec};
use crate::id::{ConversationId, HlcStamp, SessionId};
use crate::memory::{CompactionReport, Episode, Lsn, RecallQuery, RetrievedEpisode, ScratchpadHit};
use crate::model::{ModelRequest, ModelSpec, Pricing, TokenUsage};
use crate::permission::Decision;
use crate::plan::PlanStep;
use crate::tool::{SessionSnapshot, ToolCall, ToolCtx, ToolEvent, ToolSchema};
use crate::verify::{VerifyArtifacts, VerifyOutcome};

// --- Model -----------------------------------------------------------------

/// Model provider — streams completions for a [`ModelRequest`].
///
/// Object-safe so a `ProviderRegistry` can store `Arc<dyn Model>` keyed by
/// name. Hot-path usage is generic (`M: Model`) inside `AgentContext` to avoid
/// vtable dispatch.
#[async_trait]
pub trait Model: Send + Sync + 'static {
    /// Begin streaming. The returned stream yields [`StreamEvent`]s until end-
    /// of-message or error. Cancellation is caller-driven via `cancel`.
    async fn stream(
        &self,
        req: ModelRequest,
        cancel: CancellationToken,
    ) -> HeliosResult<BoxStream<'static, StreamEvent>>;

    /// Context window in tokens (advisory, used by compaction heuristics).
    fn context_window(&self) -> u32;

    /// Pricing metadata for this model.
    fn pricing(&self) -> Pricing;

    /// Identifying [`ModelSpec`] (provider + model name + optional version).
    fn spec(&self) -> &ModelSpec;
}

// Blanket `impl<M: Model + ?Sized> Model for Arc<M>` per Phase 3 03-CONTEXT.md
// D-05. Lives in helios-core (not helios-provider) because of the orphan rule —
// `Model` is defined here and `Arc` lives in `std`, so the impl must be
// co-located with the trait. Plan 03-01 originally placed this in
// `helios-provider/src/arc_model.rs`; orphan-rule enforcement moved it here
// without changing the impl body.
//
// # Why `?Sized`
//
// `Arc<dyn Model>` stores a fat pointer to an unsized type. Without
// `M: ?Sized` the impl applies only to `Arc<ConcreteType>` and the
// CLI-config-boundary case (`Arc<dyn Model>`) would not compile.
//
// # Why it exists
//
// `TwoTierModel<P: Model, E: Model>` is monomorphized at construction. The
// CLI config boundary (Phase 8) resolves runtime `helios.toml` strings to
// two factories that each return `Arc<dyn Model>` — the blanket is what
// lets `TwoTierModel<Arc<dyn Model>, Arc<dyn Model>>` compose.
#[async_trait]
impl<M: Model + ?Sized> Model for std::sync::Arc<M> {
    async fn stream(
        &self,
        req: ModelRequest,
        cancel: CancellationToken,
    ) -> HeliosResult<BoxStream<'static, StreamEvent>> {
        (**self).stream(req, cancel).await
    }
    fn context_window(&self) -> u32 {
        (**self).context_window()
    }
    fn pricing(&self) -> Pricing {
        (**self).pricing()
    }
    fn spec(&self) -> &ModelSpec {
        (**self).spec()
    }
}

// --- Dispatcher ------------------------------------------------------------

/// Tool dispatcher — resolves a [`ToolCall`] to a streaming event sequence.
///
/// Owns the tool registry; a single `Dispatcher` implementation typically
/// holds `HashMap<String, Arc<dyn Tool>>` internally.
#[async_trait]
pub trait Dispatcher: Send + Sync + 'static {
    /// Dispatch `call`; yields [`ToolEvent`]s until completion. Cancellation is
    /// threaded through [`ToolCtx::cancel`].
    async fn dispatch(
        &self,
        call: ToolCall,
        ctx: ToolCtx,
    ) -> HeliosResult<BoxStream<'static, ToolEvent>>;

    /// Return schemas for all registered tools (used for system-prompt
    /// composition via [`ModelRequest::tools`]).
    fn schemas(&self) -> Vec<ToolSchema>;

    /// Fast existence check; used by the pre-dispatch permission gate.
    fn has_tool(&self, name: &str) -> bool;

    /// Whether the named tool is safe to execute in parallel with other
    /// concurrency-safe tools. Default: `false` (conservative — callers opt in).
    ///
    /// Phase 5 `dispatch_parallel` consults this before fanning out via
    /// `join_all`: if ANY call in a turn reports `false`, the batch falls back
    /// to serial execution (D-07 / ENG-04).
    ///
    /// Implementations delegate to the underlying [`Tool::is_concurrency_safe`]
    /// for the resolved tool. Default `false` mirrors [`Tool`] defaults.
    fn is_concurrency_safe(&self, _name: &str, _input: &serde_json::Value) -> bool {
        false
    }
}

// --- Policy ----------------------------------------------------------------

/// Permission policy — the five-layer cascade
/// (`deny > hook > allow > mode > ask`).
///
/// The cascade is async because some policies (future MCP-sourced policies,
/// Phase 7) may consult a remote decision service.
#[async_trait]
pub trait Policy: Send + Sync + 'static {
    /// Evaluate the cascade for `call` against the current session context
    /// and the hook outcomes from the `PreToolUse` fire.
    async fn evaluate(
        &self,
        call: &ToolCall,
        session_snapshot: &SessionSnapshot,
        hook_outcomes: &[HookOutcome],
    ) -> HeliosResult<Decision>;
}

// --- HookEngine ------------------------------------------------------------

/// Fires hooks for an event and aggregates their outcomes.
///
/// Implementations are responsible for spawning configured handlers, capturing
/// stdout/stderr, and short-circuiting on terminal outcomes
/// (see [`HookOutcome::is_terminal`]).
#[async_trait]
pub trait HookEngine: Send + Sync + 'static {
    /// Fire `event` with `envelope`. Returns the ordered sequence of outcomes,
    /// one per matched handler. The loop uses this vector verbatim for
    /// [`Policy::evaluate`].
    async fn fire(
        &self,
        event: HookEvent,
        envelope: HookEnvelope,
    ) -> HeliosResult<Vec<HookOutcome>>;
}

// --- MemoryPort ------------------------------------------------------------

/// Memory port — agent state lives here. The default implementation wraps
/// `lunaris::Lunaris` + `lunaris::recipes::HeliosScratchpad` inside
/// `helios-memory` (Phase 2).
///
/// Memory-first invariant: [`MemoryPort::recall`] is the canonical retrieval
/// surface consumed by the Plan and Act phases.
///
/// # Conversation-scoped API (ADR-0003a)
///
/// The `*_by_conversation` methods are the forward-looking API that scopes
/// operations to a [`ConversationId`]. The original session-scoped methods
/// (`project`, `build_context`, `compact`, `as_of`, `scratchpad`,
/// `wait_for_compaction`) are deprecated and delegate through
/// [`MemoryPort::bridge_conversation_id`] to the new methods.
///
/// Implementors MUST provide all `*_by_conversation` methods and
/// `bridge_conversation_id`. The deprecated methods have default bodies
/// that bridge automatically — existing callers continue to compile.
#[async_trait]
pub trait MemoryPort: Send + Sync + 'static {
    // ── New conversation-scoped API (abstract) ──────────────────────────

    /// Ingest an [`AgentEvent`] as an `Episode` scoped to a conversation.
    /// Returns a monotonic [`Lsn`] the caller can store for later `as_of`
    /// reads.
    async fn project_by_conversation(
        &self,
        session_id: SessionId,
        conversation_id: ConversationId,
        event: &AgentEvent,
    ) -> HeliosResult<Lsn>;

    /// Build a token-budgeted context window scoped to a conversation via
    /// hybrid recall (Vector + BM25 + RRF + optional cross-encoder rerank).
    async fn build_context_by_conversation(
        &self,
        session_id: SessionId,
        conversation_id: ConversationId,
        budget_tokens: u32,
    ) -> HeliosResult<Vec<RetrievedEpisode>>;

    /// Conversation-scoped compaction. Trigger a consolidate / compact pass
    /// and return the resulting [`CompactionReport`].
    async fn compact_by_conversation(
        &self,
        conversation_id: ConversationId,
    ) -> HeliosResult<CompactionReport>;

    /// Bi-temporal replay scoped to a conversation: return the episodes
    /// visible at `hlc` for `conversation_id`.
    async fn as_of_by_conversation(
        &self,
        conversation_id: ConversationId,
        hlc: HlcStamp,
    ) -> HeliosResult<Vec<Episode>>;

    /// Return a conversation-scoped scratchpad handle. Cheap (`Arc` clone).
    fn scratchpad_by_conversation(
        &self,
        conversation_id: ConversationId,
    ) -> std::sync::Arc<dyn ScratchpadPort>;

    /// Convenience recall scoped to a conversation. Implementors should
    /// set [`RecallQuery::conversation_id`] before executing; Task 3 stubs
    /// delegate to [`MemoryPort::recall`] without modification.
    async fn recall_by_conversation(
        &self,
        conversation_id: ConversationId,
        query: RecallQuery,
    ) -> HeliosResult<Vec<Episode>>;

    /// Reactive-compaction ordering gate, conversation-scoped. Block until
    /// the consolidator's `lsn` is visible to recall.
    async fn wait_for_compaction_by_conversation(
        &self,
        conversation_id: ConversationId,
        lsn: Lsn,
    ) -> HeliosResult<()>;

    /// Bridge helper: resolve a [`SessionId`] to a [`ConversationId`].
    ///
    /// Production adapters override this with a memoizing cache so the same
    /// `SessionId` always maps to the same `ConversationId`. Test/mock
    /// adapters may return a fresh ID each time.
    #[deprecated(
        since = "1.0.0-alpha",
        note = "use *_by_conversation; removed in v1.0-beta per ADR-0003a"
    )]
    fn bridge_conversation_id(&self, session_id: SessionId) -> ConversationId;

    // ── Deprecated session-scoped API (default bodies) ──────────────────

    /// Canonical retrieval surface: return matching [`Episode`]s for `query`.
    /// Scores are NOT returned here — consumers that need scoring call
    /// [`MemoryPort::build_context`] instead.
    async fn recall(&self, query: RecallQuery) -> HeliosResult<Vec<Episode>>;

    /// Ingest an [`AgentEvent`] as an `Episode`. Returns a monotonic [`Lsn`]
    /// the caller can store for later `as_of` reads.
    #[deprecated(
        since = "1.0.0-alpha",
        note = "use project_by_conversation; removed in v1.0-beta per ADR-0003a"
    )]
    async fn project(&self, session_id: SessionId, event: &AgentEvent) -> HeliosResult<Lsn> {
        #[allow(deprecated)]
        let cid = self.bridge_conversation_id(session_id);
        self.project_by_conversation(session_id, cid, event).await
    }

    /// Build a token-budgeted context window via hybrid recall
    /// (Vector + BM25 + RRF + optional cross-encoder rerank).
    #[deprecated(
        since = "1.0.0-alpha",
        note = "use build_context_by_conversation; removed in v1.0-beta per ADR-0003a"
    )]
    async fn build_context(
        &self,
        session_id: SessionId,
        budget_tokens: u32,
    ) -> HeliosResult<Vec<RetrievedEpisode>> {
        #[allow(deprecated)]
        let cid = self.bridge_conversation_id(session_id);
        self.build_context_by_conversation(session_id, cid, budget_tokens)
            .await
    }

    /// Trigger a consolidate / compact pass and return the resulting
    /// [`CompactionReport`].
    #[deprecated(
        since = "1.0.0-alpha",
        note = "use compact_by_conversation; removed in v1.0-beta per ADR-0003a"
    )]
    async fn compact(&self, session_id: SessionId) -> HeliosResult<CompactionReport> {
        #[allow(deprecated)]
        let cid = self.bridge_conversation_id(session_id);
        self.compact_by_conversation(cid).await
    }

    /// Block until the consolidator's `lsn` is visible to recall — the
    /// reactive-compaction ordering gate (W3 scope).
    ///
    /// Production adapters (`LunarisPort`) poll their consolidator handle
    /// with exponential backoff bounded at 60 s (the consolidation-freshness
    /// SLO). The default implementation here delegates through
    /// [`MemoryPort::bridge_conversation_id`] to
    /// [`MemoryPort::wait_for_compaction_by_conversation`].
    #[deprecated(
        since = "1.0.0-alpha",
        note = "use wait_for_compaction_by_conversation; removed in v1.0-beta per ADR-0003a"
    )]
    async fn wait_for_compaction(&self, session_id: SessionId, lsn: Lsn) -> HeliosResult<()> {
        #[allow(deprecated)]
        let cid = self.bridge_conversation_id(session_id);
        self.wait_for_compaction_by_conversation(cid, lsn).await
    }

    /// Bi-temporal replay: return the episodes visible at `hlc` for
    /// `session_id`.
    #[deprecated(
        since = "1.0.0-alpha",
        note = "use as_of_by_conversation; removed in v1.0-beta per ADR-0003a"
    )]
    async fn as_of(&self, session_id: SessionId, hlc: HlcStamp) -> HeliosResult<Vec<Episode>> {
        #[allow(deprecated)]
        let cid = self.bridge_conversation_id(session_id);
        self.as_of_by_conversation(cid, hlc).await
    }

    /// Return a session-scoped scratchpad handle. Cheap (`Arc` clone).
    #[deprecated(
        since = "1.0.0-alpha",
        note = "use scratchpad_by_conversation; removed in v1.0-beta per ADR-0003a"
    )]
    fn scratchpad(&self, session_id: SessionId) -> std::sync::Arc<dyn ScratchpadPort> {
        #[allow(deprecated)]
        let cid = self.bridge_conversation_id(session_id);
        self.scratchpad_by_conversation(cid)
    }
}

// --- ScratchpadPort --------------------------------------------------------

/// File-addressable MVCC surface backed by `lunaris::recipes::HeliosScratchpad`.
///
/// Tools consume this via `ToolCtx.scratchpad: Option<Arc<dyn ScratchpadPort>>`
/// — see Plan 04-00 + Phase 4 CONTEXT §D-01 / §D-02.
///
/// Memory-first invariant: `Read` / `Write` / `Edit` / `Grep` dispatch through
/// this trait BEFORE any filesystem fallback. Session-scope auto-AND applies
/// transitively (Phase 2 D-02).
///
/// Per-impl fidelity gap: the `LunarisPort` adapter populates
/// `ScratchpadHit.line` from `lunaris::Hit`; the `InMemoryPort` adapter
/// performs substring matching and leaves `line = None` with `score = 1.0`.
#[async_trait]
pub trait ScratchpadPort: Send + Sync + 'static {
    /// Read the latest content of `path`. `Ok(None)` means the scratchpad has
    /// no entry for this path — the caller may fall through to the filesystem.
    async fn read(&self, path: &str) -> HeliosResult<Option<String>>;

    /// Project `content` as the new authoritative contents of `path`.
    /// Returns the commit [`Lsn`] for downstream replay / `as_of` reads.
    async fn write(&self, path: &str, content: &str) -> HeliosResult<Lsn>;

    /// Replace occurrence(s) of `old` with `new` in `path`'s latest content.
    ///
    /// When `replace_all = false`, replaces the first occurrence only; when
    /// `replace_all = true`, replaces every occurrence. Returns
    /// [`crate::error::ToolError::EditOldStringNotFound`] (wrapped in
    /// [`crate::error::HeliosError::Tool`]) when `old` is absent. The port
    /// emulates both branches atomically via read-modify-write when the
    /// backend (e.g., `lunaris::HeliosScratchpad::edit` which ignores `_old`)
    /// does not natively honor `replace_all` — single-LSN commit regardless
    /// of branch (see Plan 04-00 CONTEXT Revisions R-01 for the primary-source
    /// verification).
    async fn edit(&self, path: &str, old: &str, new: &str, replace_all: bool) -> HeliosResult<Lsn>;

    /// Hybrid (Vector + BM25 + RRF + rerank) search on `pattern`. Returns the
    /// top-`k` matches. The `LunarisPort` adapter returns scored hits; the
    /// `InMemoryPort` adapter returns degraded-score substring matches
    /// (`score = 1.0`, `line = None`).
    async fn grep(&self, pattern: &str, k: usize) -> HeliosResult<Vec<ScratchpadHit>>;

    /// Enumerate scratchpad paths. `prefix = None` returns all distinct paths.
    async fn ls(&self, prefix: Option<&str>) -> HeliosResult<Vec<String>>;
}

// --- Verifier --------------------------------------------------------------

/// Mandatory loop component: runs after every Act phase step.
///
/// The default implementation (`TestRunnerVerifier`, Phase 6) executes tests
/// inside [`Sandbox::exec`] and produces a structured [`VerifyOutcome`] whose
/// failures feed the Reflect phase.
#[async_trait]
pub trait Verifier: Send + Sync + 'static {
    /// Verify the artifacts produced by a plan step.
    async fn verify(
        &self,
        step: &PlanStep,
        artifacts: &VerifyArtifacts,
    ) -> HeliosResult<VerifyOutcome>;
}

// --- EventSink -------------------------------------------------------------

/// Structured approval request (Phase 9 D-37).
///
/// The alpha loop only emits [`ApprovalPrompt::ToolUse`] — it surfaces the
/// incoming [`ToolCall`] by reference so the sink can render name + input
/// without cloning. The [`ApprovalPrompt::Question`] variant is reserved for
/// v0.2.0 AI-driven structured questions; the alpha never constructs it.
#[derive(Debug)]
pub enum ApprovalPrompt<'a> {
    /// Tool-use approval prompt — the policy cascade asked for user consent.
    ToolUse {
        /// The tool call awaiting approval. Sinks render `call.name` +
        /// `call.input` to produce a human-readable summary.
        call: &'a ToolCall,
    },
    /// AI-driven structured question (v0.2.0; alpha never emits this).
    Question {
        /// The question text rendered to the user.
        prompt: &'a str,
        /// Multiple-choice options; `Selected(i)` indexes into this slice.
        options: &'a [&'a str],
    },
}

/// User response to an [`ApprovalPrompt`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalResponse {
    /// User approved the tool-use or accepted the question.
    Approve,
    /// User denied / cancelled. Non-interactive sinks default to this.
    Deny,
    /// User picked option `n` (v0.2.0; alpha never returns this).
    Selected(usize),
}

/// Stream events to listeners (TUI, SDK, SSE client, NDJSON stdout).
///
/// Implementations must be cheap to clone-via-`Arc`; the engine fans out by
/// storing `Vec<Arc<dyn EventSink>>`. A failing sink must not break the loop —
/// implementations swallow transient errors internally.
#[async_trait]
pub trait EventSink: Send + Sync + 'static {
    /// Emit an agent event. Errors are swallowed internally.
    async fn emit(&self, ev: AgentEvent);

    /// Prompt the user for an approval decision (D-37). Non-interactive sinks
    /// (`StreamJsonSink`, `BufferedJsonSink`, …) return
    /// [`ApprovalResponse::Deny`] as a safe default.
    async fn ask_user(&self, prompt: ApprovalPrompt<'_>) -> ApprovalResponse;
}

// --- Spawner ---------------------------------------------------------------

/// Subagent spawner. The default implementation is `InProcessSpawner`
/// (Phase 5).
///
/// The spawner is responsible for depth-cap enforcement — child sessions whose
/// depth would exceed the configured cap must fail fast with
/// [`crate::error::DepthCap`].
#[async_trait]
pub trait Spawner: Send + Sync + 'static {
    /// Spawn a child session. Returns a [`SubagentHandle`] describing the
    /// child's final state.
    async fn spawn(
        &self,
        parent: SessionId,
        spec: SubagentSpec,
        cancel: CancellationToken,
    ) -> HeliosResult<SubagentHandle>;
}

/// Handle returned by [`Spawner::spawn`] — the child's post-finish summary.
///
/// Minimal surface; Phase 5 may extend with additional telemetry fields
/// without breaking downstream consumers that match on it by field.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SubagentHandle {
    /// Identifier of the child session.
    pub session_id: SessionId,
    /// Final token usage summary, or `None` if the child was cancelled before
    /// any model call.
    pub final_usage: Option<TokenUsage>,
}

// --- Sandbox ---------------------------------------------------------------

/// Execution sandbox. `CubeSandbox` is the Day-0 KVM-microVM backend;
/// `LocalPtySandbox` is the `macOS` / non-KVM-Linux fallback (Phase 6).
///
/// All `Bash`-style tool execution MUST flow through [`Sandbox::exec`] — there
/// is no direct-exec escape hatch in production builds.
#[async_trait]
pub trait Sandbox: Send + Sync + 'static {
    /// Execute `cmd` with `limits`. The returned stream yields
    /// [`SandboxEvent`]s (line output + `Finished` terminator). Cancellation
    /// is driven by caller-side token threaded through the executing Tool.
    async fn exec(
        &self,
        cmd: SandboxCommand,
        limits: SandboxLimits,
    ) -> HeliosResult<BoxStream<'static, SandboxEvent>>;

    /// Snapshot the sandbox's state. Backends that do not support snapshot
    /// (e.g., `CubeSandbox` v1) return
    /// [`crate::error::SandboxError`] with a `SnapshotUnsupported` message.
    async fn snapshot(&self) -> HeliosResult<SnapshotHandle>;

    /// Restore a previously captured snapshot.
    async fn restore(&self, handle: &SnapshotHandle) -> HeliosResult<()>;
}

/// Sandbox-exec command. Plain-old-data so trait consumers can construct it
/// without depending on any provider-specific type.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SandboxCommand {
    /// Command to execute (resolved against the sandbox's `PATH`).
    pub cmd: String,
    /// Arguments passed verbatim — no shell interpolation.
    pub args: Vec<String>,
    /// Environment variables layered on top of the sandbox's defaults.
    pub env: Vec<(String, String)>,
    /// Working directory inside the sandbox. `None` == sandbox default cwd.
    pub cwd: Option<PathBuf>,
}

/// Resource limits for [`Sandbox::exec`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SandboxLimits {
    /// Wall-clock timeout in milliseconds. `0` == backend default.
    pub wall_timeout_ms: u64,
    /// Memory cap in megabytes. `0` == backend default.
    pub memory_mb: u64,
}

impl Default for SandboxLimits {
    /// Default: 60 s wall-timeout, 512 MiB memory. Conservative so a
    /// misconfigured tool cannot hang the loop or exhaust the host.
    fn default() -> Self {
        Self {
            wall_timeout_ms: 60_000,
            memory_mb: 512,
        }
    }
}

/// Streaming event emitted by [`Sandbox::exec`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SandboxEvent {
    /// Sandbox process started.
    Started,
    /// One line of `stdout` / `stderr` was produced.
    Line {
        /// Which stream produced the line (`stdout` or `stderr`).
        stream: crate::tool::OutputStream,
        /// Line text (newline stripped).
        text: String,
    },
    /// Sandbox process terminated.
    Finished {
        /// Exit code as reported by the sandbox backend.
        exit_code: i32,
        /// Wall-clock runtime in milliseconds.
        wall_ms: u64,
    },
}

/// Opaque snapshot handle. Backends choose the encoding (UUID, path,
/// provider-specific id); Helios only uses it as a round-trip token.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SnapshotHandle(pub String);

// --- Tool ------------------------------------------------------------------

/// A single tool. Name + schema + streaming execution. `ToolRegistry` stores
/// `HashMap<String, Arc<dyn Tool>>` — the registry is the canonical
/// heterogeneous-`dyn` site in Helios.
#[async_trait]
pub trait Tool: Send + Sync + 'static {
    /// Tool name (must match the model's `tool_use.name`).
    fn name(&self) -> &str;

    /// JSON Schema (draft-07) describing the tool's input.
    fn schema(&self) -> ToolSchema;

    /// Tool can execute in parallel with other concurrency-safe tools.
    ///
    /// Phase 5 `dispatch_parallel` respects this flag. Default: `false`
    /// (conservative — callers opt in).
    ///
    /// Based on claude-code `Tool.isConcurrencySafe`
    /// (`claude-code/Tool.ts:402`), consumed by `StreamingToolExecutor`
    /// (`claude-code/services/tools/StreamingToolExecutor.ts:104-133`). See
    /// Phase 4 CONTEXT Revisions R-04.
    fn is_concurrency_safe(&self, _input: &serde_json::Value) -> bool {
        false
    }

    /// Tool does NOT mutate external state (filesystem, network, scratchpad).
    ///
    /// `PermissionMode::Plan` rejects non-read-only tools. Default: `false`
    /// (conservative — callers opt in).
    ///
    /// Based on claude-code `Tool.isReadOnly` (`claude-code/Tool.ts:404`):
    /// `Read` + `Grep` = `true`; `Write` / `Edit` / `Bash` = `false`. See
    /// Phase 4 CONTEXT Revisions R-04.
    fn is_read_only(&self, _input: &serde_json::Value) -> bool {
        false
    }

    /// Execute the tool. Streaming so the TUI can render progress live.
    async fn run(
        &self,
        input: serde_json::Value,
        ctx: ToolCtx,
    ) -> HeliosResult<BoxStream<'static, ToolEvent>>;
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use async_trait::async_trait;
    use futures::stream::{self, BoxStream};

    use super::{
        CancellationToken, SandboxCommand, SandboxEvent, SandboxLimits, ScratchpadPort,
        SnapshotHandle, SubagentHandle, Tool,
    };
    use crate::error::HeliosResult;
    use crate::id::SessionId;
    use crate::memory::{Lsn, ScratchpadHit};
    use crate::tool::{OutputStream, ToolCtx, ToolEvent, ToolSchema};

    #[test]
    fn cancellation_token_is_re_exported() {
        // Just construct one — proves the re-export compiles without an
        // explicit `tokio_util` dep in the test crate.
        let tok = CancellationToken::new();
        assert!(!tok.is_cancelled());
    }

    #[test]
    fn sandbox_limits_default_is_conservative() {
        let l = SandboxLimits::default();
        assert_eq!(l.wall_timeout_ms, 60_000);
        assert_eq!(l.memory_mb, 512);
    }

    #[test]
    fn sandbox_command_roundtrip() {
        let cmd = SandboxCommand {
            cmd: "cargo".into(),
            args: vec!["test".into(), "--workspace".into()],
            env: vec![("RUST_LOG".into(), "info".into())],
            cwd: Some("/workspace".into()),
        };
        let j = serde_json::to_string(&cmd).expect("serialize SandboxCommand");
        let back: SandboxCommand = serde_json::from_str(&j).expect("deserialize SandboxCommand");
        assert_eq!(cmd, back);
    }

    #[test]
    fn sandbox_event_line_variant_tagged() {
        let ev = SandboxEvent::Line {
            stream: OutputStream::Stdout,
            text: "hello".into(),
        };
        let j = serde_json::to_string(&ev).expect("serialize SandboxEvent");
        assert!(j.contains("\"type\":\"line\""), "tag missing: {j}");
        assert!(j.contains("\"stream\":\"stdout\""), "stream missing: {j}");
        let back: SandboxEvent = serde_json::from_str(&j).expect("deserialize SandboxEvent");
        assert_eq!(ev, back);
    }

    #[test]
    fn sandbox_event_finished_carries_exit_and_wall() {
        let ev = SandboxEvent::Finished {
            exit_code: 0,
            wall_ms: 1_234,
        };
        let j = serde_json::to_string(&ev).expect("serialize Finished");
        assert!(j.contains("\"exit_code\":0"));
        assert!(j.contains("\"wall_ms\":1234"));
    }

    #[test]
    fn snapshot_handle_is_opaque_string() {
        let h = SnapshotHandle("snap-abc123".into());
        let j = serde_json::to_string(&h).expect("serialize SnapshotHandle");
        let back: SnapshotHandle = serde_json::from_str(&j).expect("deserialize SnapshotHandle");
        assert_eq!(h, back);
    }

    #[test]
    fn subagent_handle_roundtrip_without_usage() {
        let h = SubagentHandle {
            session_id: SessionId::new(),
            final_usage: None,
        };
        let j = serde_json::to_string(&h).expect("serialize SubagentHandle");
        let back: SubagentHandle = serde_json::from_str(&j).expect("deserialize SubagentHandle");
        assert_eq!(h, back);
    }

    // --- ScratchpadPort trait-object dispatch test ----------------------

    struct TestScratchpad;

    #[async_trait]
    impl ScratchpadPort for TestScratchpad {
        async fn read(&self, _path: &str) -> HeliosResult<Option<String>> {
            Ok(Some("content".into()))
        }
        async fn write(&self, _path: &str, _content: &str) -> HeliosResult<Lsn> {
            Ok(Lsn {
                wall_ms: 1,
                counter: 0,
            })
        }
        async fn edit(
            &self,
            _path: &str,
            _old: &str,
            _new: &str,
            replace_all: bool,
        ) -> HeliosResult<Lsn> {
            // Exercise both branches of the test impl — Plan 04-00 Task 1
            // behavior item asserts we cover replace_all=false and
            // replace_all=true.
            let counter = u32::from(replace_all);
            Ok(Lsn {
                wall_ms: 2,
                counter,
            })
        }
        async fn grep(&self, _pattern: &str, _k: usize) -> HeliosResult<Vec<ScratchpadHit>> {
            Ok(vec![ScratchpadHit {
                path: "p".into(),
                score: 1.0,
                line: None,
                excerpt: "e".into(),
            }])
        }
        async fn ls(&self, _prefix: Option<&str>) -> HeliosResult<Vec<String>> {
            Ok(vec!["a".into(), "b".into()])
        }
    }

    #[tokio::test]
    async fn trait_object_dispatch_compiles() {
        let p: Arc<dyn ScratchpadPort> = Arc::new(TestScratchpad);
        // All five methods dispatch through the trait object.
        assert_eq!(p.read("x").await.expect("read"), Some("content".into()));
        let lsn = p.write("x", "y").await.expect("write");
        assert_eq!(lsn.wall_ms, 1);
        let lsn_first = p.edit("x", "o", "n", false).await.expect("edit first");
        assert_eq!(lsn_first.counter, 0);
        let lsn_all = p.edit("x", "o", "n", true).await.expect("edit all");
        assert_eq!(lsn_all.counter, 1);
        let hits = p.grep("q", 10).await.expect("grep");
        assert_eq!(hits.len(), 1);
        let ls = p.ls(None).await.expect("ls");
        assert_eq!(ls, vec!["a".to_owned(), "b".to_owned()]);
    }

    // --- MemoryPort::scratchpad accessor test ---------------------------

    struct TestMemoryPort;

    #[allow(deprecated)]
    #[async_trait]
    impl super::MemoryPort for TestMemoryPort {
        async fn project_by_conversation(
            &self,
            _session_id: SessionId,
            _conversation_id: crate::id::ConversationId,
            _event: &crate::event::AgentEvent,
        ) -> HeliosResult<Lsn> {
            Ok(Lsn::default())
        }
        async fn build_context_by_conversation(
            &self,
            _session_id: SessionId,
            _conversation_id: crate::id::ConversationId,
            _budget_tokens: u32,
        ) -> HeliosResult<Vec<crate::memory::RetrievedEpisode>> {
            Ok(vec![])
        }
        async fn compact_by_conversation(
            &self,
            _conversation_id: crate::id::ConversationId,
        ) -> HeliosResult<crate::memory::CompactionReport> {
            Ok(crate::memory::CompactionReport::default())
        }
        async fn as_of_by_conversation(
            &self,
            _conversation_id: crate::id::ConversationId,
            _hlc: crate::id::HlcStamp,
        ) -> HeliosResult<Vec<crate::memory::Episode>> {
            Ok(vec![])
        }
        fn scratchpad_by_conversation(
            &self,
            _conversation_id: crate::id::ConversationId,
        ) -> Arc<dyn ScratchpadPort> {
            Arc::new(TestScratchpad) as Arc<dyn ScratchpadPort>
        }
        async fn recall_by_conversation(
            &self,
            _conversation_id: crate::id::ConversationId,
            _query: crate::memory::RecallQuery,
        ) -> HeliosResult<Vec<crate::memory::Episode>> {
            Ok(vec![])
        }
        async fn wait_for_compaction_by_conversation(
            &self,
            _conversation_id: crate::id::ConversationId,
            _lsn: Lsn,
        ) -> HeliosResult<()> {
            Ok(())
        }
        fn bridge_conversation_id(&self, _session_id: SessionId) -> crate::id::ConversationId {
            crate::id::ConversationId::new_single_session()
        }
        async fn recall(
            &self,
            _query: crate::memory::RecallQuery,
        ) -> HeliosResult<Vec<crate::memory::Episode>> {
            Ok(vec![])
        }
    }

    #[tokio::test]
    async fn memory_port_scratchpad_accessor_returns_arc_dyn() {
        use super::MemoryPort;
        let mp = TestMemoryPort;
        #[allow(deprecated)]
        let sp: Arc<dyn ScratchpadPort> = mp.scratchpad(SessionId::new());
        let v = sp.read("foo").await.expect("read via Arc<dyn>");
        assert_eq!(v, Some("content".into()));
    }

    // --- ADR-0003a: *_by_conversation + deprecated bridge tests --------

    #[tokio::test]
    async fn test_memory_port_scratchpad_by_conversation_accessor() {
        use super::MemoryPort;
        let mp = TestMemoryPort;
        let cid = crate::id::ConversationId::new();
        let sp: Arc<dyn ScratchpadPort> = mp.scratchpad_by_conversation(cid);
        let v = sp.read("bar").await.expect("read via scratchpad_by_conversation");
        assert_eq!(v, Some("content".into()));
    }

    #[tokio::test]
    async fn test_deprecated_scratchpad_bridges_to_new_method() {
        use super::MemoryPort;
        let mp = TestMemoryPort;
        // Calling the deprecated session-scoped method must succeed via
        // the default bridge body.
        #[allow(deprecated)]
        let sp = mp.scratchpad(SessionId::new());
        let v = sp.read("bridged").await.expect("read via deprecated bridge");
        assert_eq!(v, Some("content".into()));
    }

    #[test]
    fn test_bridge_conversation_id_returns_valid_id() {
        use super::MemoryPort;
        let mp = TestMemoryPort;
        #[allow(deprecated)]
        let cid = mp.bridge_conversation_id(SessionId::new());
        // Must produce a valid ConversationId (non-zero UUID).
        let rendered = cid.to_string();
        assert!(
            rendered.starts_with("conv_"),
            "bridge must return a valid ConversationId: {rendered}"
        );
    }

    // --- R-04: Tool trait concurrency / readonly profile defaults ------

    struct StubTool;

    #[async_trait]
    impl Tool for StubTool {
        #[allow(clippy::unnecessary_literal_bound)]
        fn name(&self) -> &str {
            "stub"
        }
        fn schema(&self) -> ToolSchema {
            ToolSchema {
                name: "stub".into(),
                description: "test".into(),
                input_schema: serde_json::json!({}),
            }
        }
        async fn run(
            &self,
            _input: serde_json::Value,
            _ctx: ToolCtx,
        ) -> HeliosResult<BoxStream<'static, ToolEvent>> {
            Ok(Box::pin(stream::empty()))
        }
    }

    struct OverrideTool;

    #[async_trait]
    impl Tool for OverrideTool {
        #[allow(clippy::unnecessary_literal_bound)]
        fn name(&self) -> &str {
            "override"
        }
        fn schema(&self) -> ToolSchema {
            ToolSchema {
                name: "override".into(),
                description: "test".into(),
                input_schema: serde_json::json!({}),
            }
        }
        fn is_concurrency_safe(&self, _input: &serde_json::Value) -> bool {
            true
        }
        fn is_read_only(&self, _input: &serde_json::Value) -> bool {
            true
        }
        async fn run(
            &self,
            _input: serde_json::Value,
            _ctx: ToolCtx,
        ) -> HeliosResult<BoxStream<'static, ToolEvent>> {
            Ok(Box::pin(stream::empty()))
        }
    }

    #[test]
    fn test_tool_trait_default_is_concurrency_safe_false() {
        let t = StubTool;
        assert!(!t.is_concurrency_safe(&serde_json::Value::Null));
    }

    #[test]
    fn test_tool_trait_default_is_read_only_false() {
        let t = StubTool;
        assert!(!t.is_read_only(&serde_json::Value::Null));
    }

    #[test]
    fn test_tool_trait_overrides_concurrency_and_readonly() {
        let t = OverrideTool;
        assert!(t.is_concurrency_safe(&serde_json::Value::Null));
        assert!(t.is_read_only(&serde_json::Value::Null));
    }
}
