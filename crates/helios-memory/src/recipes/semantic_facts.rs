//! `SemanticFacts` recipe — cross-project, user-scoped distilled facts (REC-06).
//!
//! [`SemanticFacts`] stores human-scoped facts that survive across projects:
//! "Tin prefers TOML for project config", "user avoids nested closures", etc.
//! Scoped by `user_id` string; lower scope than [`ProjectKnowledge`]
//! (user-scoped, not project-scoped).
//!
//! # Storage strategy
//!
//! Episodes are written via [`MemoryPort::project_by_conversation`] using the
//! standard JSON payload envelope. A stable [`ConversationId`] is derived from
//! `"semantic_facts:{user_id}"` via a deterministic dual-FNV-1a-64 hash —
//! identical technique to [`ProjectId::to_conversation_id`] but with a recipe
//! prefix so `SemanticFacts` and [`UserPreferences`] using the same `user_id`
//! land in different Lunaris buckets.
//!
//! # Metadata keys
//!
//! | key | value |
//! |-----|-------|
//! | `"helios.recipe"` | `"semantic_facts"` |
//! | `"helios.user_id"` | `<user_id string>` |
//! | `"helios.confidence"` | JSON number `0.0–1.0` |
//! | `"helios.evidence"` | JSON array of `EpisodeId` display strings |
//!
//! [`ProjectKnowledge`]: crate::recipes::project_knowledge::ProjectKnowledge
//! [`UserPreferences`]: crate::recipes::user_preferences::UserPreferences
//! [`MemoryPort`]: helios_core::traits::MemoryPort

use std::sync::Arc;

use helios_core::{
    error::{HeliosError, HeliosResult, MemoryError},
    event::AgentEvent,
    id::{ConversationId, EpisodeId, SessionId},
    memory::RecallQuery,
    traits::MemoryPort,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

// ── Metadata key constants ───────────────────────────────────────────────────

/// Metadata key that marks an episode as belonging to the `SemanticFacts`
/// recipe. Value is always the string `"semantic_facts"`.
const META_RECIPE: &str = "helios.recipe";
/// Value written to [`META_RECIPE`] for all episodes produced by this recipe.
const META_RECIPE_VAL: &str = "semantic_facts";
/// Metadata key storing the user identifier.
const META_USER_ID: &str = "helios.user_id";
/// Metadata key storing the confidence score as a JSON number `0.0–1.0`.
const META_CONFIDENCE: &str = "helios.confidence";
/// Metadata key storing evidence as a JSON array of `EpisodeId` display strings.
const META_EVIDENCE: &str = "helios.evidence";

// ── Confidence range ─────────────────────────────────────────────────────────

/// Minimum valid confidence value.
const CONFIDENCE_MIN: f32 = 0.0;
/// Maximum valid confidence value.
const CONFIDENCE_MAX: f32 = 1.0;

// ── Return type ──────────────────────────────────────────────────────────────

/// A single semantic fact retrieved from the store.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SemanticFact {
    /// The recipe-layer [`EpisodeId`] assigned when the fact was recorded.
    pub episode_id: EpisodeId,
    /// The fact statement.
    pub fact: String,
    /// Evidence cited when the fact was recorded (`EpisodeId` display strings).
    pub evidence: Vec<String>,
    /// Confidence in this fact, `0.0–1.0`.
    pub confidence: f32,
}

// ── SemanticFacts ────────────────────────────────────────────────────────────

/// User-scoped distilled-facts recipe.
///
/// Bound to a single `user_id` at construction; episodes are stored under a
/// deterministic `ConversationId` derived from `"semantic_facts:{user_id}"`.
///
/// Cheap to clone — the inner `Arc<dyn MemoryPort>` is reference-counted.
pub struct SemanticFacts {
    port: Arc<dyn MemoryPort>,
    user_id: String,
}

impl SemanticFacts {
    /// Construct a new recipe handle for `user_id`.
    ///
    /// `port` must be a [`MemoryPort`] implementation (production or test stub).
    /// No I/O occurs at construction.
    #[must_use]
    pub fn new(port: Arc<dyn MemoryPort>, user_id: String) -> Self {
        Self { port, user_id }
    }

