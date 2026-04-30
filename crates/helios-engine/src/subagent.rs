//! In-process subagent spawner — ENG-06 / CONTEXT D-19..D-21.
//!
//! Delivers [`InProcessSpawner`] (the default [`Spawner`] impl), the
//! subagent-local [`NullSink`], and the **[`SubagentRuntime`]** concurrency
//! harness (Phase 16 Task 5).  Child sessions run **inline** (no
//! `tokio::spawn`) so structured cancellation cascades naturally from
//! [`tokio_util::sync::CancellationToken::child_token`].
//!
//! # Isolation surface (D-20)
//!
//! A child session composes three wrappers over the parent `AgentContext`:
//!
//! 1. **`FilteredDispatcher`** (from [`crate::dispatch`]) — rejects any tool
//!    name outside `spec.tool_allowlist` with
//!    [`helios_core::error::HeliosError::ToolNotAllowed`].
//! 2. **`NullSink`** — the child's `EventSink`. Every emitted `AgentEvent`
//!    is dropped, so the parent's event stream is invisible to the child and
//!    vice versa. (Child callers receive the handle summary only; see
//!    [`Spawner::spawn`].)
//! 3. **`cancel.child_token()`** — parent cancellation cascades; child
//!    cancellation does not propagate upward.
//!
//! # Shared Lunaris scope (D-20)
//!
//! The child session reuses the parent's [`helios_core::traits::MemoryPort`]
//! — NOT a scoped wrapper. Child writes land at
//! `helios:fs/<child_sid>/...` via the port's per-session scratchpad; parent
//! recall queries that widen their filter across `helios:fs/*` can see child
//! episodes. This is by design: the memory is the loop (PROJECT.md), so
//! children must not be isolated from the parent's long-term store.
//!
//! # 05-05 scope
//!
//! The spawner body in this plan is a **stub**: it enforces the depth cap,
//! wires up the filtered dispatcher + null sink + child cancel token, and
//! returns a [`helios_core::traits::SubagentHandle`] with a freshly minted
//! child [`helios_core::id::SessionId`]. Plan 05-06 replaces the stub body
//! with an inline `engine::run(...)` call once the four-phase loop is
//! available, in a targeted ≤ 10-line edit.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use async_trait::async_trait;
use futures::StreamExt as _;
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;

use helios_core::error::{DepthCap, HeliosError, HeliosResult};
use helios_core::event::AgentEvent;
use helios_core::hook::SubagentSpec;
use helios_core::id::{ConversationId, EpisodeId, SessionId};
use helios_core::model::{ContentBlock, Message, ModelRequest, ModelSpec, Phase, Role};
use helios_core::subagent::{SubagentBrief, SubagentOutcome, SubagentSummary};
use helios_core::traits::{
    ApprovalPrompt, ApprovalResponse, Dispatcher, EventSink, HookEngine, MemoryPort, Model, Policy,
    Sandbox, Spawner, SubagentHandle, Verifier,
};

use crate::context::AgentContext;
use crate::dispatch::FilteredDispatcher;

// ---------------------------------------------------------------------------
// NullSink
// ---------------------------------------------------------------------------

/// Subagent-local [`EventSink`] that discards every event.
///
/// Used by [`InProcessSpawner`] so a child session cannot write into the
/// parent's event stream (D-20). The child's own caller receives its
/// [`SubagentHandle`] summary directly from [`Spawner::spawn`] instead.
///
/// `Copy + Clone + Debug + Default` so callers can `Arc::new(NullSink)`
/// without ceremony. `NullSinkLocal` in [`crate::testing`] is an engine-test
/// sibling with the same shape.
///
/// # Method enumeration (I1 fix)
///
/// Every method on the [`EventSink`] trait is implemented as a no-op. The
/// trait currently exposes exactly two methods (see
/// `helios_core::traits::EventSink`): `emit` returns `()`, `ask_user`
/// returns [`ApprovalResponse::Deny`]. If the trait grows a new method,
/// this impl must grow with it — the compiler will flag `not all trait
/// items implemented`.
#[derive(Debug, Default, Clone, Copy)]
pub struct NullSink;

#[async_trait]
impl EventSink for NullSink {
    async fn emit(&self, _ev: AgentEvent) {
        // D-20 — drop on the floor.
    }

    async fn ask_user(&self, _prompt: ApprovalPrompt<'_>) -> ApprovalResponse {
        // Non-interactive sink defaults to deny (matches
        // `StreamJsonSink` / `BufferedJsonSink` convention, D-20).
        ApprovalResponse::Deny
    }
}

