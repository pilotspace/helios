//! `Session<S>` typestate — compile-time state machine for the four-phase
//! Plan → Act → Verify → Reflect loop.
//!
//! This module is the **compile-time** encoding of ROADMAP.md Phase 1 /
//! REQUIREMENTS.md CORE-03: illegal session-state transitions are rejected by
//! the type checker, not by a runtime panic / error. Nine states, twelve
//! self-consuming transition methods, two terminal states (`Cancelled`,
//! `Finished`) with no outgoing methods.
//!
//! # Shape
//!
//! - [`state`] — public module holding the nine unit-struct markers:
//!   [`state::Idle`], [`state::Planning`], [`state::Streaming`],
//!   [`state::AwaitingTool`], [`state::Verifying`], [`state::Reflecting`],
//!   [`state::Compacting`], [`state::Cancelled`], [`state::Finished`].
//! - `sealed` — **private** module exporting a crate-private `Sealed`
//!   super-trait that the markers implement. External crates cannot add
//!   markers because they cannot name `sealed::Sealed`.
//! - [`SessionState`] — public marker trait with blanket
//!   `impl<T: sealed::Sealed> SessionState for T`. Sealed by construction.
//! - [`Session`]`<S: SessionState>` — the handle itself. Generic parameter is
//!   the current state; transitions consume `self` and return a fresh
//!   `Session<NextState>`.
//!
//! # Safety posture (load-bearing — D-14)
//!
//! State transitions **never** use raw byte-level reinterpretation and
//! **never** use an `unsafe` block. The private `rebuild` helper copies
//! every field by value and swaps the zero-sized `PhantomData<S>` tag. Under
//! `#![forbid(unsafe_code)]` (set on the crate root) this is the only legal
//! implementation shape. See RESEARCH.md §7.4 for the historical blueprint's
//! misleading helper name and why Helios uses `rebuild` here.
//!
//! # Compile-fail coverage
//!
//! The `trybuild` harness at `tests/compile_fail.rs` pins forbidden
//! transitions (e.g. `Session::<Finished>::begin_stream()`, `.reflect()` from
//! `Idle`, implementing `SessionState` outside this crate). Each fixture has
//! a `.stderr` snapshot so silent rustc-diagnostic drift breaks CI loudly.

use std::marker::PhantomData;
use std::path::{Path, PathBuf};

use crate::id::{ConversationId, SessionId};
use crate::model::ModelSpec;
use crate::permission::PermissionMode;

/// Typestate markers — unit structs, one per session phase.
///
/// Each marker is `Copy + Clone + Debug` and lives in this public module so
/// downstream callers can name the fully-qualified state
/// (`Session<state::Planning>`) in type signatures. They cannot construct
/// a `Session<state::Planning>` from outside this module except via the
/// provided transition methods, because [`Session`]'s fields are private.
pub mod state {
    /// Initial state — the loop starts here. Produced by [`super::Session::new`].
    #[derive(Debug, Clone, Copy)]
    pub struct Idle;

    /// Planner model is composing / about to compose a plan.
    #[derive(Debug, Clone, Copy)]
    pub struct Planning;

    /// Model is streaming tokens back over SSE. Shared across Plan / Act /
    /// Reflect phases — differentiated at runtime via `ModelRequest::phase`,
    /// NOT by a separate `Acting` marker (see RESEARCH.md §7.1).
    #[derive(Debug, Clone, Copy)]
    pub struct Streaming;

    /// Stream ended with `tool_use` blocks queued; awaiting dispatcher.
    #[derive(Debug, Clone, Copy)]
    pub struct AwaitingTool;

    /// Verifier is running against the Act step's artifacts.
    #[derive(Debug, Clone, Copy)]
    pub struct Verifying;

    /// Planner is reviewing a `VerifyReport` to decide next action.
    #[derive(Debug, Clone, Copy)]
    pub struct Reflecting;

