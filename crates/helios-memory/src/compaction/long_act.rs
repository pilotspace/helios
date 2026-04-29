//! Long-running Act compaction policy (Phase 17b T6).
//!
//! # Purpose
//!
//! When an Act phase produces more than [`LongActCompactor::DEFAULT_THRESHOLD`]
//! tool-call episodes, intermediate tool I/O is expensive context to carry
//! forward. This policy compacts that window into a single
//! `ConversationDigest` episode preserving only the final outcome and key
//! decisions.
//!
//! # Trigger semantics
//!
//! `should_compact` counts only episodes whose metadata (or JSON content
//! payload) carries `"helios.phase" = "act"` — planning and reflect episodes
//! are not counted against the threshold. The compactor should be called
//! **after** the Verify phase completes for the Act window so that verify
//! episodes can be included in the pinned set.
//!
//! # Pinned set
//!
//! - The last Act episode (final outcome anchor) is always pinned and never
//!   folded into the digest.
//! - Any episode whose content contains `"VerifyResult"` is pinned.
//! - Any existing digest episode is excluded from compaction (idempotency).
//!
//! # Trait conformance
//!
//! [`LongActCompactor`] implements [`CompactionPolicy`], using
//! [`Decision::TriggerTurnCount`] to signal that the act-episode count
//! exceeded the configured threshold. The `should_compact` decision is
//! based on act-phase episode count only.

use std::sync::Arc;

use helios_core::{
    error::HeliosResult,
    id::{ConversationId, EpisodeId, SessionId},
    memory::Episode,
    traits::MemoryPort,
};

use crate::compaction::{CompactionPolicy, CompactionResult, ConversationState, Decision};
use crate::recipes::conversation_digest::{ConversationDigestRecipe, RECIPE_TAG_VALUE};

// ── Metadata key constants (mirrored from episodic_log — private there) ───────

const META_PHASE: &str = "helios.phase";

// ── LongActCompactor ──────────────────────────────────────────────────────────

/// Long-running Act compaction policy.
///
/// Fires when the number of Act-phase episodes in the conversation exceeds
/// [`Self::DEFAULT_THRESHOLD`]. Intermediate tool I/O is folded into a
/// `ConversationDigest`; the final Act episode and any `VerifyResult` episodes
/// are pinned.
pub struct LongActCompactor {
    /// Port used for reads and digest writes.
    port: Arc<dyn MemoryPort>,
    /// Conversation being managed.
    conversation_id: ConversationId,
    /// Session used for write calls.
    session_id: SessionId,
    /// Number of Act-phase episodes above which compaction triggers.
    threshold_tool_calls: usize,
}

impl LongActCompactor {
    /// Default Act-episode count threshold (50 tool-call episodes).
    pub const DEFAULT_THRESHOLD: usize = 50;

    /// Construct with the default threshold.
    #[must_use]
    pub fn new(
        port: Arc<dyn MemoryPort>,
        conversation_id: ConversationId,
        session_id: SessionId,
    ) -> Self {
        Self {
            port,
            conversation_id,
            session_id,
            threshold_tool_calls: Self::DEFAULT_THRESHOLD,
        }
    }

    /// Construct with a custom threshold (useful for tests).
    #[must_use]
    pub fn with_threshold(
        port: Arc<dyn MemoryPort>,
        conversation_id: ConversationId,
        session_id: SessionId,
        threshold_tool_calls: usize,
    ) -> Self {
        Self {
            port,
            conversation_id,
            session_id,
            threshold_tool_calls,
        }
    }

    /// Count Act-phase episodes in `state`, excluding existing digest episodes.
    fn act_episode_count(state: &ConversationState) -> usize {
        state.episodes.iter().filter(|e| is_act_episode(e)).count()
    }

    /// Core `should_compact` logic (exposed as `pub` so the trait delegation
    /// below does not double-dispatch through `dyn`).
    #[must_use]
    pub fn should_compact_inner(&self, state: &ConversationState) -> Decision {
        let act_count = Self::act_episode_count(state);
        if act_count > self.threshold_tool_calls {
            Decision::TriggerTurnCount
        } else {
            Decision::Skip
        }
    }

