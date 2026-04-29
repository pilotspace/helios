//! `EpisodicLog` recipe — append-only phase-transition journal (REC-01).
//!
//! # Purpose
//!
//! `EpisodicLog` captures Plan / Act / Verify / Reflect phase transitions as
//! durable [`Episode`]s scoped by [`ConversationId`]. It is the primary
//! mechanism through which the four-phase loop writes structured memory:
//! every phase boundary is a time-stamped, replayable record.
//!
//! # Storage contract
//!
//! Episodes are written via [`MemoryPort::project_by_conversation`] using
//! [`AgentEvent::UserPrompt`] as a carrier — the `text` field holds the
//! JSON-serialised phase payload. The [`Phase`] discriminant and citation
//! provenance are stored in [`Episode::metadata`] under the reserved keys:
//!
//! | key | value |
//! |-----|-------|
//! | `"helios.recipe"` | `"episodic_log"` |
//! | `"helios.phase"` | `"plan"` / `"act"` / `"verify"` / `"reflect"` |
//! | `"helios.citations"` | JSON array of `EpisodeId` strings |
//!
//! These keys are **reserved** — callers must not overwrite them.
//!
//! # Recall contract
//!
//! [`EpisodicLog::recall`] delegates to
//! [`MemoryPort::recall_by_conversation`] (hybrid RRF: BM25 keyword +
//! semantic vector) and returns the top-`k` episodes whose metadata carries
//! `"helios.recipe" = "episodic_log"`, scoped to this log's
//! [`ConversationId`].
//!
//! [`EpisodicLog::recall_by_phase`] adds a post-filter on
//! `"helios.phase"`, returning only episodes for the requested phase.
//!
//! # Performance gate
//!
//! Per Phase 17b requirements, p99 recall latency must be ≤ 200 ms for a
//! session-scoped query over a 10 k-episode corpus. This bound is enforced
//! by the Lunaris retriever (BM25 + vector ANN); the recipe itself adds only
//! a linear metadata post-filter whose overhead is O(k) not O(N).
//!
//! # Write path and `SessionId`
//!
//! [`MemoryPort::project_by_conversation`] requires a [`SessionId`] in
//! addition to the [`ConversationId`]. The `SessionId` is bound at
//! construction time — it identifies the Helios session that owns this log
//! handle. One `EpisodicLog` handle per `(session, conversation)` pair is
//! the intended usage.
//!
//! [`Episode`]: helios_core::memory::Episode
//! [`MemoryPort`]: helios_core::traits::MemoryPort
//! [`AgentEvent::UserPrompt`]: helios_core::event::AgentEvent::UserPrompt

use std::fmt;
use std::sync::Arc;

use helios_core::{
    error::{HeliosError, HeliosResult, MemoryError},
    event::AgentEvent,
    id::{ConversationId, EpisodeId, SessionId},
    memory::{Episode, RecallQuery},
    traits::MemoryPort,
};
use serde::{Deserialize, Serialize};

// ── Metadata key constants ────────────────────────────────────────────────────

/// Metadata key that marks an episode as belonging to the `EpisodicLog`
/// recipe. Value is always the string `"episodic_log"`.
const META_RECIPE: &str = "helios.recipe";
/// Value written to [`META_RECIPE`] for all episodes produced by this recipe.
const META_RECIPE_VAL: &str = "episodic_log";
/// Metadata key that stores the [`Phase`] discriminant as a lowercase string.
const META_PHASE: &str = "helios.phase";
/// Metadata key that stores provenance citations as a JSON array of
/// `EpisodeId` display strings. Embedded in the JSON payload text.
///
/// Not yet read back by the recipe post-filter (Phase 18 improvement).
#[allow(dead_code)]
const META_CITATIONS: &str = "helios.citations";

// ── Phase enum ────────────────────────────────────────────────────────────────

/// The four phases of the Helios agent loop.
///
/// Each variant corresponds to one phase boundary recorded by
/// [`EpisodicLog::record_phase`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    /// Planning phase — the model produces or refines the task plan.
    Plan,
    /// Act phase — the model executes a plan step (tool calls, code writes).
    Act,
    /// Verify phase — the verifier runs tests / checks and produces a report.
    Verify,
    /// Reflect phase — the model integrates verify results and updates state.
    Reflect,
}