    /// Context is being consolidated (triggered by `MaxTokens`).
    #[derive(Debug, Clone, Copy)]
    pub struct Compacting;

    /// Terminal — session cancelled mid-flight. No outgoing transitions.
    #[derive(Debug, Clone, Copy)]
    pub struct Cancelled;

    /// Terminal — session finished normally. No outgoing transitions.
    #[derive(Debug, Clone, Copy)]
    pub struct Finished;
}

/// Sealing module — external crates cannot name `sealed::Sealed`, so they
/// cannot write `impl SessionState for SomeCustomMarker`. This is the
/// canonical Rust sealed-trait pattern (D-15).
mod sealed {
    /// Crate-private super-trait for [`super::SessionState`].
    pub trait Sealed {}

    impl Sealed for super::state::Idle {}
    impl Sealed for super::state::Planning {}
    impl Sealed for super::state::Streaming {}
    impl Sealed for super::state::AwaitingTool {}
    impl Sealed for super::state::Verifying {}
    impl Sealed for super::state::Reflecting {}
    impl Sealed for super::state::Compacting {}
    impl Sealed for super::state::Cancelled {}
    impl Sealed for super::state::Finished {}
}

/// Sealed marker trait — implemented only by the nine markers in [`state`].
///
/// External crates cannot `impl SessionState for MyType` because the
/// super-trait `sealed::Sealed` is not nameable outside `helios-core`. The
/// `seal_escape.rs` compile-fail fixture pins this at CI time.
pub trait SessionState: sealed::Sealed {}
impl<T: sealed::Sealed> SessionState for T {}

/// Session handle parameterized by its current state.
///
/// `Session<S>` carries the session's identity (`id`), working directory
/// (`cwd`), model spec (`model`), permission mode, optional parent session
/// (sub-agent lineage), sub-agent depth, turn counter, and a
/// zero-sized `PhantomData<S>` tag recording the current state.
///
/// Transitions consume `self` and return a fresh `Session<NextState>`. The
/// previous handle is moved; any code still holding it fails to compile
/// (Rust's move semantics enforce linearity at compile time).
///
/// The default state is [`state::Idle`] so `Session::new(...)` returns a
/// `Session<state::Idle>` without naming the generic explicitly.
///
/// # Constructors
///
/// - [`Session::new`] — full constructor accepting an explicit
///   [`ConversationId`]. Use when the caller already knows which
///   conversation this session belongs to.
/// - [`Session::new_solo`] — backward-compatible constructor that mints a
///   fresh [`ConversationId`] automatically. Use for standalone sessions
///   that are not part of a multi-session conversation.
#[derive(Debug, Clone)]
pub struct Session<S: SessionState = state::Idle> {
    id: SessionId,
    conversation_id: ConversationId,
    cwd: PathBuf,
    model: ModelSpec,
    permission_mode: PermissionMode,
    parent: Option<SessionId>,
    depth: u8,
    turn_idx: u32,
    _state: PhantomData<S>,
}

// --- Accessors available in every state -------------------------------------

/// Accessors available in every state — the session's identity and metadata
/// do not depend on the current phase.
impl<S: SessionState> Session<S> {
    /// Session identifier. Stable across transitions.
    #[inline]
    #[must_use]
    pub fn id(&self) -> SessionId {
        self.id
    }

    /// Zero-based turn counter. The engine increments this when a Streaming
    /// phase resolves back into Planning (either via Reflecting or directly
    /// from Compacting); the accessor is read-only.
    #[inline]
    #[must_use]
    pub fn turn_idx(&self) -> u32 {
        self.turn_idx
    }

    /// Sub-agent nesting depth. Root session is depth 0; a `Task` spawn
    /// increments by one. Engine enforces a maximum of 3 (`DepthCap` error).
    #[inline]
    #[must_use]
    pub fn depth(&self) -> u8 {
        self.depth
    }