    /// Execute the compaction.
    ///
    /// Pins the last Act episode and any `VerifyResult` episodes; folds the
    /// rest of the Act window into a `ConversationDigest` episode.
    ///
    /// Calling `apply` when `should_compact` returns [`Decision::Skip`] still
    /// succeeds — it writes a digest of the compactable window (which may be
    /// empty). The engine layer should gate on `should_compact` before calling.
    ///
    /// # Errors
    ///
    /// Returns [`helios_core::error::HeliosError::Memory`] if port I/O fails.
    pub async fn apply_inner(&self, state: &ConversationState) -> HeliosResult<CompactionResult> {
        // Collect Act-phase episodes (excluding existing digests — already
        // filtered by ConversationState::new, but digest content check is belt +
        // suspenders here since ConversationState only filters on RECIPE_TAG_VALUE).
        let act_episodes: Vec<&Episode> = state
            .episodes
            .iter()
            .filter(|e| is_act_episode(e) && !is_digest_episode(e))
            .collect();

        // Pin the last Act episode (outcome anchor) and any VerifyResult episodes.
        let last_act_id: Option<EpisodeId> = act_episodes.last().map(|e| e.id);
        let has_verify = |e: &Episode| e.content.contains("VerifyResult");

        // Compactable = all Act-phase non-digest episodes except the pinned tail.
        let compactable: Vec<&Episode> = act_episodes
            .iter()
            .filter(|e| {
                let is_last = last_act_id == Some(e.id);
                !is_last && !has_verify(e)
            })
            .copied()
            .collect();

        let compactable_ids: Vec<EpisodeId> = compactable.iter().map(|e| e.id).collect();
        let tokens_freed: u32 = compactable
            .iter()
            .map(|e| crate::budget::approx_tokens(&e.content))
            .fold(0u32, u32::saturating_add);

        // Delegate digest write to ConversationDigestRecipe (consistent with
        // ConversationCompactor).
        let recipe = ConversationDigestRecipe::new(
            Arc::clone(&self.port),
            self.conversation_id,
            self.session_id,
        );
        let turn_window = compactable_ids.len().max(1);
        let digest = recipe.digest(turn_window).await?;

        let digest_id = digest.episode.id;
        let compacted_into: Vec<(EpisodeId, EpisodeId)> = compactable_ids
            .iter()
            .map(|&src| (src, digest_id))
            .collect();

        Ok(CompactionResult {
            digest,
            compacted_episode_ids: compactable_ids,
            compacted_into,
            tokens_freed,
        })
    }
}

// ── CompactionPolicy impl ─────────────────────────────────────────────────────

#[async_trait::async_trait]
impl CompactionPolicy for LongActCompactor {
    fn should_compact(&self, state: &ConversationState) -> Decision {
        self.should_compact_inner(state)
    }

    async fn apply(&self, state: &ConversationState) -> HeliosResult<CompactionResult> {
        self.apply_inner(state).await
    }
}

// ── Private helpers ───────────────────────────────────────────────────────────

/// Return `true` when `ep` carries `"helios.phase" = "act"`.
///
/// Checks the metadata map first (fast path), then tries parsing the content
/// directly as a JSON object (adapters that inject payload keys into content),
/// then tries unwrapping the `AgentEvent::UserPrompt` envelope
/// `{"UserPrompt":{"text":"<inner>"}}` and parsing the inner text as JSON.
/// This three-path check makes the helper work with both production adapters
/// (metadata injected) and the dev `InMemoryPort` stub (envelope-wrapped JSON).
fn is_act_episode(ep: &Episode) -> bool {
    // Fast path: metadata populated by adapters that inject JSON payload keys.
    if let Some(val) = ep.metadata.get(META_PHASE)
        && val.as_str() == Some("act")
    {
        return true;
    }
    // Second path: content is a flat JSON object with the phase field.
    if phase_from_json(&ep.content) == Some("act") {
        return true;
    }
    // Third path: content is an AgentEvent envelope {"UserPrompt":{"text":"<inner>"}}.
    // InMemoryPort wraps events via serde_json::to_string(event), producing this shape.
    if let Some(inner) = unwrap_user_prompt_text(&ep.content)
        && phase_from_json(&inner) == Some("act")
    {
        return true;
    }
    false
}

/// Extract `helios.phase` value from a flat JSON object string.
fn phase_from_json(content: &str) -> Option<&'static str> {
    let map = serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(content).ok()?;
    let phase_str = map.get(META_PHASE)?.as_str()?;
    match phase_str {
        "act" => Some("act"),
        "plan" => Some("plan"),
        "verify" => Some("verify"),
        "reflect" => Some("reflect"),
        _ => None,
    }
}

/// Unwrap `{"UserPrompt":{"text":"<inner>"}}` and return the inner text.
fn unwrap_user_prompt_text(content: &str) -> Option<String> {
    let map = serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(content).ok()?;
    map.get("UserPrompt")?
        .get("text")?
        .as_str()
        .map(str::to_owned)
}

