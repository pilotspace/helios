//! Subagent compaction policy (Phase 17b T6).
//!
//! # Purpose
//!
//! When a parent agent receives a [`SubagentSummary`], the child's full episode
//! trail is expensive context to keep in the parent's view. This compactor
//! replaces the child's episode trail (from the parent's perspective) with a
//! single `SubagentDigest` episode that carries the key facts, outcome, and a
//! reference to the child's [`ConversationId`]. The child episodes remain
//! queryable directly via the child [`ConversationId`]; only the parent
//! context collapses to a digest.
//!
//! # Trait design note
//!
//! [`SubagentCompactor`] does **not** implement [`CompactionPolicy`] — the
//! standard `should_compact(state) / apply(state)` protocol is state-observed,
//! but subagent compaction is event-triggered (a `SubagentSummary` arrives).
//! Its primary API is [`SubagentCompactor::compact_summary`].
//!
//! # Digest content format
//!
//! The episode written to the port is a JSON object:
//!
//! ```json
//! {
//!   "recipe": "SubagentDigest",
//!   "helios.episode_id": "ep_<ulid>",
//!   "parent_conversation": "<parent-conv-id>",
//!   "child_conversation": "<child-conv-id>",
//!   "subagent_name": "<name>",
//!   "outcome": "<Completed|Cancelled|Failed(...)>",
//!   "key_facts": ["...", "..."],
//!   "artifact_count": 3,
//!   "episode_ref_count": 12,
//!   "elapsed_ms": 1234
//! }
//! ```
//!
//! The `helios.episode_id` field carries the recipe-layer [`EpisodeId`] minted
//! locally before the write (mirrors the `EpisodicLog` pattern). Child episode
//! IDs are not inlined (they may be hundreds); callers who need them query the
//! child [`ConversationId`] directly.

use std::sync::Arc;

use helios_core::{
    error::{HeliosError, HeliosResult, MemoryError},
    event::AgentEvent,
    id::{ConversationId, EpisodeId, SessionId},
    subagent::{SubagentOutcome, SubagentSummary},
    traits::MemoryPort,
};

/// Canonical recipe tag stored in the content JSON for all `SubagentDigest`
/// episodes. Used as a quick-scan sentinel by callers.
pub const RECIPE_TAG_VALUE: &str = "SubagentDigest";

// ── SubagentCompactor ─────────────────────────────────────────────────────────

/// Subagent compaction: writes a single `SubagentDigest` episode in the
/// parent conversation context when a child agent terminates.
///
/// The child's full episode trail is preserved under the child
/// [`ConversationId`] — this compactor only adds a digest to the parent's
/// view, it never deletes.
pub struct SubagentCompactor {
    /// Port used for writes.
    port: Arc<dyn MemoryPort>,
    /// Session used for `project_by_conversation` write calls.
    session_id: SessionId,
}

impl SubagentCompactor {
    /// Construct a new compactor bound to the given port and session.
    #[must_use]
    pub fn new(port: Arc<dyn MemoryPort>, session_id: SessionId) -> Self {
        Self { port, session_id }
    }

    /// Write a single `SubagentDigest` episode in the parent conversation.
    ///
    /// # Arguments
    ///
    /// - `parent_conv` — the parent agent's [`ConversationId`]; the digest is
    ///   written here.
    /// - `child_conv` — the child agent's [`ConversationId`]; stored as a
    ///   reference so callers can query child episodes directly.
    /// - `summary` — the [`SubagentSummary`] returned by the child agent.
    ///
    /// # Returns
    ///
    /// The locally-minted [`EpisodeId`] embedded in the digest content. The
    /// port assigns its own internal ULID on ingest; the returned ID is the
    /// recipe-layer identity for caller correlation.
    ///
    /// # Errors
    ///
    /// Returns [`helios_core::error::HeliosError::Memory`] if the port write
    /// fails.
    pub async fn compact_summary(
        &self,
        parent_conv: ConversationId,
        child_conv: ConversationId,
        summary: &SubagentSummary,
    ) -> HeliosResult<EpisodeId> {
        // Mint a stable recipe-layer EpisodeId before the write (mirrors
        // EpisodicLog::record_phase pattern so callers get a stable ID).
        let episode_id = EpisodeId::new();

        let outcome_str = outcome_display(&summary.outcome);

        let payload = serde_json::json!({
            "recipe": RECIPE_TAG_VALUE,
            "helios.episode_id": episode_id.to_string(),
            "parent_conversation": parent_conv.to_string(),
            "child_conversation": child_conv.to_string(),
            "subagent_name": &summary.name,
            "outcome": outcome_str,
            "key_facts": &summary.key_facts,
            "artifact_count": summary.artifacts.len(),
            "episode_ref_count": summary.episode_refs.len(),
            "elapsed_ms": summary.elapsed_ms,
        });

        let content = serde_json::to_string(&payload).map_err(|e| {
            HeliosError::Memory(MemoryError(format!(
                "SubagentCompactor::compact_summary: failed to serialise payload: {e}"
            )))
        })?;

        let event = AgentEvent::UserPrompt { text: content };

        self.port
            .project_by_conversation(self.session_id, parent_conv, &event)
            .await
            .map_err(|e| {
                HeliosError::Memory(MemoryError(format!(
                    "SubagentCompactor::compact_summary: port write failed: {e}"
                )))
            })?;

        Ok(episode_id)
    }
}