    /// Working directory this session operates from. Borrowed to avoid a
    /// `PathBuf` clone on the hot path.
    #[inline]
    #[must_use]
    pub fn cwd(&self) -> &Path {
        &self.cwd
    }

    /// Current permission mode for this session.
    #[inline]
    #[must_use]
    pub fn permission_mode(&self) -> PermissionMode {
        self.permission_mode
    }

    /// Parent session id for sub-agents; `None` for the root session.
    #[inline]
    #[must_use]
    pub fn parent(&self) -> Option<SessionId> {
        self.parent
    }

    /// Conversation identifier. Groups one or more sessions that share a
    /// logical conversation thread. Stable across state transitions.
    #[inline]
    #[must_use]
    pub fn conversation_id(&self) -> ConversationId {
        self.conversation_id
    }

    /// Model spec backing this session. Borrowed; the string fields are owned.
    #[inline]
    #[must_use]
    pub fn model(&self) -> &ModelSpec {
        &self.model
    }
}

// --- Constructor ------------------------------------------------------------

impl Session<state::Idle> {
    /// Construct a fresh `Session<Idle>` with an explicit [`ConversationId`].
    ///
    /// Use this when the caller already knows which conversation thread this
    /// session belongs to (e.g. resuming a conversation or joining an
    /// existing multi-session thread).
    ///
    /// The session starts at `depth == 0`, `turn_idx == 0`, no parent, and
    /// [`PermissionMode::Default`]. Sub-agent spawning (which sets `parent`
    /// and `depth`) is the engine's responsibility and lives outside this
    /// module.
    #[inline]
    #[must_use]
    pub fn new(
        id: SessionId,
        conversation_id: ConversationId,
        model: ModelSpec,
        cwd: PathBuf,
    ) -> Self {
        Self {
            id,
            conversation_id,
            cwd,
            model,
            permission_mode: PermissionMode::Default,
            parent: None,
            depth: 0,
            turn_idx: 0,
            _state: PhantomData,
        }
    }

    /// Backward-compatible constructor that mints a fresh
    /// [`ConversationId`] automatically.
    ///
    /// Use for standalone sessions that are not part of a multi-session
    /// conversation. Equivalent to
    /// `Session::new(id, ConversationId::new_single_session(), model, cwd)`.
    #[inline]
    #[must_use]
    pub fn new_solo(id: SessionId, model: ModelSpec, cwd: PathBuf) -> Self {
        Self::new(id, ConversationId::new_single_session(), model, cwd)
    }

    /// Consume this `Session<Idle>` and yield a `Session<Planning>`.
    /// Loop entry point.
    #[inline]
    #[must_use]
    pub fn begin_planning(self) -> Session<state::Planning> {
        rebuild(self)
    }
}

// --- Planning ---------------------------------------------------------------

impl Session<state::Planning> {
    /// Issue a streaming model request; yields `Session<Streaming>`.
    #[inline]
    #[must_use]
    pub fn begin_stream(self) -> Session<state::Streaming> {
        rebuild(self)
    }
}

// --- Streaming (four outgoing edges) ---------------------------------------

impl Session<state::Streaming> {
    /// Stream ended with `tool_use` blocks queued. Await dispatcher.
    #[inline]
    #[must_use]
    pub fn await_tools(self) -> Session<state::AwaitingTool> {
        rebuild(self)
    }

    /// Stream ended with `stop_reason=EndTurn` and no tool-use blocks.
    /// Terminal.
    #[inline]
    #[must_use]
    pub fn finish(self) -> Session<state::Finished> {
        rebuild(self)
    }

    /// Cancellation token fired mid-stream. Terminal.
    #[inline]
    #[must_use]
    pub fn cancel(self) -> Session<state::Cancelled> {
        rebuild(self)
    }

    /// Provider reported `MaxTokens`; enter compaction.
    #[inline]
    #[must_use]
    pub fn begin_compact(self) -> Session<state::Compacting> {
        rebuild(self)
    }
}

// --- AwaitingTool -----------------------------------------------------------