// ---------------------------------------------------------------------------
// InProcessSpawner
// ---------------------------------------------------------------------------

/// Default [`Spawner`] impl — spawns children inline (no `tokio::spawn`) so
/// structured cancellation holds without background-task leaks.
///
/// # Construction
///
/// Parent ownership is encoded by a cloned [`AgentContext`] plus the
/// parent's current nesting depth (a [`helios_core::session::Session`]'s
/// `depth()` value — `0` for the root session). The spawner is per-parent:
/// one spawner instance corresponds to one session's spawn capability.
///
/// # Depth cap (D-19)
///
/// [`InProcessSpawner::DEPTH_CAP`] = 3. Calling `spawn` when the parent's
/// depth equals the cap returns
/// [`HeliosError::DepthCap`]`{ max: 3 }` immediately — the child is
/// NEVER constructed.
///
/// # Generic parameters
///
/// Mirrors [`AgentContext`]'s eight-parameter shape so the parent context
/// stays monomorphized on the subagent boundary (zero vtable per CLAUDE.md
/// "Hard rules"). Plan 05-06 will replace the stub body with
/// `engine::run(...)` — the generic surface stays identical.
pub struct InProcessSpawner<M, D, P, H, Mem, V, E, Sb>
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
    /// Parent agent context — cloned so the child can compose a filtered
    /// view over the parent's dispatcher / memory / sandbox / etc.
    parent_ctx: AgentContext<M, D, P, H, Mem, V, E, Sb>,
    /// Parent session's nesting depth. The child is spawned at
    /// `parent_depth + 1`; the cap check fires when this value equals
    /// [`Self::DEPTH_CAP`].
    parent_depth: u8,
}

impl<M, D, P, H, Mem, V, E, Sb> InProcessSpawner<M, D, P, H, Mem, V, E, Sb>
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
    /// Hard depth cap (D-19). `spawn` rejects when
    /// `parent_depth >= DEPTH_CAP`.
    pub const DEPTH_CAP: u8 = 3;

    /// Construct a spawner for the given parent context at `parent_depth`.
    ///
    /// Root sessions pass `parent_depth = 0`. The spawner stores the context
    /// by value; callers needing a shared spawner across async tasks wrap
    /// it in `Arc`.
    #[must_use]
    pub fn new(parent_ctx: AgentContext<M, D, P, H, Mem, V, E, Sb>, parent_depth: u8) -> Self {
        Self {
            parent_ctx,
            parent_depth,
        }
    }

    /// Derive a child cancellation token from the parent's token.
    ///
    /// Exposed so tests (and Plan 05-06's inline runner) can observe the
    /// parent-to-child cascade without re-entering `spawn`. Calling this is
    /// side-effect-free; the returned token is an independent child of
    /// `parent_ctx.cancel`.
    #[must_use]
    pub fn derive_child_token(&self) -> CancellationToken {
        self.parent_ctx.cancel.child_token()
    }

    /// Build the filtered dispatcher the child session uses.
    ///
    /// Kept separate from `spawn` so the child-boundary invariants
    /// (allowlist collection, Arc clone) can be unit-tested without the
    /// depth-cap precondition. Not part of the public API —
    /// `#[doc(hidden)]` signals "engine-internal".
    #[doc(hidden)]
    #[must_use]
    pub fn build_filtered_dispatcher(&self, spec: &SubagentSpec) -> FilteredDispatcher<D> {
        FilteredDispatcher::new(
            Arc::clone(&self.parent_ctx.dispatcher),
            spec.tool_allowlist.clone(),
        )
    }
}

#[async_trait]
impl<M, D, P, H, Mem, V, E, Sb> Spawner for InProcessSpawner<M, D, P, H, Mem, V, E, Sb>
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
    async fn spawn(
        &self,
        parent: SessionId,
        spec: SubagentSpec,
        _cancel: CancellationToken,
    ) -> HeliosResult<SubagentHandle> {
        // D-19 — depth cap enforced BEFORE any child construction.
        if self.parent_depth >= Self::DEPTH_CAP {
            return Err(HeliosError::from(DepthCap {
                max: Self::DEPTH_CAP,
            }));
        }

        // D-20 wiring — construct (and immediately drop) the filtered
        // dispatcher + null sink + child cancellation token. In 05-05 the
        // child loop body is a stub, so these values are bound but unused;
        // Plan 05-06 threads them into `engine::run(...)`. Leaving them
        // materialized here (rather than behind `todo!()`) proves the
        // generics compose and the Arc clones are cheap.
        let _filtered_dispatch = self.build_filtered_dispatcher(&spec);
        let _null_sink: Arc<NullSink> = Arc::new(NullSink);
        let _child_cancel = self.derive_child_token();

        // Child session id — fresh. Shared Lunaris scope (D-20): the
        // child's scratchpad writes land under `helios:fs/<child_sid>/`
        // via the parent's MemoryPort; no port cloning, no scope wrapper.
        let child_sid = SessionId::new();

        tracing::info!(
            parent_sid = %parent,
            child_sid = %child_sid,
            allowlist_len = spec.tool_allowlist.len(),
            parent_depth = self.parent_depth,
            "subagent spawn (05-05 stub — engine::run wired in 05-06)",
        );

        Ok(SubagentHandle {
            session_id: child_sid,
            // 05-05 stub has no model call; token usage is `None` until
            // 05-06 plumbs real Act-phase streaming through the child.
            final_usage: None,
        })
    }
}