    /// Return the stable [`ConversationId`] used for all storage under this
    /// user's semantic facts.
    ///
    /// Derived deterministically from `"semantic_facts:{user_id}"` via
    /// dual-FNV-1a-64 hashing — identical algorithm to
    /// [`ProjectId::to_conversation_id`] but with a recipe prefix so two
    /// recipes using the same `user_id` land in separate buckets.
    ///
    /// [`ProjectId::to_conversation_id`]:
    ///     crate::recipes::project_knowledge::ProjectId::to_conversation_id
    #[must_use]
    pub fn user_conversation_id(&self) -> ConversationId {
        derive_cid(&format!("semantic_facts:{}", self.user_id))
    }

    /// Record a new semantic fact for this user.
    ///
    /// # Arguments
    ///
    /// - `fact` — the fact statement.
    /// - `evidence` — [`EpisodeId`]s that support this fact.
    /// - `confidence` — certainty score in `[0.0, 1.0]`.
    ///
    /// # Errors
    ///
    /// - [`HeliosError::Memory`] if `confidence` is outside `[0.0, 1.0]`.
    /// - Propagates any port error.
    pub async fn record(
        &self,
        fact: String,
        evidence: Vec<EpisodeId>,
        confidence: f32,
    ) -> HeliosResult<EpisodeId> {
        if !(CONFIDENCE_MIN..=CONFIDENCE_MAX).contains(&confidence) {
            return Err(HeliosError::Memory(MemoryError(format!(
                "SemanticFacts::record: confidence {confidence} out of range [{CONFIDENCE_MIN}, {CONFIDENCE_MAX}]"
            ))));
        }

        let evidence_json: Vec<serde_json::Value> = evidence
            .iter()
            .map(|id| serde_json::Value::String(id.to_string()))
            .collect();

        let episode_id = EpisodeId::new();

        let payload = serde_json::json!({
            META_RECIPE:     META_RECIPE_VAL,
            META_USER_ID:    &self.user_id,
            META_CONFIDENCE: confidence,
            META_EVIDENCE:   evidence_json,
            "helios.episode_id": episode_id.to_string(),
            "content": &fact,
        });

        let event = AgentEvent::UserPrompt {
            text: payload.to_string(),
        };

        let cid = self.user_conversation_id();
        let session = SessionId::new();

        self.port
            .project_by_conversation(session, cid, &event)
            .await
            .map_err(|e| {
                HeliosError::Memory(MemoryError(format!(
                    "SemanticFacts::record: port write failed: {e}"
                )))
            })?;

        Ok(episode_id)
    }

    /// Return the top-`k` facts for this user matching `query` via hybrid RRF
    /// recall.
    ///
    /// # Errors
    ///
    /// Propagates any [`HeliosError`] from the underlying port recall.
    pub async fn recall(&self, query: &str, k: usize) -> HeliosResult<Vec<SemanticFact>> {
        let cid = self.user_conversation_id();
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

        let user_id = self.user_id.clone();
        let results = episodes
            .into_iter()
            .filter(|ep| is_recipe_episode(ep, &user_id))
            .take(k)
            .filter_map(|ep| parse_fact(&ep))
            .collect();

        Ok(results)
    }

    /// Return the top-`k` facts whose confidence is ≥ `min_confidence`.
    ///
    /// # Errors
    ///
    /// Propagates any [`HeliosError`] from the underlying port recall.
    pub async fn recall_above_confidence(
        &self,
        min_confidence: f32,
        k: usize,
    ) -> HeliosResult<Vec<SemanticFact>> {
        let all = self.recall("", k.saturating_mul(4).max(64)).await?;
        let filtered: Vec<SemanticFact> = all
            .into_iter()
            .filter(|f| f.confidence >= min_confidence)
            .take(k)
            .collect();
        Ok(filtered)
    }
}

// ── Helpers ──────────────────────────────────────────────────────────────────

/// Derive a stable [`ConversationId`] from an arbitrary string via dual
/// FNV-1a-64 hashing — mirrors `ProjectId::to_conversation_id` exactly.
///
/// **Stability contract**: seeds and algorithm MUST NOT change — stored
/// episodes depend on the derived ID being reproducible.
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