impl Session<state::AwaitingTool> {
    /// Tool dispatch returned results; feed them back to the model.
    #[inline]
    #[must_use]
    pub fn resume(self) -> Session<state::Streaming> {
        rebuild(self)
    }

    /// Act phase step complete; hand artifacts to the verifier.
    #[inline]
    #[must_use]
    pub fn advance_to_verify(self) -> Session<state::Verifying> {
        rebuild(self)
    }
}

// --- Verifying --------------------------------------------------------------

impl Session<state::Verifying> {
    /// Verifier produced a `VerifyReport`; move to Reflecting.
    #[inline]
    #[must_use]
    pub fn reflect(self) -> Session<state::Reflecting> {
        rebuild(self)
    }
}

// --- Reflecting (two outgoing edges) ----------------------------------------

impl Session<state::Reflecting> {
    /// Report triggered plan revision; loop back to Planning.
    #[inline]
    #[must_use]
    pub fn revise_plan(self) -> Session<state::Planning> {
        rebuild(self)
    }

    /// Report clean + terminal condition satisfied; terminate.
    #[inline]
    #[must_use]
    pub fn finish(self) -> Session<state::Finished> {
        rebuild(self)
    }
}

// --- Compacting -------------------------------------------------------------

impl Session<state::Compacting> {
    /// Context rebuilt; resume Planning.
    #[inline]
    #[must_use]
    pub fn finish_compact(self) -> Session<state::Planning> {
        rebuild(self)
    }

    /// Reactive compaction finished; resume the interrupted Streaming phase
    /// without re-entering Planning. Used by the engine when the
    /// provider returns `StopReason::MaxTokens` mid-turn — after the
    /// consolidator's LSN is visible (via
    /// [`crate::traits::MemoryPort::wait_for_compaction`]) the engine
    /// re-issues the model stream with the rebuilt context (W3 scope).
    #[inline]
    #[must_use]
    pub fn resume_stream(self) -> Session<state::Streaming> {
        rebuild(self)
    }
}

// NOTE: `Session<state::Cancelled>` and `Session<state::Finished>` intentionally
// have NO `impl` blocks beyond the generic `Session<S>` accessors above. Any
// attempt to call a transition method on a terminal-state session fails with
// a "method not found" error at compile time. Pinned by the
// `cancelled_is_terminal.rs` and `finished_cannot_begin_stream.rs` compile-fail
// fixtures.

// --- Safe state rebuild (D-14) ---------------------------------------------

/// Rebuild a `Session` with a new state marker.
///
/// This is a **field-by-field copy** — every field of the incoming `Session<A>`
/// is moved into the outgoing `Session<B>`; the only thing that changes is
/// the zero-sized `PhantomData<S>` tag. No `unsafe` block, no raw byte-level
/// reinterpretation; under `#![forbid(unsafe_code)]` this struct rebuild is
/// the only legal shape.
///
/// Generic over the state markers `A` and `B` so every transition method
/// body reduces to a single line (`rebuild(self)`). The compiler inlines this
/// call and monomorphizes the copy away, so the runtime cost of a state
/// transition is zero (`PhantomData` is a ZST).
#[inline]
fn rebuild<A: SessionState, B: SessionState>(s: Session<A>) -> Session<B> {
    Session {
        id: s.id,
        conversation_id: s.conversation_id,
        cwd: s.cwd,
        model: s.model,
        permission_mode: s.permission_mode,
        parent: s.parent,
        depth: s.depth,
        turn_idx: s.turn_idx,
        _state: PhantomData,
    }
}

#[cfg(test)]
mod tests {
    use super::state::{
        AwaitingTool, Cancelled, Compacting, Finished, Idle, Planning, Reflecting, Streaming,
        Verifying,
    };
    use super::{Session, SessionState};
    use crate::id::SessionId;
    use crate::model::{ModelSpec, Provider};
    use crate::permission::PermissionMode;
    use std::path::PathBuf;