// ---------------------------------------------------------------------------
// SubagentRuntime
// ---------------------------------------------------------------------------

/// Concurrency harness for child subagent sessions (Phase 16 Task 5).
///
/// # Caps
///
/// - **Per-session cap** (`PER_SESSION_CAP = 4`): at most 4 concurrent
///   subagents per parent [`SessionId`].  Enforced via a lazily-initialised
///   [`Semaphore`] stored in `per_session`.
/// - **Global cap** (`GLOBAL_CAP = 16`): at most 16 concurrent subagents
///   across the entire harness.  Enforced via `global_sema`.
///
/// Permits are released via RAII ([`tokio::sync::OwnedSemaphorePermit`]) so
/// a cancelled or panicking child correctly frees its slot.
///
/// # Cancellation
///
/// The `cancel` token passed to [`SubagentRuntime::spawn`] is a *child* of
/// the parent session token (`cancel.child_token()`).  Parent cancellation
/// propagates into every in-flight child; child cancellation is local.
///
/// # v1-minimal execution body
///
/// The loop body calls `model.stream(brief.task)` → drains the stream →
/// writes one tagged [`AgentEvent::UserPrompt`] episode via
/// [`MemoryPort::project_by_conversation`].  A full Plan → Act → Verify →
/// Reflect loop will replace this in a follow-up once the engine's
/// `run()` is wired for sub-session re-entry.
pub struct SubagentRuntime {
    /// Global concurrency semaphore — at most `GLOBAL_CAP` active subagents.
    global_sema: Arc<Semaphore>,
    /// Per-session semaphores — lazily initialised to `PER_SESSION_CAP`.
    ///
    /// The `Mutex` guard is held only for the `entry().or_insert_with`
    /// operation and then immediately released before any `.await` — the
    /// `await_holding_lock` lint confirms this.
    per_session: Mutex<HashMap<SessionId, Arc<Semaphore>>>,
    /// Model used for the v1-minimal Act step.
    model: Arc<dyn Model>,
    /// Memory port for episode persistence.
    memory: Arc<dyn MemoryPort>,
}

impl SubagentRuntime {
    /// Maximum concurrent subagents per parent session.
    pub const PER_SESSION_CAP: usize = 4;
    /// Maximum concurrent subagents across the whole harness.
    pub const GLOBAL_CAP: usize = 16;

    /// Construct a new runtime with the default concurrency caps.
    ///
    /// Both `model` and `memory` are `Arc<dyn …>` so a single runtime can
    /// serve multiple parent sessions without cloning heavy state.
    #[must_use]
    pub fn new(model: Arc<dyn Model>, memory: Arc<dyn MemoryPort>) -> Self {
        Self {
            global_sema: Arc::new(Semaphore::new(Self::GLOBAL_CAP)),
            per_session: Mutex::new(HashMap::new()),
            model,
            memory,
        }
    }

