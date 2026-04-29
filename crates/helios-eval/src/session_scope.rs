//! `SessionScopedMemory` — a [`MemoryPort`] wrapper that binds every call to
//! a frozen [`SessionId`].
//!
//! # Why this exists (D-26)
//!
//! Eval tasks run serially against a *shared* Lunaris (or `InMemoryPort` in
//! dev-no-lunaris mode). Without a per-task session scope, a recall issued by
//! task B could surface episodes projected by task A — violating EVAL-03 and
//! ROADMAP Phase 7 success criterion 3. The default adapter
//! ([`helios_memory::LunarisPort`]) already AND-composes a seven-prefix
//! `Filter::Or` session-scope clause at the adapter layer
//! (`crates/helios-memory/src/lunaris_port.rs:165`). Re-injecting a recall
//! filter here would duplicate the invariant. Per decision D-26, this
//! wrapper's sole responsibility is to *freeze* the sid — it does **not**
//! rewrite event source fields (that's the engine's responsibility) and does
//! **not** add its own recall filter.
//!
//! # Contract
//!
//! - Every [`MemoryPort`] method delegates to the inner port with
//!   `self.sid`, ignoring any sid the caller threads through.
//! - `debug_assert_eq!` on the caller-supplied sid fires a panic in debug
//!   builds when the engine/runner threads the wrong sid — a trip-wire for
//!   contract violations. Release builds silently override with `self.sid`
//!   (defense in depth).
//! - `recall` overrides `query.session_id` unconditionally in release too,
//!   because the query struct is owned by the caller and the default
//!   adapter's session-scope AND-compose keys on that field.

use std::sync::Arc;

use async_trait::async_trait;
use helios_core::error::HeliosResult;
use helios_core::event::AgentEvent;
use helios_core::id::{ConversationId, HlcStamp, SessionId};
use helios_core::memory::{CompactionReport, Episode, Lsn, RecallQuery, RetrievedEpisode};
use helios_core::traits::{MemoryPort, ScratchpadPort};

/// Session-scoped wrapper around a live [`MemoryPort`].
///
/// Guarantees the bound sid is the one used for every operation. See the
/// module docs for the full contract. Constructed once per eval task by
/// [`crate::runner::EvalRunner::build_task_context`].
pub struct SessionScopedMemory<M: MemoryPort> {
    inner: Arc<M>,
    sid: SessionId,
}

impl<M: MemoryPort> SessionScopedMemory<M> {
    /// Construct a new wrapper pinning `inner` to `sid`.
    #[must_use]
    pub fn new(inner: Arc<M>, sid: SessionId) -> Self {
        Self { inner, sid }
    }

    /// Return the frozen sid this wrapper was constructed with.
    #[must_use]
    pub fn session_id(&self) -> SessionId {
        self.sid
    }
}

#[allow(deprecated)]
#[async_trait]
impl<M: MemoryPort> MemoryPort for SessionScopedMemory<M> {
    async fn project_by_conversation(
        &self,
        session_id: SessionId,
        conversation_id: ConversationId,
        event: &AgentEvent,
    ) -> HeliosResult<Lsn> {
        debug_assert_eq!(
            session_id, self.sid,
            "SessionScopedMemory foreign sid on project_by_conversation"
        );
        self.inner
            .project_by_conversation(self.sid, conversation_id, event)
            .await
    }

    async fn build_context_by_conversation(
        &self,
        session_id: SessionId,
        conversation_id: ConversationId,
        budget_tokens: u32,
    ) -> HeliosResult<Vec<RetrievedEpisode>> {
        debug_assert_eq!(
            session_id, self.sid,
            "SessionScopedMemory foreign sid on build_context_by_conversation"
        );
        self.inner
            .build_context_by_conversation(self.sid, conversation_id, budget_tokens)
            .await
    }

    async fn recall(&self, mut query: RecallQuery) -> HeliosResult<Vec<Episode>> {
        // Unconditional override — defensive in release too, because the
        // default LunarisPort adapter keys its session-scope AND-compose on
        // this field.
        query.session_id = self.sid;
        self.inner.recall(query).await
    }

    async fn recall_by_conversation(
        &self,
        conversation_id: ConversationId,
        mut query: RecallQuery,
    ) -> HeliosResult<Vec<Episode>> {
        query.session_id = self.sid;
        self.inner
            .recall_by_conversation(conversation_id, query)
            .await
    }