    /// Shared constructor for tests.
    fn mk_session() -> Session<Idle> {
        let spec = ModelSpec::Single {
            provider: Provider::Mock,
            name: "test-model".into(),
            version: None,
        };
        Session::new_solo(SessionId::new(), spec, PathBuf::from("/tmp/helios"))
    }

    #[test]
    fn test_idle_to_planning_to_streaming() {
        let s = mk_session();
        let original_id = s.id();
        let s: Session<Planning> = s.begin_planning();
        let s: Session<Streaming> = s.begin_stream();
        assert_eq!(
            s.turn_idx(),
            0,
            "turn_idx must not change during transition"
        );
        assert_eq!(s.depth(), 0);
        assert_eq!(s.id(), original_id, "id stable across transitions");
    }

    #[test]
    fn test_streaming_to_finish_terminal() {
        let s: Session<Finished> = mk_session().begin_planning().begin_stream().finish();
        // Accessors still work in the terminal state.
        assert_eq!(s.depth(), 0);
        assert_eq!(s.turn_idx(), 0);
    }

    #[test]
    fn test_streaming_to_cancel_terminal() {
        let s: Session<Cancelled> = mk_session().begin_planning().begin_stream().cancel();
        assert_eq!(s.depth(), 0);
    }

    #[test]
    fn test_accessors_in_every_state() {
        // Compile-check: every non-terminal state exposes id / depth / cwd /
        // turn_idx via the blanket impl.
        fn check<S: SessionState>(s: &Session<S>) -> (SessionId, u8, u32) {
            (s.id(), s.depth(), s.turn_idx())
        }

        let idle = mk_session();
        let (_, _, _) = check(&idle);

        let planning = idle.begin_planning();
        let (_, _, _) = check(&planning);

        let streaming = planning.begin_stream();
        let (_, _, _) = check(&streaming);

        let awaiting = streaming.await_tools();
        let (_, _, _) = check(&awaiting);

        let verifying = awaiting.advance_to_verify();
        let (_, _, _) = check(&verifying);

        let reflecting = verifying.reflect();
        let (_, _, _) = check(&reflecting);

        let _planning_again: Session<Planning> = reflecting.revise_plan();
    }

    #[test]
    fn test_full_loop_cycle() {
        // Idle -> Planning -> Streaming -> AwaitingTool -> Verifying ->
        // Reflecting -> Planning — the canonical single pass through the loop.
        let s: Session<Planning> = mk_session()
            .begin_planning()
            .begin_stream()
            .await_tools()
            .advance_to_verify()
            .reflect()
            .revise_plan();
        assert_eq!(s.depth(), 0);
        assert_eq!(s.turn_idx(), 0);
    }

    #[test]
    fn test_compact_path() {
        // Streaming -> Compacting -> Planning.
        let compacting: Session<Compacting> =
            mk_session().begin_planning().begin_stream().begin_compact();
        assert_eq!(compacting.depth(), 0);
        let planning: Session<Planning> = compacting.finish_compact();
        assert_eq!(planning.turn_idx(), 0);
    }

    #[test]
    fn test_reactive_compact_resume_stream_edge() {
        // W3: Streaming -> Compacting -> Streaming via resume_stream.
        // This is the reactive-compaction edge that preserves the in-flight
        // turn instead of re-entering Planning.
        let compacting: Session<Compacting> =
            mk_session().begin_planning().begin_stream().begin_compact();
        let resumed: Session<Streaming> = compacting.resume_stream();
        assert_eq!(resumed.turn_idx(), 0);
        assert_eq!(resumed.depth(), 0);
    }

    #[test]
    fn test_awaiting_tool_resume_path() {
        // AwaitingTool -> Streaming resume (tool dispatch returned).
        let s: Session<Streaming> = mk_session()
            .begin_planning()
            .begin_stream()
            .await_tools()
            .resume();
        assert_eq!(s.depth(), 0);
    }