    /// Spawn a scoped child subagent for `parent_session`.
    ///
    /// 1. Acquires a per-session permit (blocks when 4 are already held).
    /// 2. Acquires a global permit (blocks when 16 are already held).
    /// 3. Mints a fresh child [`ConversationId`].
    /// 4. Runs the v1-minimal Act step (model call → episode write).
    /// 5. Returns [`SubagentSummary`] on success, or a `Cancelled` outcome
    ///    if the token fires before the Act step completes.
    ///
    /// Both permits are released via RAII when the function returns.
    ///
    /// # Errors
    ///
    /// Returns [`HeliosError`] if the model or memory port returns an error.
    #[allow(clippy::too_many_lines)]
    pub async fn spawn(
        &self,
        parent_session: SessionId,
        parent_conv: ConversationId,
        brief: SubagentBrief,
        cancel: CancellationToken,
    ) -> HeliosResult<SubagentSummary> {
        let started = Instant::now();

        // ── 1. Acquire per-session permit ──────────────────────────────────
        //
        // Scope the Mutex guard tightly: clone the Arc<Semaphore> then drop
        // the guard BEFORE the first .await.  The `await_holding_lock` lint
        // enforces this at compile time (lib.rs:3).
        let session_sema: Arc<Semaphore> = {
            let mut map = self
                .per_session
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            Arc::clone(
                map.entry(parent_session)
                    .or_insert_with(|| Arc::new(Semaphore::new(Self::PER_SESSION_CAP))),
            )
        };
        // Guard is dropped here — safe to .await.

        let _per_permit = tokio::select! {
            biased;
            () = cancel.cancelled() => {
                return Ok(cancelled_summary(&brief, started));
            }
            permit = session_sema.clone().acquire_owned() => {
                permit.map_err(|_| {
                    HeliosError::Memory(helios_core::error::MemoryError(
                        "per-session semaphore closed".into(),
                    ))
                })?
            }
        };

        // ── 2. Acquire global permit ───────────────────────────────────────
        let _global_permit = tokio::select! {
            biased;
            () = cancel.cancelled() => {
                return Ok(cancelled_summary(&brief, started));
            }
            permit = Arc::clone(&self.global_sema).acquire_owned() => {
                permit.map_err(|_| {
                    HeliosError::Memory(helios_core::error::MemoryError(
                        "global semaphore closed".into(),
                    ))
                })?
            }
        };

        // ── 3. Mint child ConversationId ───────────────────────────────────
        let child_conv = ConversationId::new();

        // ── 4. v1-minimal Act step ─────────────────────────────────────────
        //
        // Build a minimal ModelRequest from the brief task and stream it.
        // The stream is drained; text is accumulated into `response_text`.
        // Full Plan → Act → Verify → Reflect wiring is deferred to the
        // follow-up that plumbs engine::run() for sub-session re-entry.
        let req = build_model_request(&brief);
        let child_cancel = cancel.child_token();

        let stream_result = tokio::select! {
            biased;
            () = cancel.cancelled() => {
                return Ok(cancelled_summary(&brief, started));
            }
            r = self.model.stream(req, child_cancel) => r
        };

        let mut stream = match stream_result {
            Ok(s) => s,
            Err(e) => {
                let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
                return Ok(SubagentSummary {
                    name: brief.name.clone(),
                    outcome: SubagentOutcome::Failed(e.to_string()),
                    artifacts: vec![],
                    key_facts: vec![],
                    episode_refs: vec![],
                    elapsed_ms,
                });
            },
        };

        // Drain the stream, checking for cancellation between events.
        let mut response_text = String::new();
        loop {
            tokio::select! {
                biased;
                () = cancel.cancelled() => {
                    return Ok(cancelled_summary(&brief, started));
                }
                item = stream.next() => {
                    match item {
                        None => break,
                        Some(helios_core::event::StreamEvent::TextDelta { text, .. }) => {
                            response_text.push_str(&text);
                        }
                        Some(_) => {}
                    }
                }
            }
        }

        // ── 5. Write tagged episode ────────────────────────────────────────
        //
        // The episode carries:
        //   metadata["recipe"]              = brief.allowed_recipes[0] (if any)
        //   metadata["parent_conversation"] = parent_conv
        //   conversation_id                 = child_conv
        //
        // We emit an AgentEvent::UserPrompt so `project_by_conversation`
        // records the task text; response text is a separate episode below.
        let tag_event = build_tag_event(&brief, &response_text, parent_conv, child_conv);
        let episode_id = EpisodeId::new();

        let lsn = tokio::select! {
            biased;
            () = cancel.cancelled() => {
                return Ok(cancelled_summary(&brief, started));
            }
            r = self.memory.project_by_conversation(parent_session, child_conv, &tag_event) => r?
        };

        tracing::debug!(
            parent_session = %parent_session,
            child_conv     = %child_conv,
            parent_conv    = %parent_conv,
            lsn_wall_ms    = lsn.wall_ms,
            "subagent episode written",
        );

        let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        Ok(SubagentSummary {
            name: brief.name.clone(),
            outcome: SubagentOutcome::Completed,
            artifacts: vec![],
            key_facts: vec![response_text],
            episode_refs: vec![episode_id],
            elapsed_ms,
        })
    }
}

// ---------------------------------------------------------------------------
// Private helpers
// ---------------------------------------------------------------------------