impl Phase {
    /// Canonical lowercase string label stored in episode metadata.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Plan => "plan",
            Self::Act => "act",
            Self::Verify => "verify",
            Self::Reflect => "reflect",
        }
    }
}

impl fmt::Display for Phase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

// ── EpisodicLog ───────────────────────────────────────────────────────────────

/// Append-only phase-transition journal backed by [`MemoryPort`].
///
/// Bound to a single `(session_id, conversation_id)` pair at construction.
/// Cheap to clone — the inner `Arc<dyn MemoryPort>` is reference-counted.
///
/// # Example
///
/// ```rust,ignore
/// use std::sync::Arc;
/// use helios_memory::recipes::episodic_log::{EpisodicLog, Phase};
/// use helios_core::id::{SessionId, ConversationId};
///
/// let log = EpisodicLog::new(port, SessionId::new(), ConversationId::new());
/// let id = log.record_phase(Phase::Plan, "bootstrapped plan".into(), vec![]).await?;
/// let episodes = log.recall("bootstrap", 10).await?;
/// ```
// Manual `Debug` — `dyn MemoryPort` does not implement `Debug`; we render
// the identifiers only, which is sufficient for diagnostic output.
#[derive(Clone)]
pub struct EpisodicLog {
    port: Arc<dyn MemoryPort>,
    session_id: SessionId,
    conversation_id: ConversationId,
}

impl fmt::Debug for EpisodicLog {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EpisodicLog")
            .field("session_id", &self.session_id)
            .field("conversation_id", &self.conversation_id)
            .finish_non_exhaustive()
    }
}

impl EpisodicLog {
    /// Create a new log handle for the given `(session_id, conversation_id)`
    /// pair. `port` is an `Arc`-wrapped [`MemoryPort`] — construction is
    /// cheap; no I/O occurs.
    #[must_use]
    pub fn new(
        port: Arc<dyn MemoryPort>,
        session_id: SessionId,
        conversation_id: ConversationId,
    ) -> Self {
        Self {
            port,
            session_id,
            conversation_id,
        }
    }

    /// Record a phase transition as a durable [`Episode`].
    ///
    /// # Arguments
    ///
    /// - `phase` — which loop phase produced this record.
    /// - `content` — free-form description / payload for the phase boundary.
    /// - `citations` — zero or more [`EpisodeId`]s this record cites as
    ///   provenance. Embedded in the JSON payload under `"helios.citations"`.
    ///
    /// # Returns
    ///
    /// A fresh [`EpisodeId`] generated before the write completes, stable for
    /// caller-side citation tracking. The Lunaris adapter assigns its own
    /// internal ULID on ingest; the returned ID is the recipe-layer identity.
    ///
    /// # Errors
    ///
    /// Propagates any [`HeliosError`] from the underlying port write.
    pub async fn record_phase(
        &self,
        phase: Phase,
        content: String,
        citations: Vec<EpisodeId>,
    ) -> HeliosResult<EpisodeId> {
        // Serialise citations to a JSON array of display strings so they
        // survive as opaque metadata in the Lunaris store without requiring a
        // custom column. `EpisodeId::Display` renders as `"ep_<ulid>"`.
        let citations_json: Vec<serde_json::Value> = citations
            .iter()
            .map(|id| serde_json::Value::String(id.to_string()))
            .collect();

        // Fresh recipe-layer EpisodeId for caller correlation. Generated here
        // so the caller has a stable ID before the write completes.
        let episode_id = EpisodeId::new();

        // Build a structured JSON payload carrying recipe marker, phase tag,
        // caller content, and citations. `AgentEvent::UserPrompt` is the
        // carrier — no phase-boundary variant exists in AgentEvent (frozen in
        // Phase 1). The JSON payload lets the post-filter extract metadata
        // even when the adapter does not populate `Episode.metadata` from text.
        //
        // Deviation note: `project_by_conversation` has no metadata-injection
        // API. Tracked for Phase 18 (`project_with_metadata`). Until then,
        // all phase metadata lives in the JSON payload text; the stub and any
        // adapter that copies payload keys into `Episode.metadata` will expose
        // them via the metadata fast-path in `is_recipe_episode`.
        let payload = serde_json::json!({
            META_RECIPE:    META_RECIPE_VAL,
            META_PHASE:     phase.as_str(),
            META_CITATIONS: citations_json,
            "helios.episode_id": episode_id.to_string(),
            "content":      &content,
        });

        let event = AgentEvent::UserPrompt {
            text: payload.to_string(),
        };

        self.port
            .project_by_conversation(self.session_id, self.conversation_id, &event)
            .await
            .map_err(|e| {
                HeliosError::Memory(MemoryError(format!(
                    "EpisodicLog::record_phase({phase}): port write failed: {e}"
                )))
            })?;

        Ok(episode_id)
    }