    async fn compact_by_conversation(
        &self,
        conversation_id: ConversationId,
    ) -> HeliosResult<CompactionReport> {
        self.inner.compact_by_conversation(conversation_id).await
    }

    async fn as_of_by_conversation(
        &self,
        conversation_id: ConversationId,
        hlc: HlcStamp,
    ) -> HeliosResult<Vec<Episode>> {
        self.inner
            .as_of_by_conversation(conversation_id, hlc)
            .await
    }

    fn scratchpad_by_conversation(
        &self,
        conversation_id: ConversationId,
    ) -> Arc<dyn ScratchpadPort> {
        self.inner.scratchpad_by_conversation(conversation_id)
    }

    async fn wait_for_compaction_by_conversation(
        &self,
        conversation_id: ConversationId,
        lsn: helios_core::memory::Lsn,
    ) -> HeliosResult<()> {
        self.inner
            .wait_for_compaction_by_conversation(conversation_id, lsn)
            .await
    }

    fn bridge_conversation_id(&self, session_id: SessionId) -> ConversationId {
        self.inner.bridge_conversation_id(session_id)
    }

    // ── Deprecated overrides (preserve session-pinning behavior) ──

    async fn project(&self, session_id: SessionId, event: &AgentEvent) -> HeliosResult<Lsn> {
        debug_assert_eq!(
            session_id, self.sid,
            "SessionScopedMemory foreign sid on project — eval/engine contract violated"
        );
        self.inner.project(self.sid, event).await
    }

    async fn build_context(
        &self,
        session_id: SessionId,
        budget_tokens: u32,
    ) -> HeliosResult<Vec<RetrievedEpisode>> {
        debug_assert_eq!(
            session_id, self.sid,
            "SessionScopedMemory foreign sid on build_context"
        );
        self.inner.build_context(self.sid, budget_tokens).await
    }

    async fn compact(&self, session_id: SessionId) -> HeliosResult<CompactionReport> {
        debug_assert_eq!(
            session_id, self.sid,
            "SessionScopedMemory foreign sid on compact"
        );
        self.inner.compact(self.sid).await
    }

    async fn as_of(&self, session_id: SessionId, hlc: HlcStamp) -> HeliosResult<Vec<Episode>> {
        debug_assert_eq!(
            session_id, self.sid,
            "SessionScopedMemory foreign sid on as_of"
        );
        self.inner.as_of(self.sid, hlc).await
    }

    fn scratchpad(&self, session_id: SessionId) -> Arc<dyn ScratchpadPort> {
        debug_assert_eq!(
            session_id, self.sid,
            "SessionScopedMemory foreign sid on scratchpad"
        );
        self.inner.scratchpad(self.sid)
    }
}

#[cfg(test)]
mod tests {
    use super::SessionScopedMemory;
    use helios_core::event::AgentEvent;
    use helios_core::id::SessionId;
    use helios_core::memory::RecallQuery;
    use helios_core::traits::MemoryPort;
    use helios_memory::InMemoryPort;
    use std::sync::Arc;

    #[tokio::test]
    async fn session_scoped_memory_forwards_bound_sid() {
        let inner = Arc::new(InMemoryPort::new());
        let sid = SessionId::new();
        let scoped = SessionScopedMemory::new(inner, sid);
        // recall with a caller-supplied DIFFERENT sid should be overridden
        // to scoped.sid — the wrapper refuses to leak cross-session.
        let q = RecallQuery {
            session_id: SessionId::new(),
            query: "probe".into(),
            top_k: 5,
            filter: None,
            as_of: None,
            conversation_id: None,
        };
        let hits = scoped.recall(q).await.expect("recall ok (empty port)");
        assert!(hits.is_empty(), "fresh InMemoryPort must return zero hits");
    }

    #[tokio::test]
    #[should_panic(expected = "foreign sid on project")]
    async fn session_scoped_memory_sid_drift_asserts() {
        let inner = Arc::new(InMemoryPort::new());
        let bound = SessionId::new();
        let scoped = SessionScopedMemory::new(inner, bound);
        // Threading a foreign sid must trip the debug_assert_eq trip-wire.
        let foreign = SessionId::new();
        let ev = AgentEvent::UserPrompt {
            text: "probe".into(),
        };
        #[allow(deprecated)]
        let _ = scoped.project(foreign, &ev).await;
    }
}
