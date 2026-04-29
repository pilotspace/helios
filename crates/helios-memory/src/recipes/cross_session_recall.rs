//! `CrossSessionRecall` recipe — cross-session retrieval candidates (REC-11).
//!
//! [`CrossSessionRecall`] surfaces retrieval candidates from past sessions of
//! any conversation in a project. This is the "auto-citation" feature:
//! computed on Plan-phase entry, results are cached here for audit and UI
//! citation chips.
//!
//! # Storage strategy
//!
//! Episodes are written via [`MemoryPort::project_by_conversation`] using the
//! standard JSON payload envelope. A stable [`ConversationId`] is derived from
//! `"cross_session_recall:{project_id}"` via deterministic dual-FNV-1a-64
//! hashing — project-scoped, matching [`ProjectKnowledge`]'s scope but under
//! a distinct prefix.
//!
//! # Metadata keys
//!
//! | key | value |
//! |-----|-------|
//! | `"helios.recipe"` | `"cross_session_recall"` |
//! | `"helios.project_id"` | `<project_id string>` |
//! | `"helios.candidate_episode_id"` | EpisodeId display string |
//! | `"helios.score"` | JSON number `0.0–1.0` |
//! | `"helios.source_conversation_id"` | ConversationId display string |
//!
//! [`ProjectKnowledge`]: crate::recipes::project_knowledge::ProjectKnowledge
//! [`MemoryPort`]: helios_core::traits::MemoryPort

use std::sync::Arc;

use helios_core::{
    error::{HeliosError, HeliosResult, MemoryError},
    event::AgentEvent,
    id::{ConversationId, EpisodeId, SessionId},
    memory::RecallQuery,
    traits::MemoryPort,
};
use uuid::Uuid;

// ── Metadata key constants ───────────────────────────────────────────────────

/// Metadata key marking episodes as belonging to the `CrossSessionRecall`
/// recipe.
const META_RECIPE: &str = "helios.recipe";
/// Value written to [`META_RECIPE`] for all episodes produced by this recipe.
const META_RECIPE_VAL: &str = "cross_session_recall";
/// Metadata key storing the project identifier.
const META_PROJECT_ID: &str = "helios.project_id";
/// Metadata key storing the referenced [`EpisodeId`] display string.
const META_CANDIDATE_ID: &str = "helios.candidate_episode_id";
/// Metadata key storing the relevance score as a JSON number `0.0–1.0`.
const META_SCORE: &str = "helios.score";
/// Metadata key storing the source [`ConversationId`] display string.
const META_SOURCE_CID: &str = "helios.source_conversation_id";

// ── Return type ──────────────────────────────────────────────────────────────

/// A single cross-session recall candidate retrieved from the store.
#[derive(Clone, Debug, PartialEq)]
pub struct RecallCandidate {
    /// The recipe-layer [`EpisodeId`] of the record episode (not the candidate).
    pub episode_id: EpisodeId,
    /// Display string of the referenced candidate [`EpisodeId`].
    pub candidate_episode_id: String,
    /// Display string of the source [`ConversationId`] where the candidate
    /// originated.
    pub source_conversation_id: String,
    /// Relevance score in `[0.0, 1.0]`.
    pub score: f32,
    /// Summary text describing why this candidate is relevant.
    pub summary: String,
}

// ── CrossSessionRecall ───────────────────────────────────────────────────────

/// Project-scoped cross-session retrieval candidate index recipe.
///
/// Bound to a single `project_id` at construction; episodes are stored under
/// a deterministic `ConversationId` derived from
/// `"cross_session_recall:{project_id}"`.
pub struct CrossSessionRecall {
    port: Arc<dyn MemoryPort>,
    project_id: String,
}

impl CrossSessionRecall {
    /// Construct a new recipe handle for `project_id`.
    ///
    /// No I/O occurs at construction.
    #[must_use]
    pub fn new(port: Arc<dyn MemoryPort>, project_id: String) -> Self {
        Self { port, project_id }
    }

    /// Return the stable [`ConversationId`] used for all storage under this
    /// project's cross-session recall index.
    #[must_use]
    pub fn project_conversation_id(&self) -> ConversationId {
        derive_cid(&format!("cross_session_recall:{}", self.project_id))
    }