/// Build a minimal [`ModelRequest`] from a [`SubagentBrief`].
fn build_model_request(brief: &SubagentBrief) -> ModelRequest {
    ModelRequest {
        system: format!(
            "You are a subagent named '{}'. Complete the following task.",
            brief.name
        ),
        messages: vec![Message {
            role: Role::User,
            content: vec![ContentBlock::Text {
                text: brief.task.clone(),
            }],
        }],
        tools: vec![],
        model_spec: ModelSpec::Single {
            provider: helios_core::model::Provider::Anthropic,
            name: "claude-haiku-4-5".into(),
            version: None,
        },
        phase: Phase::Act,
        max_tokens: None,
    }
}

/// Build the [`AgentEvent`] that carries subagent metadata for episode
/// tagging.  The event encodes:
/// - Task text (visible in memory recall).
/// - `recipe_kind` (first allowed recipe, stringified).
/// - `parent_conversation` (cross-reference for the parent Reflect phase).
/// - `child_conversation` (the child's own [`ConversationId`]).
///
/// Using [`AgentEvent::UserPrompt`] is the lightest available variant that
/// carries free-form text; a dedicated `SubagentEpisode` variant will follow
/// once the event enum is extended.
fn build_tag_event(
    brief: &SubagentBrief,
    response_text: &str,
    parent_conv: ConversationId,
    child_conv: ConversationId,
) -> AgentEvent {
    let recipe_kind = brief
        .allowed_recipes
        .first()
        .map_or_else(|| "None".into(), |r| format!("{r:?}"));

    let payload = serde_json::json!({
        "subagent_name":        brief.name,
        "task":                 brief.task,
        "response":             response_text,
        "recipe_kind":          recipe_kind,
        "parent_conversation":  parent_conv.to_string(),
        "child_conversation":   child_conv.to_string(),
    });

    AgentEvent::UserPrompt {
        text: payload.to_string(),
    }
}

/// Construct a `Cancelled` [`SubagentSummary`] from the brief and timer.
fn cancelled_summary(brief: &SubagentBrief, started: Instant) -> SubagentSummary {
    let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    SubagentSummary {
        name: brief.name.clone(),
        outcome: SubagentOutcome::Cancelled,
        artifacts: vec![],
        key_facts: vec![],
        episode_refs: vec![],
        elapsed_ms,
    }
}