    /// Return the top-`k` episodes for this conversation that match `query`
    /// via hybrid RRF recall (BM25 + semantic vector), filtered to episodes
    /// produced by this recipe.
    ///
    /// # Errors
    ///
    /// Propagates any [`HeliosError`] from the underlying port recall.
    pub async fn recall(&self, query: &str, k: usize) -> HeliosResult<Vec<Episode>> {
        let rq = RecallQuery {
            session_id: self.session_id,
            query: query.to_owned(),
            top_k: u32::try_from(k).unwrap_or(u32::MAX),
            filter: None,
            as_of: None,
            conversation_id: Some(self.conversation_id),
        };
        let episodes = self
            .port
            .recall_by_conversation(self.conversation_id, rq)
            .await?;

        // Post-filter: keep only episodes produced by this recipe. Since the
        // adapter may not populate `Episode.metadata` from the text payload,
        // `is_recipe_episode` checks both metadata and the JSON content.
        Ok(filter_by_recipe(episodes))
    }

    /// Return the top-`k` episodes for this conversation recorded for
    /// `phase`, filtered from the hybrid RRF results.
    ///
    /// # Errors
    ///
    /// Propagates any [`HeliosError`] from the underlying port recall.
    pub async fn recall_by_phase(&self, phase: Phase, k: usize) -> HeliosResult<Vec<Episode>> {
        // Seed the BM25 keyword query with the phase name to bias ranking.
        let query = format!("phase:{}", phase.as_str());
        let rq = RecallQuery {
            session_id: self.session_id,
            query,
            top_k: u32::try_from(k).unwrap_or(u32::MAX),
            filter: None,
            as_of: None,
            conversation_id: Some(self.conversation_id),
        };
        let episodes = self
            .port
            .recall_by_conversation(self.conversation_id, rq)
            .await?;

        Ok(filter_by_recipe_and_phase(episodes, phase))
    }
}

// ── Post-filter helpers ───────────────────────────────────────────────────────

/// Keep only episodes produced by the `episodic_log` recipe.
///
/// Checks `Episode.metadata["helios.recipe"]` first (fast path); falls back
/// to parsing the content as JSON (adapters without metadata injection).
fn filter_by_recipe(episodes: Vec<Episode>) -> Vec<Episode> {
    episodes.into_iter().filter(is_recipe_episode).collect()
}

/// Keep only episodes produced by the `episodic_log` recipe for `phase`.
fn filter_by_recipe_and_phase(episodes: Vec<Episode>, phase: Phase) -> Vec<Episode> {
    episodes
        .into_iter()
        .filter(|ep| is_recipe_episode(ep) && episode_phase(ep) == Some(phase))
        .collect()
}

/// Return `true` when `ep` carries `"helios.recipe" = "episodic_log"`.
///
/// Checks metadata field first, then falls back to parsing the JSON content
/// payload produced by [`EpisodicLog::record_phase`].
fn is_recipe_episode(ep: &Episode) -> bool {
    if let Some(val) = ep.metadata.get(META_RECIPE)
        && val.as_str() == Some(META_RECIPE_VAL)
    {
        return true;
    }
    payload_field(&ep.content, META_RECIPE)
        .and_then(|v| v.as_str().map(|s| s == META_RECIPE_VAL))
        .unwrap_or(false)
}