    #[test]
    fn test_reflecting_to_finish_terminal() {
        // Reflecting -> Finished (report clean + terminal condition).
        let s: Session<Finished> = mk_session()
            .begin_planning()
            .begin_stream()
            .await_tools()
            .advance_to_verify()
            .reflect()
            .finish();
        assert_eq!(s.depth(), 0);
    }

    #[test]
    fn test_session_clone_preserves_id_and_metadata() {
        let s1: Session<Streaming> = mk_session().begin_planning().begin_stream();
        let s2 = s1.clone();
        assert_eq!(s1.id(), s2.id(), "clone must preserve session id");
        assert_eq!(s1.depth(), s2.depth());
        assert_eq!(s1.turn_idx(), s2.turn_idx());
        assert_eq!(s1.cwd(), s2.cwd());
        assert_eq!(s1.permission_mode(), PermissionMode::Default);
    }

    #[test]
    fn test_default_generic_is_idle() {
        // `Session` without generic args defaults to `Session<Idle>`.
        let _: Session = mk_session();
    }

    // ── ConversationId integration tests (Task 2 — Phase 17a) ──

    #[test]
    fn test_session_carries_conversation_id() {
        use crate::id::ConversationId;
        let spec = ModelSpec::Single {
            provider: Provider::Mock,
            name: "test-model".into(),
            version: None,
        };
        let cid = ConversationId::new();
        let s = Session::new(SessionId::new(), cid, spec, PathBuf::from("/tmp"));
        assert_eq!(s.conversation_id(), cid);
    }

    #[test]
    fn test_session_new_solo_mints_conversation_id() {
        let spec = ModelSpec::Single {
            provider: Provider::Mock,
            name: "test-model".into(),
            version: None,
        };
        let s1 = Session::new_solo(SessionId::new(), spec.clone(), PathBuf::from("/a"));
        let s2 = Session::new_solo(SessionId::new(), spec, PathBuf::from("/b"));
        // Each call mints a distinct ConversationId.
        assert_ne!(s1.conversation_id(), s2.conversation_id());
    }

    #[test]
    fn test_session_conversation_id_stable_across_transitions() {
        use crate::id::ConversationId;
        let spec = ModelSpec::Single {
            provider: Provider::Mock,
            name: "test-model".into(),
            version: None,
        };
        let cid = ConversationId::new();
        let s = Session::new(SessionId::new(), cid, spec, PathBuf::from("/tmp"));
        let s = s.begin_planning();
        assert_eq!(
            s.conversation_id(),
            cid,
            "conversation_id must survive Planning transition"
        );
        let s = s.begin_stream();
        assert_eq!(
            s.conversation_id(),
            cid,
            "conversation_id must survive Streaming transition"
        );
        let s = s.await_tools();
        assert_eq!(
            s.conversation_id(),
            cid,
            "conversation_id must survive AwaitingTool transition"
        );
        let s = s.advance_to_verify();
        assert_eq!(
            s.conversation_id(),
            cid,
            "conversation_id must survive Verifying transition"
        );
        let s = s.reflect();
        assert_eq!(
            s.conversation_id(),
            cid,
            "conversation_id must survive Reflecting transition"
        );
        let s = s.finish();
        assert_eq!(
            s.conversation_id(),
            cid,
            "conversation_id must survive Finished transition"
        );
    }

    #[test]
    fn test_session_is_send_and_sync() {
        // Compile-check: `Session<S>` must remain Send + Sync so it can
        // cross async boundaries.
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Session<Idle>>();
        assert_send_sync::<Session<Planning>>();
        assert_send_sync::<Session<Streaming>>();
        assert_send_sync::<Session<AwaitingTool>>();
        assert_send_sync::<Session<Verifying>>();
        assert_send_sync::<Session<Reflecting>>();
        assert_send_sync::<Session<Compacting>>();
        assert_send_sync::<Session<Cancelled>>();
        assert_send_sync::<Session<Finished>>();
    }
}