    /// Record a cross-session retrieval candidate.
    ///
    /// # Arguments
    ///
    /// - `candidate_episode` — [`EpisodeId`] of the past episode being cited.
    /// - `source_conversation_id` — [`ConversationId`] of the session that
    ///   produced the candidate.
    /// - `score` — relevance score in `[0.0, 1.0]`.
    /// - `summary` — brief description of why this candidate is relevant.
    ///
    /// # Errors
    ///
    /// Propagates any port error as [`HeliosError::Memory`].
    pub async fn record_candidate(
        &self,
        candidate_episode: EpisodeId,
        source_conversation_id: ConversationId,
        score: f32,
        summary: String,
    ) -> HeliosResult<EpisodeId> {
        let episode_id = EpisodeId::new();

        let payload = serde_json::json!({
            META_RECIPE:       META_RECIPE_VAL,
            META_PROJECT_ID:   &self.project_id,
            META_CANDIDATE_ID: candidate_episode.to_string(),
            META_SCORE:        score,
            META_SOURCE_CID:   source_conversation_id.to_string(),
            "helios.episode_id": episode_id.to_string(),
            "content": &summary,
        });

        let event = AgentEvent::UserPrompt {
            text: payload.to_string(),
        };

        let cid = self.project_conversation_id();
        let session = SessionId::new();

        self.port
            .project_by_conversation(session, cid, &event)
            .await
            .map_err(|e| {
                HeliosError::Memory(MemoryError(format!(
                    "CrossSessionRecall::record_candidate: port write failed: {e}"
                )))
            })?;

        Ok(episode_id)
    }

    /// Return the top-`k` candidates sorted by score descending.
    ///
    /// # Errors
    ///
    /// Propagates any [`HeliosError`] from the underlying port recall.
    pub async fn top_k(&self, k: usize) -> HeliosResult<Vec<RecallCandidate>> {
        if k == 0 {
            return Ok(vec![]);
        }

        let mut all = self.recall("", k.saturating_mul(4).max(64)).await?;
        // Sort by score descending.
        all.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        Ok(all.into_iter().take(k).collect())
    }

    /// Return the top-`k` candidates matching `query` via hybrid RRF recall.
    ///
    /// # Errors
    ///
    /// Propagates any [`HeliosError`] from the underlying port recall.
    pub async fn recall(&self, query: &str, k: usize) -> HeliosResult<Vec<RecallCandidate>> {
        let cid = self.project_conversation_id();
        let session = SessionId::new();

        let rq = RecallQuery {
            session_id: session,
            query: query.to_owned(),
            top_k: u32::try_from(k.saturating_mul(4).max(64)).unwrap_or(u32::MAX),
            filter: None,
            as_of: None,
            conversation_id: Some(cid),
        };

        let episodes = self.port.recall_by_conversation(cid, rq).await?;

        let project_id = self.project_id.clone();
        let results = episodes
            .into_iter()
            .filter(|ep| is_recipe_episode(ep, &project_id))
            .take(k)
            .filter_map(|ep| parse_candidate(&ep))
            .collect();

        Ok(results)
    }
}

// ── Helpers ──────────────────────────────────────────────────────────────────

/// Derive a stable [`ConversationId`] from an arbitrary string via dual
/// FNV-1a-64 hashing — mirrors `ProjectId::to_conversation_id` exactly.
fn derive_cid(input: &str) -> ConversationId {
    const FNV_PRIME: u64 = 0x0000_0100_0000_01B3;
    const SEED_A: u64 = 0xcbf2_9ce4_8422_2325;
    const SEED_B: u64 = 0x9368_2f0a_1e4c_5b7d;

    let bytes = input.as_bytes();

    let mut hi = SEED_A;
    for &b in bytes {
        hi ^= u64::from(b);
        hi = hi.wrapping_mul(FNV_PRIME);
    }

    let mut lo = SEED_B;
    for &b in bytes {
        lo ^= u64::from(b);
        lo = lo.wrapping_mul(FNV_PRIME);
    }

    hi ^= lo.rotate_right(17);
    lo ^= hi.rotate_left(31);

    let mut uuid_bytes = [0u8; 16];
    uuid_bytes[..8].copy_from_slice(&hi.to_be_bytes());
    uuid_bytes[8..].copy_from_slice(&lo.to_be_bytes());

    uuid_bytes[6] = (uuid_bytes[6] & 0x0F) | 0x40;
    uuid_bytes[8] = (uuid_bytes[8] & 0x3F) | 0x80;

    ConversationId(Uuid::from_bytes(uuid_bytes))
}