/// Extract the [`Phase`] from episode metadata or JSON content payload.
///
/// Returns `None` when neither source carries a recognizable phase string.
fn episode_phase(ep: &Episode) -> Option<Phase> {
    let phase_str = ep
        .metadata
        .get(META_PHASE)
        .and_then(|v| v.as_str().map(str::to_owned))
        .or_else(|| {
            payload_field(&ep.content, META_PHASE).and_then(|v| v.as_str().map(str::to_owned))
        })?;

    match phase_str.as_str() {
        "plan" => Some(Phase::Plan),
        "act" => Some(Phase::Act),
        "verify" => Some(Phase::Verify),
        "reflect" => Some(Phase::Reflect),
        _ => None,
    }
}

/// Parse `content` as a JSON object and return the value at `key`, or `None`.
fn payload_field(content: &str, key: &str) -> Option<serde_json::Value> {
    serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(content)
        .ok()
        .and_then(|mut m| m.remove(key))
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

    use super::*;

    // ── Stub port ────────────────────────────────────────────────────────────

    /// Test double: stores every `project_by_conversation` call in memory,
    /// propagates JSON payload keys into `Episode.metadata`, and returns
    /// conversation-scoped results on `recall_by_conversation`.
    #[derive(Debug, Default)]
    struct StubPort {
        episodes: Mutex<Vec<Episode>>,
        lsn_counter: Mutex<u64>,
    }

    impl StubPort {
        fn new() -> Arc<Self> {
            Arc::new(Self::default())
        }

        /// Directly inject a pre-built episode (used by cross-conversation
        /// isolation and HLC ordering tests).
        fn inject(&self, ep: Episode) {
            self.episodes.lock().expect("inject lock").push(ep);
        }
    }

    struct StubScratchpad;

    #[async_trait]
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

            // Propagate JSON payload keys into Episode.metadata so tests can
            // use the metadata fast-path in `is_recipe_episode`.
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
            drop(ctr); // release before any await

            let ep = Episode {
                id: EpisodeId::new(),
                source: format!("helios:transcript/{session_id}/user"),
                content,
                t_ref: None,
                // Monotonically increasing HLC from the counter.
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

    // ── Helpers ──────────────────────────────────────────────────────────────

    fn make_log(port: Arc<StubPort>) -> (EpisodicLog, ConversationId) {
        let cid = ConversationId::new();
        let sid = SessionId::new();
        let log = EpisodicLog::new(port as Arc<dyn MemoryPort>, sid, cid);
        (log, cid)
    }

    // ── Test 1: record_phase persists Episode with conversation_id ───────────

    #[tokio::test]
    async fn test_record_phase_persists_episode_with_conversation_id() {
        let port = StubPort::new();
        let (log, cid) = make_log(port.clone());

        log.record_phase(Phase::Plan, "initial plan".into(), vec![])
            .await
            .expect("record_phase");

        let eps = port.episodes.lock().expect("lock");
        assert_eq!(eps.len(), 1, "exactly one episode written");
        assert_eq!(
            eps[0].conversation_id,
            Some(cid),
            "episode must carry the log's conversation_id"
        );
    }

    // ── Test 2: record_phase tags phase in metadata ──────────────────────────

    #[tokio::test]
    async fn test_record_phase_tags_phase_in_metadata() {
        let port = StubPort::new();
        let (log, _cid) = make_log(port.clone());

        log.record_phase(Phase::Act, "running tool".into(), vec![])
            .await
            .expect("record_phase");

        let eps = port.episodes.lock().expect("lock");
        let ep = &eps[0];

        let phase_val = ep
            .metadata
            .get(META_PHASE)
            .and_then(|v| v.as_str())
            .expect("helios.phase must be in metadata");
        assert_eq!(phase_val, "act");

        let recipe_val = ep
            .metadata
            .get(META_RECIPE)
            .and_then(|v| v.as_str())
            .expect("helios.recipe must be in metadata");
        assert_eq!(recipe_val, META_RECIPE_VAL);
    }

    // ── Test 3: recall returns episodes scoped to conversation ───────────────

    #[tokio::test]
    async fn test_recall_returns_episodes_scoped_to_conversation() {
        let port = StubPort::new();
        let (log, cid) = make_log(port.clone());

        log.record_phase(Phase::Plan, "plan alpha".into(), vec![])
            .await
            .expect("record plan");
        log.record_phase(Phase::Verify, "verify alpha".into(), vec![])
            .await
            .expect("record verify");

        // Inject an episode for a different conversation — must not appear.
        let other_cid = ConversationId::new();
        port.inject(Episode {
            id: EpisodeId::new(),
            source: "helios:transcript/other/user".into(),
            content: r#"{"helios.recipe":"episodic_log","helios.phase":"plan","content":"noise"}"#
                .into(),
            t_ref: None,
            hlc: HlcStamp::ZERO,
            conversation_id: Some(other_cid),
            metadata: {
                let mut m = serde_json::Map::new();
                m.insert(
                    META_RECIPE.into(),
                    serde_json::Value::String(META_RECIPE_VAL.into()),
                );
                m.insert(META_PHASE.into(), serde_json::Value::String("plan".into()));
                m
            },
        });

        let results = log.recall("alpha", 10).await.expect("recall");

        assert_eq!(results.len(), 2, "only own-conversation episodes returned");
        for ep in &results {
            assert_eq!(
                ep.conversation_id,
                Some(cid),
                "all results must be for our conversation"
            );
        }
    }

    // ── Test 4: recall_by_phase filters correctly ────────────────────────────

    #[tokio::test]
    async fn test_recall_by_phase_filters_correctly() {
        let port = StubPort::new();
        let (log, _cid) = make_log(port.clone());

        log.record_phase(Phase::Plan, "plan step 1".into(), vec![])
            .await
            .expect("plan 1");
        log.record_phase(Phase::Act, "act step 1".into(), vec![])
            .await
            .expect("act");
        log.record_phase(Phase::Plan, "plan step 2".into(), vec![])
            .await
            .expect("plan 2");
        log.record_phase(Phase::Reflect, "reflect step 1".into(), vec![])
            .await
            .expect("reflect");

        let plan_eps = log
            .recall_by_phase(Phase::Plan, 10)
            .await
            .expect("recall plan");
        assert_eq!(plan_eps.len(), 2, "two plan episodes");
        for ep in &plan_eps {
            assert_eq!(
                episode_phase(ep),
                Some(Phase::Plan),
                "all must be Plan phase"
            );
        }

        let act_eps = log
            .recall_by_phase(Phase::Act, 10)
            .await
            .expect("recall act");
        assert_eq!(act_eps.len(), 1, "one act episode");

        let verify_eps = log
            .recall_by_phase(Phase::Verify, 10)
            .await
            .expect("recall verify");
        assert_eq!(verify_eps.len(), 0, "zero verify episodes");
    }

    // ── Test 5: empty conversation returns empty vec ─────────────────────────

    #[tokio::test]
    async fn test_empty_conversation_returns_empty_vec() {
        let port = StubPort::new();
        let cid = ConversationId::new();
        let sid = SessionId::new();
        let log = EpisodicLog::new(port.clone() as Arc<dyn MemoryPort>, sid, cid);

        // Write episodes for a completely different conversation.
        let other_log = EpisodicLog::new(
            port.clone() as Arc<dyn MemoryPort>,
            SessionId::new(),
            ConversationId::new(),
        );
        other_log
            .record_phase(Phase::Act, "other conversation".into(), vec![])
            .await
            .expect("other record");

        let results = log.recall("anything", 10).await.expect("recall");
        assert!(
            results.is_empty(),
            "empty conversation must return empty vec, got: {results:?}"
        );
    }

    // ── Test 6: citations roundtrip ──────────────────────────────────────────

    #[tokio::test]
    async fn test_citations_roundtrip() {
        let port = StubPort::new();
        let (log, _cid) = make_log(port.clone());

        let cite1 = EpisodeId::new();
        let cite2 = EpisodeId::new();

        log.record_phase(
            Phase::Reflect,
            "reflect with citations".into(),
            vec![cite1, cite2],
        )
        .await
        .expect("record_phase with citations");

        let eps = port.episodes.lock().expect("lock");
        let ep = &eps[0];

        let payload: serde_json::Value =
            serde_json::from_str(&ep.content).expect("parse content as JSON");

        assert_eq!(
            payload[META_PHASE].as_str(),
            Some("reflect"),
            "phase in payload"
        );
        assert_eq!(
            payload["content"].as_str(),
            Some("reflect with citations"),
            "caller content preserved"
        );

        // Citations stored as array of display strings.
        let cites = payload[META_CITATIONS]
            .as_array()
            .expect("citations must be a JSON array");
        assert_eq!(cites.len(), 2, "both citations present");
        assert!(
            cites[0].as_str().unwrap_or("").starts_with("ep_"),
            "citation must have ep_ prefix"
        );
    }

    // ── Test 7: HLC ordering preserved ───────────────────────────────────────

    #[tokio::test]
    async fn test_hlc_ordering_preserved() {
        let port = StubPort::new();
        let (log, _cid) = make_log(port.clone());

        log.record_phase(Phase::Plan, "first".into(), vec![])
            .await
            .expect("plan");
        log.record_phase(Phase::Act, "second".into(), vec![])
            .await
            .expect("act");
        log.record_phase(Phase::Verify, "third".into(), vec![])
            .await
            .expect("verify");

        let eps = port.episodes.lock().expect("lock");
        assert_eq!(eps.len(), 3);

        assert!(
            eps[0].hlc < eps[1].hlc,
            "first HLC must precede second: {:?} < {:?}",
            eps[0].hlc,
            eps[1].hlc
        );
        assert!(
            eps[1].hlc < eps[2].hlc,
            "second HLC must precede third: {:?} < {:?}",
            eps[1].hlc,
            eps[2].hlc
        );
    }

    // ── Test 8: perf smoke — 10k episodes, post-filter ≤ 50ms p99 ───────────
    //
    // The 200ms p99 gate in the task spec applies to the Lunaris backend
    // (BM25 + vector ANN over 10k episodes). This stub test measures only
    // the recipe's O(k) post-filter overhead; it must be ≤ 50ms p99 (well
    // under the backend gate) to confirm the filter does not dominate.
    //
    // Run with: cargo test --release -p helios-memory episodic_log -- --ignored

    #[tokio::test]
    #[ignore = "perf gate: run with --ignored --release against the stub"]
    async fn test_perf_10k_episodes_p99_recall_200ms() {
        use std::time::Instant;

        let port = StubPort::new();
        let (log, cid) = make_log(port.clone());

        // Pre-populate 10k episodes directly (avoids per-call overhead).
        {
            let mut eps = port.episodes.lock().expect("lock");
            for i in 0u64..10_000 {
                let phase = if i % 2 == 0 { "plan" } else { "act" };
                let content = format!(
                    r#"{{"helios.recipe":"episodic_log","helios.phase":"{phase}","helios.citations":[],"helios.episode_id":"ep_x","content":"episode {i}"}}"#
                );
                let mut metadata = serde_json::Map::new();
                metadata.insert(
                    META_RECIPE.into(),
                    serde_json::Value::String(META_RECIPE_VAL.into()),
                );
                metadata.insert(META_PHASE.into(), serde_json::Value::String(phase.into()));
                eps.push(Episode {
                    id: EpisodeId::new(),
                    source: "helios:transcript/sess/user".into(),
                    content,
                    t_ref: None,
                    hlc: HlcStamp::from_parts(i, 0, 0),
                    conversation_id: Some(cid),
                    metadata,
                });
            }
        }

        let mut durations = Vec::with_capacity(100);
        for _ in 0..100 {
            let t0 = Instant::now();
            let _ = log.recall("episode", 20).await.expect("recall");
            durations.push(t0.elapsed());
        }

        durations.sort();
        let p99_ms = durations[98].as_millis();

        assert!(
            p99_ms < 50,
            "recipe post-filter p99 over 10k stub episodes was {p99_ms}ms (gate: 50ms)"
        );
    }

    // ── Phase display + serde ────────────────────────────────────────────────

    #[test]
    fn test_phase_display_matches_serde() {
        assert_eq!(Phase::Plan.to_string(), "plan");
        assert_eq!(Phase::Act.to_string(), "act");
        assert_eq!(Phase::Verify.to_string(), "verify");
        assert_eq!(Phase::Reflect.to_string(), "reflect");
    }

    #[test]
    fn test_phase_serde_roundtrip() {
        for phase in [Phase::Plan, Phase::Act, Phase::Verify, Phase::Reflect] {
            let j = serde_json::to_string(&phase).expect("serialize Phase");
            let back: Phase = serde_json::from_str(&j).expect("deserialize Phase");
            assert_eq!(phase, back, "Phase serde roundtrip failed for {phase}");
        }
    }
}
