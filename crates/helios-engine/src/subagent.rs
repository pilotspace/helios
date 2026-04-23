//! In-process subagent spawner — ENG-06 / CONTEXT D-19..D-21.
//!
//! Delivers [`InProcessSpawner`] (the default [`Spawner`] impl) plus the
//! subagent-local [`NullSink`]. Child sessions run **inline** (no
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

use std::sync::Arc;

use async_trait::async_trait;
use tokio_util::sync::CancellationToken;

use helios_core::error::{DepthCap, HeliosError, HeliosResult};
use helios_core::event::AgentEvent;
use helios_core::hook::SubagentSpec;
use helios_core::id::SessionId;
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
    pub fn new(
        parent_ctx: AgentContext<M, D, P, H, Mem, V, E, Sb>,
        parent_depth: u8,
    ) -> Self {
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
    pub fn build_filtered_dispatcher(
        &self,
        spec: &SubagentSpec,
    ) -> FilteredDispatcher<D> {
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
// Tests (inline module — integration coverage lives in `tests/subagent.rs`)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::NullSink;
    use helios_core::event::AgentEvent;
    use helios_core::model::TokenUsage;
    use helios_core::traits::{ApprovalPrompt, ApprovalResponse, EventSink};

    #[tokio::test]
    async fn null_sink_emit_is_unit() {
        let sink = NullSink;
        // `emit` returns `()`; the `.await` call site compiles only if the
        // trait method's signature is honored.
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