/// Return `true` when `ep` is a `cross_session_recall` episode for `project_id`.
fn is_recipe_episode(ep: &helios_core::memory::Episode, project_id: &str) -> bool {
    if let Some(r) = ep.metadata.get(META_RECIPE).and_then(|v| v.as_str())
        && r == META_RECIPE_VAL
    {
        let pid = ep.metadata.get(META_PROJECT_ID).and_then(|v| v.as_str());
        return pid == Some(project_id);
    }
    serde_json::from_str::<serde_json::Value>(&ep.content)
        .map(|v| {
            (v.get(META_RECIPE).and_then(|r| r.as_str()) == Some(META_RECIPE_VAL))
                && (v.get(META_PROJECT_ID).and_then(|p| p.as_str()) == Some(project_id))
        })
        .unwrap_or(false)
}

/// Parse a [`RecallCandidate`] from an episode's JSON payload.
fn parse_candidate(ep: &helios_core::memory::Episode) -> Option<RecallCandidate> {
    let v: serde_json::Value = serde_json::from_str(&ep.content).ok()?;

    let candidate_episode_id = v
        .get(META_CANDIDATE_ID)
        .and_then(|c| c.as_str())?
        .to_owned();
    let source_conversation_id = v.get(META_SOURCE_CID).and_then(|s| s.as_str())?.to_owned();
    #[allow(clippy::cast_possible_truncation)]
    let score = v
        .get(META_SCORE)
        .and_then(serde_json::Value::as_f64)
        .map_or(0.0, |s| s as f32);
    let summary = v.get("content").and_then(|c| c.as_str())?.to_owned();

    let episode_id_str = v
        .get("helios.episode_id")
        .and_then(|e| e.as_str())?
        .to_owned();
    let episode_id = episode_id_str.parse::<EpisodeId>().unwrap_or(ep.id);

    Some(RecallCandidate {
        episode_id,
        candidate_episode_id,
        source_conversation_id,
        score,
        summary,
    })
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use helios_core::{
        error::HeliosResult,
        event::AgentEvent,
        id::{ConversationId, EpisodeId, HlcStamp, SessionId},
        memory::{CompactionReport, Episode, Lsn, RecallQuery, RetrievedEpisode, ScratchpadHit},
        traits::{MemoryPort, ScratchpadPort},
    };
    use std::sync::{Arc, Mutex};

    // ── Stub port ────────────────────────────────────────────────────────────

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

    struct StubScratchpad;

    #[async_trait::async_trait]
    impl ScratchpadPort for StubScratchpad {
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

    #[async_trait::async_trait]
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
            let wall_ms = *ctr;
            drop(ctr);

            let ep = Episode {
                id: EpisodeId::new(),
                source: format!("helios:transcript/{session_id}/user"),
                content,
                t_ref: None,
                hlc: HlcStamp::from_parts(wall_ms, 0, 0),
                conversation_id: Some(conversation_id),
                metadata,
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
            _conversation_id: ConversationId,
            _hlc: HlcStamp,
        ) -> HeliosResult<Vec<Episode>> {
            Ok(vec![])
        }

        fn scratchpad_by_conversation(
            &self,
            _conversation_id: ConversationId,
        ) -> Arc<dyn ScratchpadPort> {
            Arc::new(StubScratchpad)
        }

        async fn recall_by_conversation(
            &self,
            conversation_id: ConversationId,
            _query: RecallQuery,
        ) -> HeliosResult<Vec<Episode>> {
            let eps = self.episodes.lock().expect("recall lock");
            Ok(eps
                .iter()
                .filter(|ep| ep.conversation_id == Some(conversation_id))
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

    // ── Test 1: record_candidate persists with project-scoped CID ───────────

    #[tokio::test]
    async fn record_candidate_persists_with_project_scoped_cid() {
        let port = StubPort::new();
        let recipe = CrossSessionRecall::new(
            port.clone() as Arc<dyn MemoryPort>,
            "my-project".to_string(),
        );
        let expected_cid = recipe.project_conversation_id();

        let candidate = EpisodeId::new();
        let source_cid = ConversationId::new();

        recipe
            .record_candidate(
                candidate,
                source_cid,
                0.9,
                "relevant past episode".to_string(),
            )
            .await
            .expect("record should succeed");

        let eps = port.episodes.lock().expect("lock");
        assert_eq!(eps.len(), 1);
        assert_eq!(
            eps[0].conversation_id,
            Some(expected_cid),
            "episode must be stored under project-derived conversation_id"
        );
    }

    // ── Test 2: top_k returns highest-scoring first ──────────────────────────

    #[tokio::test]
    async fn top_k_returns_highest_scoring_first() {
        let port = StubPort::new();
        let recipe =
            CrossSessionRecall::new(port.clone() as Arc<dyn MemoryPort>, "proj-topk".to_string());

        let src = ConversationId::new();
        recipe
            .record_candidate(EpisodeId::new(), src, 0.3, "low score".to_string())
            .await
            .expect("record low");
        recipe
            .record_candidate(EpisodeId::new(), src, 0.9, "high score".to_string())
            .await
            .expect("record high");
        recipe
            .record_candidate(EpisodeId::new(), src, 0.6, "mid score".to_string())
            .await
            .expect("record mid");

        let top = recipe.top_k(3).await.expect("top_k");
        assert_eq!(top.len(), 3);
        assert!(
            top[0].score >= top[1].score,
            "first must have higher score than second"
        );
        assert!(
            top[1].score >= top[2].score,
            "second must have higher score than third"
        );
        assert_eq!(top[0].summary, "high score");
    }

    // ── Test 3: cross-project isolation ─────────────────────────────────────

    #[tokio::test]
    async fn cross_project_isolation() {
        let port = StubPort::new();
        let proj_a =
            CrossSessionRecall::new(port.clone() as Arc<dyn MemoryPort>, "project-a".to_string());
        let proj_b =
            CrossSessionRecall::new(port.clone() as Arc<dyn MemoryPort>, "project-b".to_string());

        let src = ConversationId::new();
        proj_a
            .record_candidate(EpisodeId::new(), src, 0.8, "a-candidate".to_string())
            .await
            .expect("record a");
        proj_b
            .record_candidate(EpisodeId::new(), src, 0.7, "b-candidate".to_string())
            .await
            .expect("record b");

        let a_results = proj_a.recall("", 100).await.expect("recall a");
        let b_results = proj_b.recall("", 100).await.expect("recall b");

        assert_eq!(a_results.len(), 1, "project-a sees only its candidates");
        assert_eq!(b_results.len(), 1, "project-b sees only its candidates");
        assert_eq!(a_results[0].summary, "a-candidate");
        assert_eq!(b_results[0].summary, "b-candidate");
    }

    // ── Test 4: score and source_conversation_id roundtrip ───────────────────

    #[tokio::test]
    async fn score_and_source_conversation_id_roundtrip() {
        let port = StubPort::new();
        let recipe = CrossSessionRecall::new(
            port.clone() as Arc<dyn MemoryPort>,
            "proj-roundtrip".to_string(),
        );

        let candidate = EpisodeId::new();
        let source_cid = ConversationId::new();
        let expected_cid_str = source_cid.to_string();

        recipe
            .record_candidate(candidate, source_cid, 0.75, "roundtrip test".to_string())
            .await
            .expect("record");

        let results = recipe.recall("", 10).await.expect("recall");
        assert_eq!(results.len(), 1);

        let r = &results[0];
        assert!(
            (r.score - 0.75_f32).abs() < 0.001,
            "score must round-trip accurately"
        );
        assert_eq!(
            r.source_conversation_id, expected_cid_str,
            "source_conversation_id must round-trip"
        );
        assert!(
            r.candidate_episode_id.starts_with("ep_"),
            "candidate_episode_id must have ep_ prefix"
        );
    }

    // ── Test 5: recall semantic query matches summary text ───────────────────

    #[tokio::test]
    async fn recall_semantic_query_matches_summary_text() {
        let port = StubPort::new();
        let recipe = CrossSessionRecall::new(
            port.clone() as Arc<dyn MemoryPort>,
            "proj-semantic".to_string(),
        );

        let src = ConversationId::new();
        recipe
            .record_candidate(
                EpisodeId::new(),
                src,
                0.8,
                "previous session solved the borrow checker issue".to_string(),
            )
            .await
            .expect("record");

        let results = recipe.recall("borrow checker", 10).await.expect("recall");
        assert_eq!(results.len(), 1, "recall must return the candidate");
        assert!(
            results[0].summary.contains("borrow checker"),
            "summary text must be preserved"
        );
    }

    // ── Test 6: top_k zero returns empty ─────────────────────────────────────

    #[tokio::test]
    async fn top_k_zero_returns_empty() {
        let port = StubPort::new();
        let recipe =
            CrossSessionRecall::new(port.clone() as Arc<dyn MemoryPort>, "proj-zero".to_string());

        let src = ConversationId::new();
        recipe
            .record_candidate(EpisodeId::new(), src, 0.9, "some candidate".to_string())
            .await
            .expect("record");

        let results = recipe.top_k(0).await.expect("top_k(0)");
        assert!(results.is_empty(), "top_k(0) must return an empty vec");
    }
}