/// Return `true` when `ep` is a `semantic_facts` episode for `user_id`.
fn is_recipe_episode(ep: &helios_core::memory::Episode, user_id: &str) -> bool {
    // Metadata fast-path (populated by StubPort in tests).
    if let Some(r) = ep.metadata.get(META_RECIPE).and_then(|v| v.as_str())
        && r == META_RECIPE_VAL
    {
        let uid = ep.metadata.get(META_USER_ID).and_then(|v| v.as_str());
        return uid == Some(user_id);
    }
    // Fallback: parse JSON content.
    serde_json::from_str::<serde_json::Value>(&ep.content)
        .map(|v| {
            (v.get(META_RECIPE).and_then(|r| r.as_str()) == Some(META_RECIPE_VAL))
                && (v.get(META_USER_ID).and_then(|u| u.as_str()) == Some(user_id))
        })
        .unwrap_or(false)
}

/// Parse a [`SemanticFact`] from an episode's JSON payload.
fn parse_fact(ep: &helios_core::memory::Episode) -> Option<SemanticFact> {
    let v: serde_json::Value = serde_json::from_str(&ep.content).ok()?;

    let fact = v.get("content").and_then(|c| c.as_str())?.to_owned();
    #[allow(clippy::cast_possible_truncation)]
    let confidence = v
        .get(META_CONFIDENCE)
        .and_then(serde_json::Value::as_f64)
        .map(|c| c as f32)?;
    let evidence = v
        .get(META_EVIDENCE)
        .and_then(|e| e.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();

    let episode_id_str = v
        .get("helios.episode_id")
        .and_then(|e| e.as_str())?
        .to_owned();

    // Parse EpisodeId from display string (format: "ep_<ulid>").
    let episode_id = episode_id_str.parse::<EpisodeId>().unwrap_or(ep.id);

    Some(SemanticFact {
        episode_id,
        fact,
        evidence,
        confidence,
    })
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use helios_core::{
        error::{HeliosError, HeliosResult},
        event::AgentEvent,
        id::{ConversationId, EpisodeId, HlcStamp, SessionId},
        memory::{CompactionReport, Episode, Lsn, RecallQuery, RetrievedEpisode, ScratchpadHit},
        traits::{MemoryPort, ScratchpadPort},
    };
    use std::sync::{Arc, Mutex};

    // ── Stub port (mirrors episodic_log.rs pattern — propagates JSON into metadata)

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

            // Propagate JSON payload keys into metadata (fast-path for is_recipe_episode).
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

    // ── Test 1: record persists with user-scoped ConversationId ─────────────

    #[tokio::test]
    async fn record_persists_with_user_scoped_conversation_id() {
        let port = StubPort::new();
        let recipe = SemanticFacts::new(port.clone() as Arc<dyn MemoryPort>, "alice".to_string());
        let expected_cid = recipe.user_conversation_id();

        recipe
            .record("Alice prefers TOML".to_string(), vec![], 0.8)
            .await
            .expect("record should succeed");

        let eps = port.episodes.lock().expect("lock");
        assert_eq!(eps.len(), 1);
        assert_eq!(
            eps[0].conversation_id,
            Some(expected_cid),
            "episode must be stored under user-derived conversation_id"
        );
    }

    // ── Test 2: recall returns own-user facts only (cross-user isolation) ────

    #[tokio::test]
    async fn recall_returns_own_user_facts_only() {
        let port = StubPort::new();
        let alice = SemanticFacts::new(port.clone() as Arc<dyn MemoryPort>, "alice".to_string());
        let bob = SemanticFacts::new(port.clone() as Arc<dyn MemoryPort>, "bob".to_string());

        alice
            .record("Alice fact 1".to_string(), vec![], 0.9)
            .await
            .expect("alice record");
        alice
            .record("Alice fact 2".to_string(), vec![], 0.7)
            .await
            .expect("alice record 2");
        bob.record("Bob fact 1".to_string(), vec![], 0.6)
            .await
            .expect("bob record");

        let alice_facts = alice.recall("", 100).await.expect("alice recall");
        assert_eq!(alice_facts.len(), 2, "Alice must see only her own facts");

        let bob_facts = bob.recall("", 100).await.expect("bob recall");
        assert_eq!(bob_facts.len(), 1, "Bob must see only his own facts");

        // Cross-contamination check.
        for f in &alice_facts {
            assert!(
                f.fact.contains("Alice"),
                "Alice's recall must not contain Bob's facts"
            );
        }
    }

    // ── Test 3: recall_above_confidence filters correctly ───────────────────

    #[tokio::test]
    async fn recall_above_confidence_filters_correctly() {
        let port = StubPort::new();
        let recipe = SemanticFacts::new(port.clone() as Arc<dyn MemoryPort>, "charlie".to_string());

        recipe
            .record("low confidence fact".to_string(), vec![], 0.3)
            .await
            .expect("record low");
        recipe
            .record("medium confidence fact".to_string(), vec![], 0.7)
            .await
            .expect("record medium");
        recipe
            .record("high confidence fact".to_string(), vec![], 0.9)
            .await
            .expect("record high");

        let above_06 = recipe
            .recall_above_confidence(0.6, 10)
            .await
            .expect("recall above 0.6");

        assert_eq!(
            above_06.len(),
            2,
            "exactly 2 facts above confidence 0.6; got {above_06:?}"
        );
        for f in &above_06 {
            assert!(
                f.confidence >= 0.6,
                "all returned facts must have confidence >= 0.6"
            );
        }
    }

    // ── Test 4: evidence roundtrips through metadata ─────────────────────────

    #[tokio::test]
    async fn evidence_roundtrips_through_metadata() {
        let port = StubPort::new();
        let recipe = SemanticFacts::new(port.clone() as Arc<dyn MemoryPort>, "dave".to_string());

        let ep1 = EpisodeId::new();
        let ep2 = EpisodeId::new();

        recipe
            .record(
                "Dave's fact with evidence".to_string(),
                vec![ep1, ep2],
                0.85,
            )
            .await
            .expect("record with evidence");

        let facts = recipe.recall("", 10).await.expect("recall");
        assert_eq!(facts.len(), 1);

        let fact = &facts[0];
        assert_eq!(
            fact.evidence.len(),
            2,
            "both evidence IDs must round-trip; got {:?}",
            fact.evidence
        );
        assert!(
            fact.evidence[0].starts_with("ep_"),
            "evidence must have ep_ prefix"
        );
        assert!(
            fact.evidence[1].starts_with("ep_"),
            "evidence must have ep_ prefix"
        );
    }

    // ── Test 5: zero-evidence fact accepted ─────────────────────────────────

    #[tokio::test]
    async fn zero_evidence_fact_accepted() {
        let port = StubPort::new();
        let recipe = SemanticFacts::new(port.clone() as Arc<dyn MemoryPort>, "eve".to_string());

        let ep_id = recipe
            .record("Eve's unsupported fact".to_string(), vec![], 0.5)
            .await
            .expect("zero-evidence fact must be accepted");

        let facts = recipe.recall("", 10).await.expect("recall");
        assert_eq!(facts.len(), 1);
        assert_eq!(facts[0].episode_id, ep_id);
        assert!(facts[0].evidence.is_empty(), "evidence must be empty");
    }

    // ── Test 6: confidence outside 0.0–1.0 returns error ───────────────────

    #[tokio::test]
    async fn confidence_clamped_to_range() {
        let port = StubPort::new();
        let recipe = SemanticFacts::new(port.clone() as Arc<dyn MemoryPort>, "frank".to_string());

        // Confidence above 1.0.
        let err = recipe
            .record("too confident".to_string(), vec![], 1.1)
            .await
            .expect_err("confidence > 1.0 must return Err");
        assert!(
            matches!(err, HeliosError::Memory(_)),
            "expected HeliosError::Memory, got {err:?}"
        );

        // Confidence below 0.0.
        let err2 = recipe
            .record("negative confidence".to_string(), vec![], -0.1)
            .await
            .expect_err("confidence < 0.0 must return Err");
        assert!(
            matches!(err2, HeliosError::Memory(_)),
            "expected HeliosError::Memory, got {err2:?}"
        );

        // Boundary values must succeed.
        recipe
            .record("zero confidence".to_string(), vec![], 0.0)
            .await
            .expect("confidence = 0.0 must succeed");
        recipe
            .record("max confidence".to_string(), vec![], 1.0)
            .await
            .expect("confidence = 1.0 must succeed");
    }
}
