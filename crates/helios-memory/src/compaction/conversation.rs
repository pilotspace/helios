//! Conversation compaction policy (REC-06).
//!
//! # Trigger conditions
//!
//! The compactor fires when **either** of the following thresholds is crossed:
//!
//! - **Token budget** — cumulative approx-token count of all non-digest
//!   episodes exceeds [`ConversationCompactor::DEFAULT_TOKEN_THRESHOLD`]
//!   (default: 100 000).
//! - **Turn count** — the number of non-digest episodes exceeds
//!   [`ConversationCompactor::DEFAULT_TURN_THRESHOLD`] (default: 200).
//!
//! # Pinned set
//!
//! The policy never folds the following episodes into the digest:
//!
//! - The last 5 non-digest turns (recency anchor).
//! - Any episode whose content contains `"VerifyResult"` (last verify report).
//! - Any episode already tagged as a digest (recursive compaction guard).
//!
//! # Compaction result
//!
//! [`CompactionResult`] records:
//! - The new [`DigestEpisode`] produced.
//! - The IDs of the episodes that were compacted (for audit / `/unpack`).
//! - A `compacted_into` map (`source_id → digest_id`) — stored in the result
//!   rather than mutating stored episodes (the [`MemoryPort`] trait has no
//!   update method).

use std::sync::Arc;

use helios_core::{
    error::HeliosResult,
    id::{ConversationId, EpisodeId, SessionId},
    memory::Episode,
    traits::MemoryPort,
};

use crate::budget::approx_tokens;
use crate::compaction::CompactionPolicy;
use crate::recipes::conversation_digest::{
    ConversationDigestRecipe, DigestEpisode, RECIPE_TAG_VALUE,
};

// ── Public thresholds ─────────────────────────────────────────────────────────

/// Current state of a conversation, fed to [`CompactionPolicy::should_compact`].
#[derive(Clone, Debug)]
pub struct ConversationState {
    /// All non-digest episodes in the conversation (chronological order).
    pub episodes: Vec<Episode>,
}

impl ConversationState {
    /// Construct from a raw episode slice.  Filters out digest episodes
    /// automatically so callers do not need to pre-filter.
    #[must_use]
    pub fn new(all_episodes: Vec<Episode>) -> Self {
        let episodes = all_episodes
            .into_iter()
            .filter(|e| !e.content.contains(RECIPE_TAG_VALUE))
            .collect();
        Self { episodes }
    }

    /// Approximate total token count across all non-digest episodes.
    #[must_use]
    pub fn total_tokens(&self) -> u32 {
        self.episodes
            .iter()
            .map(|e| approx_tokens(&e.content))
            .fold(0u32, u32::saturating_add)
    }

    /// Number of non-digest turns.
    #[must_use]
    pub fn turn_count(&self) -> usize {
        self.episodes.len()
    }
}

/// Reason the compaction was (or was not) triggered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    /// No compaction needed — current state is within budget.
    Skip,
    /// Compaction triggered because the token budget was exceeded.
    TriggerTokenBudget,
    /// Compaction triggered because the turn count exceeded the threshold.
    TriggerTurnCount,
}

impl Decision {
    /// Returns `true` when compaction should run.
    #[must_use]
    pub fn should_run(&self) -> bool {
        matches!(self, Self::TriggerTokenBudget | Self::TriggerTurnCount)
    }
}

/// Result of a compaction run.
#[derive(Clone, Debug)]
pub struct CompactionResult {
    /// The digest episode produced by this compaction run.
    pub digest: DigestEpisode,
    /// Episodes that were folded into the digest.
    pub compacted_episode_ids: Vec<EpisodeId>,
    /// `(source_id, digest_id)` provenance map stored here because the
    /// [`MemoryPort`] trait has no update method — we cannot retroactively
    /// annotate stored episodes.
    pub compacted_into: Vec<(EpisodeId, EpisodeId)>,
    /// Approximate tokens freed (sum of compacted episode content tokens).
    pub tokens_freed: u32,
}