/// Return `true` when `ep` content carries the `ConversationDigest` recipe tag
/// (belt + suspenders guard alongside `ConversationState::new` pre-filtering).
fn is_digest_episode(ep: &Episode) -> bool {
    ep.content.contains(RECIPE_TAG_VALUE)
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use async_trait::async_trait;
    use helios_core::{
        error::HeliosResult,
        event::AgentEvent,
        id::{ConversationId, EpisodeId, HlcStamp, SessionId},
        memory::{CompactionReport, Episode, Lsn, RecallQuery, RetrievedEpisode, ScratchpadHit},
        traits::{MemoryPort, ScratchpadPort},
    };

    use crate::compaction::conversation::{CompactionResult, ConversationState, Decision};
    use crate::compaction::long_act::LongActCompactor;
    use crate::recipes::conversation_digest::RECIPE_TAG_VALUE;

    // ── StubPort ──────────────────────────────────────────────────────────────
    // Stores episodes with conversation_id set correctly and injects JSON
    // payload keys into Episode.metadata — avoids InMemoryPort's two
    // limitations: no conversation isolation and UserPrompt envelope wrapping.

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
            // Store the inner text directly (not the envelope) and inject JSON
            // keys into metadata so phase detection fast-path works.
            let content = match event {
                AgentEvent::UserPrompt { text } => text.clone(),
                _ => format!("{event:?}"),
            };
            let mut metadata = serde_json::Map::new();
            if let Ok(payload) =
                serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&content)
            {
                for (k, v) in &payload {
                    metadata.insert(k.clone(), v.clone());
                }
            }
            let mut ctr = self.lsn_counter.lock().expect("lsn lock");
            *ctr += 1;
            let counter = *ctr as u32;
            drop(ctr);
            #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
            let wall_ms = chrono::Utc::now().timestamp_millis().max(0) as u64;
            let ep = Episode {
                id: EpisodeId::new(),
                source: format!("helios:transcript/{session_id}/user"),
                content,
                t_ref: None,
                hlc: HlcStamp::from_parts(wall_ms, counter, 0),
                conversation_id: Some(conversation_id),
                metadata,
            };
            self.episodes.lock().expect("episodes lock").push(ep);
            Ok(Lsn { wall_ms, counter })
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

    /// Write `n` Act-phase episodes to `port` for `(sid, cid)`.
    async fn seed_act_episodes(port: &StubPort, sid: SessionId, cid: ConversationId, n: usize) {
        for i in 0..n {
            let payload = serde_json::json!({
                "helios.recipe": "episodic_log",
                "helios.phase": "act",
                "content": format!("tool call result {i}"),
            });
            let event = AgentEvent::UserPrompt {
                text: payload.to_string(),
            };
            port.project_by_conversation(sid, cid, &event)
                .await
                .expect("seed act episode");
        }
    }

    /// Build a [`ConversationState`] from all episodes stored for `cid`.
    async fn state_for(port: &StubPort, cid: ConversationId) -> ConversationState {
        let query = RecallQuery {
            session_id: SessionId::new(), // unused by StubPort
            query: String::new(),
            top_k: u32::MAX,
            filter: None,
            as_of: None,
            conversation_id: Some(cid),
        };
        let episodes = port
            .recall_by_conversation(cid, query)
            .await
            .expect("recall for state");
        ConversationState::new(episodes)
    }

    // ── Test 1: triggers above threshold ─────────────────────────────────────

    #[tokio::test]
    async fn test_long_act_triggers_above_threshold() {
        let port = StubPort::new();
        let sid = SessionId::new();
        let cid = ConversationId::new();

        // threshold = 3; seed 4 act episodes → should trigger
        seed_act_episodes(&*port, sid, cid, 4).await;

        let state = state_for(&*port, cid).await;
        let compactor =
            LongActCompactor::with_threshold(Arc::clone(&port) as Arc<dyn MemoryPort>, cid, sid, 3);

        assert_eq!(
            compactor.should_compact_inner(&state),
            Decision::TriggerTurnCount,
            "must trigger when act episode count (4) > threshold (3)"
        );
    }

    // ── Test 2: last Act episode preserved (not in compacted_episode_ids) ────

    #[tokio::test]
    async fn test_long_act_leaves_outcome_episode_untouched() {
        let port = StubPort::new();
        let sid = SessionId::new();
        let cid = ConversationId::new();

        // 5 act episodes; threshold = 2 so compaction fires
        seed_act_episodes(&*port, sid, cid, 5).await;

        let state = state_for(&*port, cid).await;

        // Capture the last act episode id using the same helper as production.
        let last_act_id = state
            .episodes
            .iter()
            .filter(|e| super::is_act_episode(e))
            .last()
            .expect("at least one act episode")
            .id;

        let compactor =
            LongActCompactor::with_threshold(Arc::clone(&port) as Arc<dyn MemoryPort>, cid, sid, 2);
        let result: CompactionResult = compactor.apply_inner(&state).await.expect("apply");

        assert!(
            !result.compacted_episode_ids.contains(&last_act_id),
            "last Act episode must not be folded into the digest"
        );
    }

    // ── Test 3: compaction is idempotent ─────────────────────────────────────

    #[tokio::test]
    async fn test_long_act_idempotent() {
        let port = StubPort::new();
        let sid = SessionId::new();
        let cid = ConversationId::new();

        seed_act_episodes(&*port, sid, cid, 4).await;

        let compactor =
            LongActCompactor::with_threshold(Arc::clone(&port) as Arc<dyn MemoryPort>, cid, sid, 2);

        let state1 = state_for(&*port, cid).await;
        let r1: CompactionResult = compactor.apply_inner(&state1).await.expect("first apply");
        assert!(
            r1.digest.episode.content.contains(RECIPE_TAG_VALUE),
            "first apply produces a digest episode"
        );

        // Rebuild state — now includes the digest episode.
        let state2 = state_for(&*port, cid).await;
        let r2: CompactionResult = compactor.apply_inner(&state2).await.expect("second apply");

        // Second apply must not fold the first digest into a new digest.
        let first_digest_id = r1.digest.episode.id;
        assert!(
            !r2.compacted_episode_ids.contains(&first_digest_id),
            "digest episodes must never be recompacted (idempotency)"
        );
    }
}