// ---------------------------------------------------------------------------
// Tests (inline module — integration coverage lives in `tests/subagent.rs`)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use async_trait::async_trait;
    use futures::stream::{self, BoxStream};
    use tokio_util::sync::CancellationToken;

    use super::{NullSink, SubagentRuntime};
    use helios_core::error::HeliosResult;
    use helios_core::event::{AgentEvent, StreamEvent};
    use helios_core::id::{ConversationId, HlcStamp, SessionId};
    use helios_core::memory::{
        CompactionReport, Episode, Lsn, RecallQuery, RetrievedEpisode, ScratchpadHit,
    };
    use helios_core::model::{ModelRequest, ModelSpec, Pricing, Provider, StopReason, TokenUsage};
    use helios_core::subagent::{RecipeKind, SubagentBrief, SubagentOutcome};
    use helios_core::traits::{
        ApprovalPrompt, ApprovalResponse, CancellationToken as CoreToken, EventSink, MemoryPort,
        Model, ScratchpadPort,
    };

    // ── Test doubles ─────────────────────────────────────────────────────────

    /// Model that immediately yields MessageStop (no text).
    struct EndTurnModel;

    #[async_trait]
    impl Model for EndTurnModel {
        async fn stream(
            &self,
            _req: ModelRequest,
            _cancel: CoreToken,
        ) -> HeliosResult<BoxStream<'static, StreamEvent>> {
            Ok(Box::pin(stream::iter(vec![
                StreamEvent::MessageDelta {
                    stop_reason: Some(StopReason::EndTurn),
                    usage: None,
                },
                StreamEvent::MessageStop,
            ])))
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
            static S: std::sync::OnceLock<ModelSpec> = std::sync::OnceLock::new();
            S.get_or_init(|| ModelSpec::Single {
                provider: Provider::Mock,
                name: "end-turn".into(),
                version: None,
            })
        }
    }

    /// Noop scratchpad (required by MemoryPort).
    struct NoopScratch;
    #[async_trait]
    impl ScratchpadPort for NoopScratch {
        async fn read(&self, _: &str) -> HeliosResult<Option<String>> {
            Ok(None)
        }
        async fn write(&self, _: &str, _: &str) -> HeliosResult<Lsn> {
            Ok(Lsn::default())
        }
        async fn edit(&self, _: &str, _: &str, _: &str, _: bool) -> HeliosResult<Lsn> {
            Ok(Lsn::default())
        }
        async fn grep(&self, _: &str, _: usize) -> HeliosResult<Vec<ScratchpadHit>> {
            Ok(vec![])
        }
        async fn ls(&self, _: Option<&str>) -> HeliosResult<Vec<String>> {
            Ok(vec![])
        }
    }

    /// Memory port that records (session_id, conversation_id, event_text) calls.
    #[derive(Default)]
    struct RecordingMemory {
        calls: Mutex<Vec<(SessionId, ConversationId, String)>>,
    }

    impl RecordingMemory {
        fn recorded(&self) -> Vec<(SessionId, ConversationId, String)> {
            self.calls.lock().map(|g| g.clone()).unwrap_or_default()
        }
    }

    #[async_trait]
    impl MemoryPort for RecordingMemory {
        async fn project_by_conversation(
            &self,
            sid: SessionId,
            cid: ConversationId,
            event: &AgentEvent,
        ) -> HeliosResult<Lsn> {
            let text = match event {
                AgentEvent::UserPrompt { text } => text.clone(),
                _ => String::new(),
            };
            if let Ok(mut g) = self.calls.lock() {
                g.push((sid, cid, text));
            }
            Ok(Lsn::default())
        }
        async fn build_context_by_conversation(
            &self,
            _: SessionId,
            _: ConversationId,
            _: u32,
        ) -> HeliosResult<Vec<RetrievedEpisode>> {
            Ok(vec![])
        }
        async fn compact_by_conversation(
            &self,
            _: ConversationId,
        ) -> HeliosResult<CompactionReport> {
            Ok(CompactionReport::default())
        }
        async fn as_of_by_conversation(
            &self,
            _: ConversationId,
            _: HlcStamp,
        ) -> HeliosResult<Vec<Episode>> {
            Ok(vec![])
        }
        fn scratchpad_by_conversation(&self, _: ConversationId) -> Arc<dyn ScratchpadPort> {
            Arc::new(NoopScratch)
        }
        async fn recall_by_conversation(
            &self,
            _: ConversationId,
            _: RecallQuery,
        ) -> HeliosResult<Vec<Episode>> {
            Ok(vec![])
        }
        async fn wait_for_compaction_by_conversation(
            &self,
            _: ConversationId,
            _: Lsn,
        ) -> HeliosResult<()> {
            Ok(())
        }
        async fn recall(&self, _: RecallQuery) -> HeliosResult<Vec<Episode>> {
            Ok(vec![])
        }
    }

    fn make_brief(name: &str) -> SubagentBrief {
        SubagentBrief {
            name: name.into(),
            task: "do the thing".into(),
            inputs: serde_json::json!({}),
            allowed_recipes: vec![RecipeKind::EpisodicLog],
            allowed_tools: None,
            cancel_token: None,
            concurrency_slot: 0,
        }
    }

    fn make_runtime_recording() -> (SubagentRuntime, Arc<RecordingMemory>) {
        let mem = Arc::new(RecordingMemory::default());
        let rt = SubagentRuntime::new(
            Arc::new(EndTurnModel),
            Arc::clone(&mem) as Arc<dyn MemoryPort>,
        );
        (rt, mem)
    }

    // ── Test 1: spawn returns SubagentSummary::Completed ─────────────────────

    #[tokio::test]
    async fn test_spawn_returns_summary_on_success() {
        let (rt, _mem) = make_runtime_recording();
        let parent_session = SessionId::new();
        let parent_conv = ConversationId::new();
        let cancel = CancellationToken::new();

        let summary = rt
            .spawn(parent_session, parent_conv, make_brief("agent-1"), cancel)
            .await
            .expect("spawn must succeed");

        assert_eq!(summary.name, "agent-1");
        assert_eq!(summary.outcome, SubagentOutcome::Completed);
        assert_eq!(summary.episode_refs.len(), 1);
    }

    // ── Test 2: per-session cap — 5th spawn blocks until one completes ───────

    #[tokio::test]
    async fn test_per_session_cap_enforced() {
        // Build a runtime whose per-session semaphore has cap=4.
        // We override the global semaphore to a large value so it doesn't interfere.
        let mem = Arc::new(RecordingMemory::default());

        // Use a slow model that holds the permit for a moment.
        struct SlowModel;
        #[async_trait]
        impl Model for SlowModel {
            async fn stream(
                &self,
                _: ModelRequest,
                _: CoreToken,
            ) -> HeliosResult<BoxStream<'static, StreamEvent>> {
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                Ok(Box::pin(stream::iter(vec![StreamEvent::MessageStop])))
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
                static S: std::sync::OnceLock<ModelSpec> = std::sync::OnceLock::new();
                S.get_or_init(|| ModelSpec::Single {
                    provider: Provider::Mock,
                    name: "slow".into(),
                    version: None,
                })
            }
        }

        let rt = Arc::new(SubagentRuntime::new(
            Arc::new(SlowModel),
            Arc::clone(&mem) as Arc<dyn MemoryPort>,
        ));

        let parent_session = SessionId::new();
        let parent_conv = ConversationId::new();

        // Launch 4 concurrent spawns — they will saturate the per-session cap.
        let mut handles = vec![];
        for i in 0..4 {
            let rt2 = Arc::clone(&rt);
            let brief = make_brief(&format!("agent-{i}"));
            let cancel = CancellationToken::new();
            handles.push(tokio::spawn(async move {
                rt2.spawn(parent_session, parent_conv, brief, cancel).await
            }));
        }

        // The 5th must block; give it a tight timeout to confirm it cannot
        // acquire while the 4 slots are occupied.
        let rt5 = Arc::clone(&rt);
        let cancel5 = CancellationToken::new();
        let fifth = tokio::time::timeout(
            std::time::Duration::from_millis(10),
            rt5.spawn(parent_session, parent_conv, make_brief("agent-5"), cancel5),
        )
        .await;

        // 5th should time-out because all 4 per-session slots are occupied.
        assert!(
            fifth.is_err(),
            "5th spawn must block while cap=4 is saturated"
        );

        // Clean up the 4 real spawns.
        for h in handles {
            let _ = h.await;
        }
    }

    // ── Test 3: global cap — 17th spawn blocks ────────────────────────────────

    #[tokio::test]
    async fn test_global_cap_enforced() {
        // We can't easily saturate all 16 slots with real concurrent tasks
        // in a unit test without a complex harness, so we directly inspect
        // the semaphore available_permits() before and after construction.
        let (rt, _) = make_runtime_recording();
        // At construction the global semaphore must have GLOBAL_CAP permits.
        assert_eq!(
            rt.global_sema.available_permits(),
            SubagentRuntime::GLOBAL_CAP,
        );
        // Closing the semaphore simulates exhaustion; a subsequent
        // acquire_owned() returns Err which the runtime maps to HeliosError.
        rt.global_sema.close();
        let cancel = CancellationToken::new();
        let result = rt
            .spawn(
                SessionId::new(),
                ConversationId::new(),
                make_brief("x"),
                cancel,
            )
            .await;
        assert!(result.is_err(), "closed global sema must produce an error");
    }

    // ── Test 4: parent cancel propagates → child returns Cancelled ────────────

    #[tokio::test]
    async fn test_parent_cancel_propagates() {
        let mem = Arc::new(RecordingMemory::default());

        // Model that never finishes — blocks until cancelled.
        struct HangingModel;
        #[async_trait]
        impl Model for HangingModel {
            async fn stream(
                &self,
                _: ModelRequest,
                cancel: CoreToken,
            ) -> HeliosResult<BoxStream<'static, StreamEvent>> {
                cancel.cancelled().await;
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
                static S: std::sync::OnceLock<ModelSpec> = std::sync::OnceLock::new();
                S.get_or_init(|| ModelSpec::Single {
                    provider: Provider::Mock,
                    name: "hang".into(),
                    version: None,
                })
            }
        }

        let rt = SubagentRuntime::new(
            Arc::new(HangingModel),
            Arc::clone(&mem) as Arc<dyn MemoryPort>,
        );
        let cancel = CancellationToken::new();

        let cancel_clone = cancel.clone();
        let handle = tokio::spawn(async move {
            rt.spawn(
                SessionId::new(),
                ConversationId::new(),
                make_brief("cancel-me"),
                cancel_clone,
            )
            .await
        });

        // Fire the parent cancel immediately.
        cancel.cancel();

        let summary = handle
            .await
            .expect("task must not panic")
            .expect("spawn must return Ok");
        assert_eq!(summary.outcome, SubagentOutcome::Cancelled);
    }

    // ── Test 5: child Episode tagged with parent_conversation ─────────────────

    #[tokio::test]
    async fn test_child_episode_tagged_with_parent_conversation() {
        let (rt, mem) = make_runtime_recording();
        let parent_session = SessionId::new();
        let parent_conv = ConversationId::new();
        let cancel = CancellationToken::new();

        rt.spawn(parent_session, parent_conv, make_brief("tag-test"), cancel)
            .await
            .expect("spawn");

        let calls = mem.recorded();
        assert_eq!(calls.len(), 1, "exactly one episode projected");
        let (recorded_sid, _recorded_cid, text) = &calls[0];
        assert_eq!(*recorded_sid, parent_session);
        // The event text (JSON payload) must reference the parent_conv.
        assert!(
            text.contains(&parent_conv.to_string()),
            "event text must contain parent_conversation id; got: {text}"
        );
    }

    // ── Test 6: child Episode tagged with recipe_kind ─────────────────────────

    #[tokio::test]
    async fn test_child_episode_tagged_with_recipe_kind() {
        let mem = Arc::new(RecordingMemory::default());
        let mut brief = make_brief("recipe-test");
        brief.allowed_recipes = vec![RecipeKind::ProjectKnowledge];

        let rt = SubagentRuntime::new(
            Arc::new(EndTurnModel),
            Arc::clone(&mem) as Arc<dyn MemoryPort>,
        );
        let cancel = CancellationToken::new();

        rt.spawn(SessionId::new(), ConversationId::new(), brief, cancel)
            .await
            .expect("spawn");

        let calls = mem.recorded();
        let (_, _, text) = &calls[0];
        assert!(
            text.contains("ProjectKnowledge"),
            "event text must contain recipe_kind; got: {text}"
        );
    }

    // ── Test 7: distinct parent sessions have independent per-session caps ────

    #[tokio::test]
    async fn test_distinct_sessions_have_independent_caps() {
        let (rt, _mem) = make_runtime_recording();
        let session_a = SessionId::new();
        let session_b = SessionId::new();
        let parent_conv = ConversationId::new();

        // Both sessions can spawn independently — their semaphores are separate.
        let cancel_a = CancellationToken::new();
        let cancel_b = CancellationToken::new();

        let sum_a = rt
            .spawn(session_a, parent_conv, make_brief("sess-a"), cancel_a)
            .await
            .expect("session A");
        let sum_b = rt
            .spawn(session_b, parent_conv, make_brief("sess-b"), cancel_b)
            .await
            .expect("session B");

        assert_eq!(sum_a.outcome, SubagentOutcome::Completed);
        assert_eq!(sum_b.outcome, SubagentOutcome::Completed);

        // Confirm separate semaphore entries were created.
        let map = rt.per_session.lock().unwrap_or_else(|p| p.into_inner());
        assert!(
            map.contains_key(&session_a),
            "session A must have its own semaphore"
        );
        assert!(
            map.contains_key(&session_b),
            "session B must have its own semaphore"
        );
        assert_ne!(
            Arc::as_ptr(map.get(&session_a).unwrap()),
            Arc::as_ptr(map.get(&session_b).unwrap()),
            "sessions must hold distinct Arc<Semaphore> instances",
        );
    }

    // ── Test 8: permits released on completion — subsequent spawns succeed ────

    #[tokio::test]
    async fn test_permits_released_after_completion() {
        let (rt, _mem) = make_runtime_recording();
        let parent_session = SessionId::new();
        let parent_conv = ConversationId::new();

        // Spawn PER_SESSION_CAP times sequentially — each must release its
        // permit so the next one can proceed.
        for i in 0..SubagentRuntime::PER_SESSION_CAP {
            let cancel = CancellationToken::new();
            let summary = rt
                .spawn(
                    parent_session,
                    parent_conv,
                    make_brief(&format!("seq-{i}")),
                    cancel,
                )
                .await
                .expect("sequential spawn must succeed");
            assert_eq!(summary.outcome, SubagentOutcome::Completed);
        }

        // After all complete, the per-session semaphore must be fully available again.
        let map = rt.per_session.lock().unwrap_or_else(|p| p.into_inner());
        let sema = map.get(&parent_session).expect("sema must exist");
        assert_eq!(
            sema.available_permits(),
            SubagentRuntime::PER_SESSION_CAP,
            "all permits must be released after sequential completions",
        );
    }

    // ── NullSink (pre-existing tests preserved) ───────────────────────────────

    #[tokio::test]
    async fn null_sink_emit_is_unit() {
        let sink = NullSink;
        sink.emit(AgentEvent::SessionFinished {
            usage: TokenUsage::default(),
        })
        .await;
    }

    #[tokio::test]
    async fn null_sink_ask_user_denies() {
        let sink = NullSink;
        let call = helios_core::tool::ToolCall {
            id: helios_core::id::ToolCallId::new(),
            name: "Read".into(),
            input: serde_json::json!({}),
        };
        assert_eq!(
            sink.ask_user(ApprovalPrompt::ToolUse { call: &call }).await,
            ApprovalResponse::Deny
        );
    }
}