// ── Private helpers ───────────────────────────────────────────────────────────

/// Produce a compact, human-readable label for `outcome` suitable for JSON
/// storage without pulling in `std::fmt::Debug` format noise.
fn outcome_display(outcome: &SubagentOutcome) -> String {
    match outcome {
        SubagentOutcome::Completed => "Completed".to_owned(),
        SubagentOutcome::Cancelled => "Cancelled".to_owned(),
        SubagentOutcome::Failed(msg) => format!("Failed: {msg}"),
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use async_trait::async_trait;
    use helios_core::{
        error::HeliosResult,
        event::AgentEvent,
        id::{ArtifactId, ConversationId, EpisodeId, HlcStamp, SessionId},
        memory::{CompactionReport, Episode, Lsn, RecallQuery, RetrievedEpisode, ScratchpadHit},
        subagent::{SubagentOutcome, SubagentSummary},
        traits::{MemoryPort, ScratchpadPort},
    };

    use crate::compaction::subagent::{RECIPE_TAG_VALUE, SubagentCompactor};

    // ── StubPort ──────────────────────────────────────────────────────────────
    // Stores the UserPrompt text directly as content (not the AgentEvent
    // envelope) and filters recall_by_conversation on conversation_id.
    // This gives real conversation isolation, matching Lunaris semantics.

    #[derive(Debug, Default)]
    struct StubPort {
        episodes: Mutex<Vec<Episode>>,
        lsn_counter: Mutex<u64>,
    }

    impl StubPort {
        fn new() -> Arc<Self> {
            Arc::new(Self::default())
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
        async fn grep(&self, _pattern: &str, _k: usize) -> HeliosResult<Vec<ScratchpadHit>> {
            Ok(vec![])
        }
        async fn ls(&self, _prefix: Option<&str>) -> HeliosResult<Vec<String>> {
            Ok(vec![])
        }
    }

    #[async_trait]
    impl MemoryPort for StubPort {
        async fn project_by_conversation(
            &self,
            session_id: SessionId,
            conversation_id: ConversationId,
            event: &AgentEvent,
        ) -> HeliosResult<Lsn> {
            let content = match event {
                AgentEvent::UserPrompt { text } => text.clone(),
                _ => format!("{event:?}"),
            };
            let mut ctr = self.lsn_counter.lock().expect("lsn lock");
            *ctr += 1;
            let wall_ms = *ctr;
            drop(ctr);
            let ep = Episode {
                id: EpisodeId::new(),
                source: format!("helios:transcript/{session_id}/user"),
                content,
                t_ref: None,
                hlc: HlcStamp::from_parts(wall_ms, 0, 0),
                conversation_id: Some(conversation_id),
                metadata: serde_json::Map::new(),
            };
            self.episodes.lock().expect("episodes lock").push(ep);
            Ok(Lsn {
                wall_ms,
                counter: 0,
            })
        }

        async fn build_context_by_conversation(
            &self,
            _session_id: SessionId,
            _conversation_id: ConversationId,
            _budget_tokens: u32,
        ) -> HeliosResult<Vec<RetrievedEpisode>> {
            Ok(vec![])
        }

        async fn compact_by_conversation(
            &self,
            _conversation_id: ConversationId,
        ) -> HeliosResult<CompactionReport> {
            Ok(CompactionReport::default())
        }

        async fn as_of_by_conversation(
            &self,
            conversation_id: ConversationId,
            hlc: HlcStamp,
        ) -> HeliosResult<Vec<Episode>> {
            let eps = self.episodes.lock().expect("lock");
            Ok(eps
                .iter()
                .filter(|e| e.conversation_id == Some(conversation_id) && e.hlc <= hlc)
                .cloned()
                .collect())
        }

        fn scratchpad_by_conversation(
            &self,
            _conversation_id: ConversationId,
        ) -> Arc<dyn ScratchpadPort> {
            Arc::new(NoopScratchpad)
        }

        async fn recall_by_conversation(
            &self,
            conversation_id: ConversationId,
            _query: RecallQuery,
        ) -> HeliosResult<Vec<Episode>> {
            let eps = self.episodes.lock().expect("recall lock");
            Ok(eps
                .iter()
                .filter(|e| e.conversation_id == Some(conversation_id))
                .cloned()
                .collect())
        }

        async fn wait_for_compaction_by_conversation(
            &self,
            _conversation_id: ConversationId,
            _lsn: Lsn,
        ) -> HeliosResult<()> {
            Ok(())
        }

        async fn recall(&self, _query: RecallQuery) -> HeliosResult<Vec<Episode>> {
            let eps = self.episodes.lock().expect("recall lock");
            Ok(eps.to_vec())
        }
    }

    // ── Helpers ───────────────────────────────────────────────────────────────

    fn make_summary(name: &str, outcome: SubagentOutcome) -> SubagentSummary {
        SubagentSummary {
            name: name.to_owned(),
            outcome,
            artifacts: vec![ArtifactId::new()],
            key_facts: vec!["resolved ambiguity in module X".to_owned()],
            episode_refs: vec![EpisodeId::new(), EpisodeId::new()],
            elapsed_ms: 500,
        }
    }

    async fn recall_for_conv(
        port: &StubPort,
        cid: ConversationId,
    ) -> Vec<helios_core::memory::Episode> {
        let q = RecallQuery {
            session_id: SessionId::new(), // unused by StubPort
            query: String::new(),
            top_k: u32::MAX,
            filter: None,
            as_of: None,
            conversation_id: Some(cid),
        };
        port.recall_by_conversation(cid, q).await.expect("recall")
    }

    // ── Test 4: writes a single digest episode in the parent conversation ─────

    #[tokio::test]
    async fn test_subagent_writes_single_digest_in_parent() {
        let port = StubPort::new();
        let sid = SessionId::new();
        let parent_conv = ConversationId::new();
        let child_conv = ConversationId::new();

        let compactor = SubagentCompactor::new(Arc::clone(&port) as Arc<dyn MemoryPort>, sid);
        let summary = make_summary("child-a", SubagentOutcome::Completed);

        compactor
            .compact_summary(parent_conv, child_conv, &summary)
            .await
            .expect("compact_summary");

        let parent_episodes = recall_for_conv(&*port, parent_conv).await;
        assert_eq!(
            parent_episodes.len(),
            1,
            "exactly one digest episode must be written in the parent conversation"
        );

        let ep = &parent_episodes[0];
        assert!(
            ep.content.contains(RECIPE_TAG_VALUE),
            "episode must carry SubagentDigest recipe tag; content: {}",
            ep.content
        );
    }

    // ── Test 5: digest carries child_conversation reference ───────────────────

    #[tokio::test]
    async fn test_subagent_digest_preserves_child_conversation_reference() {
        let port = StubPort::new();
        let sid = SessionId::new();
        let parent_conv = ConversationId::new();
        let child_conv = ConversationId::new();

        let compactor = SubagentCompactor::new(Arc::clone(&port) as Arc<dyn MemoryPort>, sid);
        let summary = make_summary("child-b", SubagentOutcome::Completed);

        compactor
            .compact_summary(parent_conv, child_conv, &summary)
            .await
            .expect("compact_summary");

        let parent_episodes = recall_for_conv(&*port, parent_conv).await;
        assert_eq!(parent_episodes.len(), 1, "must have exactly one digest");
        let ep = &parent_episodes[0];

        let payload: serde_json::Value =
            serde_json::from_str(&ep.content).expect("parse digest content as JSON");

        let child_conv_str = child_conv.to_string();
        let parent_conv_str = parent_conv.to_string();

        assert_eq!(
            payload["child_conversation"].as_str(),
            Some(child_conv_str.as_str()),
            "digest must reference the child ConversationId"
        );
        assert_eq!(
            payload["parent_conversation"].as_str(),
            Some(parent_conv_str.as_str()),
            "digest must reference the parent ConversationId"
        );
    }

    // ── Test 6: child episodes remain queryable via child ConversationId ──────

    #[tokio::test]
    async fn test_child_episodes_still_queryable_after_compaction() {
        let port = StubPort::new();
        let sid = SessionId::new();
        let parent_conv = ConversationId::new();
        let child_conv = ConversationId::new();

        // Seed two child episodes directly under child_conv.
        for i in 0..2u8 {
            let event = AgentEvent::UserPrompt {
                text: format!("child episode {i}"),
            };
            port.project_by_conversation(sid, child_conv, &event)
                .await
                .expect("seed child episode");
        }

        // Run compaction — writes 1 digest into parent_conv only.
        let compactor = SubagentCompactor::new(Arc::clone(&port) as Arc<dyn MemoryPort>, sid);
        let summary = make_summary("child-c", SubagentOutcome::Completed);
        compactor
            .compact_summary(parent_conv, child_conv, &summary)
            .await
            .expect("compact_summary");

        // Child episodes must still be fully queryable via child_conv.
        let child_episodes = recall_for_conv(&*port, child_conv).await;
        assert_eq!(
            child_episodes.len(),
            2,
            "child episodes must be unaffected by parent-side compaction"
        );

        // Parent must have exactly 1 episode (the digest).
        let parent_episodes = recall_for_conv(&*port, parent_conv).await;
        assert_eq!(
            parent_episodes.len(),
            1,
            "parent must have exactly 1 digest episode, not the child's raw episodes"
        );
    }
}