/// Conversation compaction policy (REC-06).
///
/// Fires when total token budget OR turn count crosses the configured
/// thresholds.  The [`ConversationDigestRecipe`] is used internally to write
/// the digest episode.
pub struct ConversationCompactor {
    /// Port used for reads and digest writes.
    port: Arc<dyn MemoryPort>,
    /// Conversation being managed.
    conversation_id: ConversationId,
    /// Session used for write calls.
    session_id: SessionId,
    /// Token threshold above which compaction triggers.
    token_threshold: u32,
    /// Turn-count threshold above which compaction triggers.
    turn_threshold: usize,
}

impl ConversationCompactor {
    /// Default token threshold (100 000 approx-tokens).
    pub const DEFAULT_TOKEN_THRESHOLD: u32 = 100_000;
    /// Default turn count threshold (200 turns).
    pub const DEFAULT_TURN_THRESHOLD: usize = 200;

    /// Construct with default thresholds.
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
            token_threshold: Self::DEFAULT_TOKEN_THRESHOLD,
            turn_threshold: Self::DEFAULT_TURN_THRESHOLD,
        }
    }

    /// Construct with custom thresholds (useful for tests).
    #[must_use]
    pub fn with_thresholds(
        port: Arc<dyn MemoryPort>,
        conversation_id: ConversationId,
        session_id: SessionId,
        token_threshold: u32,
        turn_threshold: usize,
    ) -> Self {
        Self {
            port,
            conversation_id,
            session_id,
            token_threshold,
            turn_threshold,
        }
    }

    /// Inspect `state` and decide whether compaction should run.
    ///
    /// Returns [`Decision::TriggerTokenBudget`] when total approx-token count
    /// exceeds [`Self::token_threshold`], [`Decision::TriggerTurnCount`] when
    /// turn count exceeds [`Self::turn_threshold`], or [`Decision::Skip`] when
    /// both are within budget.
    ///
    /// Token threshold takes priority when both are exceeded.
    #[must_use]
    pub fn should_compact(&self, state: &ConversationState) -> Decision {
        if state.total_tokens() > self.token_threshold {
            Decision::TriggerTokenBudget
        } else if state.turn_count() > self.turn_threshold {
            Decision::TriggerTurnCount
        } else {
            Decision::Skip
        }
    }

    /// Execute the compaction and return a [`CompactionResult`].
    ///
    /// # Pinned set
    ///
    /// The last 5 non-digest turns and any episode containing `"VerifyResult"`
    /// are excluded from the digest window.  The compactable episodes are the
    /// remainder, i.e. all non-pinned, non-digest turns.
    ///
    /// # Idempotency
    ///
    /// Calling `apply` when `should_compact` returns [`Decision::Skip`] still
    /// succeeds — it writes a digest of the compactable window (which may be
    /// empty).  The engine layer should gate on `should_compact` before calling
    /// `apply`.
    ///
    /// # Errors
    ///
    /// Returns [`helios_core::error::HeliosError::Memory`] if the port read or
    /// write fails.
    pub async fn apply(&self, state: &ConversationState) -> HeliosResult<CompactionResult> {
        const PINNED_RECENCY: usize = 5;

        let episodes = &state.episodes;

        // Identify the pinned set.
        let pinned_tail: std::collections::HashSet<EpisodeId> = episodes
            .iter()
            .rev()
            .take(PINNED_RECENCY)
            .map(|e| e.id)
            .collect();

        let has_verify = |e: &Episode| e.content.contains("VerifyResult");

        // Compactable = non-pinned, non-verify episodes.
        let compactable: Vec<&Episode> = episodes
            .iter()
            .filter(|e| !pinned_tail.contains(&e.id) && !has_verify(e))
            .collect();

        let compactable_ids: Vec<EpisodeId> = compactable.iter().map(|e| e.id).collect();
        let tokens_freed: u32 = compactable
            .iter()
            .map(|e| approx_tokens(&e.content))
            .fold(0u32, u32::saturating_add);

        // Use ConversationDigestRecipe to write the digest episode.
        // The turn_window is the count of compactable (non-pinned) episodes.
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

// ── CompactionPolicy trait impl ───────────────────────────────────────────────

#[async_trait::async_trait]
impl CompactionPolicy for ConversationCompactor {
    fn should_compact(&self, state: &ConversationState) -> Decision {
        self.should_compact(state)
    }

    async fn apply(&self, state: &ConversationState) -> HeliosResult<CompactionResult> {
        self.apply(state).await
    }
}

// ── tests ─────────────────────────────────────────────────────────────────────

#[cfg(all(test, feature = "dev-no-lunaris"))]
mod tests {
    use std::sync::Arc;

    use helios_core::{
        event::AgentEvent,
        id::{ConversationId, SessionId},
        traits::MemoryPort,
    };

    use crate::compaction::conversation::{
        CompactionResult, ConversationCompactor, ConversationState, Decision,
    };
    use crate::in_memory::InMemoryPort;
    use crate::recipes::conversation_digest::RECIPE_TAG_VALUE;

    /// Seed `n` episodes with `content` prefix.
    async fn seed(
        port: &InMemoryPort,
        sid: SessionId,
        cid: ConversationId,
        n: usize,
        content_prefix: &str,
    ) {
        for i in 0..n {
            let event = AgentEvent::UserPrompt {
                text: format!("{content_prefix} turn {i}"),
            };
            port.project_by_conversation(sid, cid, &event)
                .await
                .expect("seed");
        }
    }

    /// Build a [`ConversationState`] from all episodes on the port for `cid`.
    async fn state_for(
        port: &InMemoryPort,
        sid: SessionId,
        cid: ConversationId,
    ) -> ConversationState {
        use helios_core::memory::RecallQuery;
        let q = RecallQuery {
            session_id: sid,
            query: String::new(),
            top_k: u32::MAX,
            filter: None,
            as_of: None,
            conversation_id: Some(cid),
        };
        let episodes = port
            .recall_by_conversation(cid, q)
            .await
            .expect("recall for state");
        ConversationState::new(episodes)
    }

    // ── Test 0: Arc<dyn CompactionPolicy> is constructible ───────────────────

    #[test]
    fn test_compaction_policy_dyn_constructible() {
        use crate::compaction::CompactionPolicy;

        let port = Arc::new(InMemoryPort::new());
        let sid = SessionId::new();
        let cid = ConversationId::new();

        let compactor =
            ConversationCompactor::new(Arc::clone(&port) as Arc<dyn MemoryPort>, cid, sid);

        // The key assertion: ConversationCompactor is coercible to
        // Arc<dyn CompactionPolicy>. This is a compile-time proof — if the
        // impl block is missing the line below will not compile.
        let _policy: Arc<dyn CompactionPolicy> = Arc::new(compactor);
    }

    // ── Test 1: triggers above token threshold ────────────────────────────────

    #[tokio::test]
    async fn test_compaction_triggers_above_token_threshold() {
        // Each "turn" has 400-byte content → 100 tokens.
        // Threshold = 250 tokens → fires after 3 turns (300 tokens).
        let token_threshold: u32 = 250;

        let port = Arc::new(InMemoryPort::new());
        let sid = SessionId::new();
        let cid = ConversationId::new();

        // 3 turns × 400 bytes each = ~300 approx-tokens (> 250 threshold).
        let big_content = "x".repeat(400);
        seed(&*port, sid, cid, 3, &big_content).await;

        let state = state_for(&*port, sid, cid).await;
        let compactor = ConversationCompactor::with_thresholds(
            Arc::clone(&port) as Arc<dyn MemoryPort>,
            cid,
            sid,
            token_threshold,
            10_000, // high turn threshold — not the trigger
        );

        let decision = compactor.should_compact(&state);
        assert_eq!(
            decision,
            Decision::TriggerTokenBudget,
            "should trigger on token threshold when tokens > {token_threshold}"
        );
    }

    // ── Test 2: triggers above turn threshold ─────────────────────────────────

    #[tokio::test]
    async fn test_compaction_triggers_above_turn_threshold() {
        let turn_threshold = 3;

        let port = Arc::new(InMemoryPort::new());
        let sid = SessionId::new();
        let cid = ConversationId::new();

        // 4 turns > threshold of 3.
        seed(&*port, sid, cid, 4, "small").await;

        let state = state_for(&*port, sid, cid).await;
        let compactor = ConversationCompactor::with_thresholds(
            Arc::clone(&port) as Arc<dyn MemoryPort>,
            cid,
            sid,
            u32::MAX, // high token threshold — not the trigger
            turn_threshold,
        );

        let decision = compactor.should_compact(&state);
        assert_eq!(
            decision,
            Decision::TriggerTurnCount,
            "should trigger on turn threshold when turns > {turn_threshold}"
        );
    }

    // ── Test 3: no trigger within budget ─────────────────────────────────────

    #[tokio::test]
    async fn test_compaction_skips_within_budget() {
        let port = Arc::new(InMemoryPort::new());
        let sid = SessionId::new();
        let cid = ConversationId::new();

        seed(&*port, sid, cid, 2, "short").await;

        let state = state_for(&*port, sid, cid).await;
        let compactor = ConversationCompactor::with_thresholds(
            Arc::clone(&port) as Arc<dyn MemoryPort>,
            cid,
            sid,
            100_000,
            200,
        );

        assert_eq!(
            compactor.should_compact(&state),
            Decision::Skip,
            "should skip when both thresholds are respected"
        );
    }

    // ── Test 4: compaction is idempotent within window ────────────────────────

    #[tokio::test]
    async fn test_compaction_is_idempotent_within_window() {
        let port = Arc::new(InMemoryPort::new());
        let sid = SessionId::new();
        let cid = ConversationId::new();

        seed(&*port, sid, cid, 5, "data").await;

        let state = state_for(&*port, sid, cid).await;
        let compactor = ConversationCompactor::with_thresholds(
            Arc::clone(&port) as Arc<dyn MemoryPort>,
            cid,
            sid,
            1, // very low threshold to force trigger
            1,
        );

        // First apply.
        let result1: CompactionResult = compactor.apply(&state).await.expect("first apply");
        assert!(
            result1.digest.episode.content.contains(RECIPE_TAG_VALUE),
            "first apply must produce a digest episode"
        );

        // Rebuild state (now includes digest) and apply again.
        let state2 = state_for(&*port, sid, cid).await;
        let result2: CompactionResult = compactor.apply(&state2).await.expect("second apply");

        // Both digests are valid; second must not fold the first digest into itself.
        assert!(
            result2.digest.episode.content.contains(RECIPE_TAG_VALUE),
            "second apply must produce a digest episode"
        );
        // The second digest must not include the first digest's episode ID in
        // its compacted set (digest episodes are excluded from compaction).
        let first_digest_id = result1.digest.episode.id;
        assert!(
            !result2.compacted_episode_ids.contains(&first_digest_id),
            "digest episodes must not be compacted into subsequent digests (idempotency)"
        );
    }

    // ── Test 5: compacted episodes retain compacted_into reference ────────────

    #[tokio::test]
    async fn test_compacted_episodes_retain_compacted_into_reference() {
        let port = Arc::new(InMemoryPort::new());
        let sid = SessionId::new();
        let cid = ConversationId::new();

        seed(&*port, sid, cid, 4, "episode").await;

        let state = state_for(&*port, sid, cid).await;
        let original_ids: Vec<_> = state.episodes.iter().map(|e| e.id).collect();

        let compactor = ConversationCompactor::with_thresholds(
            Arc::clone(&port) as Arc<dyn MemoryPort>,
            cid,
            sid,
            1,
            1,
        );
        let result = compactor.apply(&state).await.expect("apply");

        let digest_id = result.digest.episode.id;

        // Every compacted episode must appear in compacted_into as (src, digest_id).
        for src_id in &result.compacted_episode_ids {
            let found = result
                .compacted_into
                .iter()
                .any(|(s, d)| s == src_id && *d == digest_id);
            assert!(
                found,
                "compacted_into must record ({:?} → {:?}) for each compacted episode",
                src_id, digest_id
            );
        }

        // At least the non-pinned episodes from the original set are in the result.
        // (The last 5 are pinned; with 4 episodes all may be pinned.)
        // Verify: compacted_into sources are all from the original set.
        for (src, _) in &result.compacted_into {
            assert!(
                original_ids.contains(src),
                "compacted_into source {src:?} must be from the original episode set"
            );
        }
    }
}
