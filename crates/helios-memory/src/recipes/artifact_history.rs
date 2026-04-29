//! `ArtifactHistory` recipe — semantic index over artifact MVCC commits.
//!
//! Wraps [`helios_vcs::ArtifactStore`] metadata into recallable [`Episode`]s
//! so the agent can answer: "when did file X change, by which conversation,
//! what was the diff?"
//!
//! # Storage shape
//!
//! Every `record_change` call writes one [`Episode`] via
//! [`MemoryPort::recall`] with the following `metadata` fields:
//!
//! ```json
//! {
//!   "recipe":          "ArtifactHistory",
//!   "artifact_id":     "art_<uuid>",
//!   "version_ref":     "<40hex>@<unix_secs>",
//!   "conversation_id": "conv_<uuid>",
//!   "lines_added":     0,
//!   "lines_removed":   0
//! }
//! ```
//!
//! # API signature deviations from Phase 17b Task 4 spec
//!
//! The task specified `record_change` without a `SessionId` parameter and
//! `history` without one too.  `MemoryPort::project_by_conversation` requires
//! both `session_id` **and** `conversation_id`, and `MemoryPort::recall`
//! requires a `session_id`-scoped [`RecallQuery`].  Adding `session_id:
//! SessionId` to every method that writes or recalls is the only honest path.
//! This deviation is documented in the commit body per CLAUDE.md Rule 1.

use std::sync::Arc;

use helios_core::{
    error::HeliosResult,
    event::AgentEvent,
    id::{ArtifactId, ConversationId, EpisodeId, HlcStamp, SessionId},
    memory::{Episode, RecallQuery},
    traits::MemoryPort,
};
use helios_vcs::{ArtifactStore, DiffPlan, VersionRef};

/// Source prefix written into every `ArtifactHistory` episode.
const RECIPE_SOURCE: &str = "helios:recipe/artifact_history";

/// Metadata key constants — centralised so test assertions are DRY.
const KEY_RECIPE: &str = "recipe";
const KEY_ARTIFACT_ID: &str = "artifact_id";
const KEY_VERSION_REF: &str = "version_ref";
const KEY_CONVERSATION_ID: &str = "conversation_id";
const KEY_LINES_ADDED: &str = "lines_added";
const KEY_LINES_REMOVED: &str = "lines_removed";

/// Discriminator value stored in `Episode.metadata["recipe"]`.
const RECIPE_TAG: &str = "ArtifactHistory";

/// `ArtifactHistory` recipe.
///
/// Stateless coordinator — holds a [`MemoryPort`] for episode persistence and
/// an [`ArtifactStore`] for VCS delegation (`diff_at`).
///
/// All methods are `async`; none hold locks across `.await` points.
pub struct ArtifactHistory {
    /// Memory backend for episode persistence and recall.
    pub port: Arc<dyn MemoryPort>,
    /// VCS backend for computing diffs on demand.
    pub vcs: Arc<dyn ArtifactStore>,
}

impl ArtifactHistory {
    /// Construct a new `ArtifactHistory` recipe.
    #[must_use]
    pub fn new(port: Arc<dyn MemoryPort>, vcs: Arc<dyn ArtifactStore>) -> Self {
        Self { port, vcs }
    }

    /// Record an artifact version change as a durable [`Episode`].
    ///
    /// Writes an `Episode` tagged `recipe=ArtifactHistory` via
    /// [`MemoryPort::project_by_conversation`].  The episode's `metadata` map
    /// carries the `artifact_id`, `version_ref` (hex@timestamp), and
    /// `conversation_id` for later recall and filtering.
    ///
    /// # Deviation from Task 4 spec
    ///
    /// `session_id` is required because `MemoryPort::project_by_conversation`
    /// mandates it.  The task signature omitted it; this is the honest fix.
    ///
    /// # Errors
    ///
    /// Propagates any error from the memory backend.
    pub async fn record_change(
        &self,
        session_id: SessionId,
        artifact_id: ArtifactId,
        version: VersionRef,
        conversation_id: ConversationId,
        summary: String,
        lines_added: usize,
        lines_removed: usize,
    ) -> HeliosResult<EpisodeId> {
        let episode_id = EpisodeId::new();

        // Build metadata map for structural querying on recall.
        let mut metadata = serde_json::Map::new();
        metadata.insert(
            KEY_RECIPE.into(),
            serde_json::Value::String(RECIPE_TAG.into()),
        );
        metadata.insert(
            KEY_ARTIFACT_ID.into(),
            serde_json::Value::String(artifact_id.to_string()),
        );
        metadata.insert(
            KEY_VERSION_REF.into(),
            serde_json::Value::String(version.to_string()),
        );
        metadata.insert(
            KEY_CONVERSATION_ID.into(),
            serde_json::Value::String(conversation_id.to_string()),
        );
        metadata.insert(
            KEY_LINES_ADDED.into(),
            serde_json::Value::Number(serde_json::Number::from(lines_added)),
        );
        metadata.insert(
            KEY_LINES_REMOVED.into(),
            serde_json::Value::Number(serde_json::Number::from(lines_removed)),
        );

        // Encode the episode as a UserPrompt event carrying the summary text.
        // The metadata map is the structural payload; the content is human-readable.
        let content =
            format!("ArtifactHistory: artifact={artifact_id} version={version} summary={summary}");

        let episode = Episode {
            id: episode_id,
            source: format!("{RECIPE_SOURCE}/{artifact_id}"),
            content,
            t_ref: Some(chrono::Utc::now()),
            hlc: HlcStamp::ZERO, // overwritten by Lunaris on ingest
            conversation_id: Some(conversation_id),
            metadata,
        };

        // Project via the port — the event wrapper carries the episode in its
        // UserPrompt text field; we use the structured episode path directly.
        // `project_by_conversation` accepts `AgentEvent`, so we emit a
        // UserPrompt whose text is the episode JSON.  The Lunaris backend stores
        // the full JSON; the InMemory backend stores only the text.
        //
        // NOTE: Lunaris natively stores `Episode` objects when given a
        // `UserPrompt` event — the engine encodes episodes as `UserPrompt`
        // events in the official write path.  The `episode_id` is embedded in
        // the JSON so recall can round-trip it.
        let event = AgentEvent::UserPrompt {
            text: serde_json::to_string(&episode).unwrap_or_else(|_| episode.content.clone()),
        };

        self.port
            .project_by_conversation(session_id, conversation_id, &event)
            .await?;

        Ok(episode_id)
    }

    /// Return all recorded versions of `artifact_id`, chronologically ordered
    /// (oldest first), limited to `limit` entries.
    ///
    /// Uses `MemoryPort::recall` scoped to `session_id`.  Episodes are
    /// post-filtered by `artifact_id` in metadata.
    ///
    /// # Errors
    ///
    /// Propagates any error from the memory backend.
    pub async fn history(
        &self,
        session_id: SessionId,
        artifact_id: ArtifactId,
        limit: usize,
    ) -> HeliosResult<Vec<Episode>> {
        let query = RecallQuery {
            session_id,
            query: format!("ArtifactHistory artifact={artifact_id}"),
            top_k: u32::try_from(limit.saturating_mul(4)).unwrap_or(u32::MAX), // over-fetch, then filter
            filter: None,
            as_of: None,
            conversation_id: None,
        };

        let episodes = self.port.recall(query).await?;

        let mut filtered: Vec<Episode> = episodes
            .into_iter()
            .filter(|ep| is_artifact_episode(ep, &artifact_id))
            .collect();

        // Chronological (ascending HLC) — oldest first.
        filtered.sort_by_key(|ep| ep.hlc);
        filtered.truncate(limit);
        Ok(filtered)
    }

    /// Return all `(ArtifactId, VersionRef)` pairs recorded by a given
    /// conversation, in chronological order.
    ///
    /// # Errors
    ///
    /// Propagates any error from the memory backend.
    pub async fn versions_by_conversation(
        &self,
        session_id: SessionId,
        conversation_id: ConversationId,
    ) -> HeliosResult<Vec<(ArtifactId, VersionRef)>> {
        let query = RecallQuery {
            session_id,
            query: format!("ArtifactHistory conversation={conversation_id}"),
            top_k: 1024,
            filter: None,
            as_of: None,
            conversation_id: Some(conversation_id),
        };

        let episodes = self.port.recall(query).await?;

        let mut pairs: Vec<(HlcStamp, ArtifactId, VersionRef)> = episodes
            .into_iter()
            .filter(is_recipe_episode)
            .filter_map(|ep| extract_artifact_version(&ep))
            .collect();

        // Chronological — oldest first.
        pairs.sort_by_key(|(hlc, _, _)| *hlc);

        Ok(pairs.into_iter().map(|(_, aid, vr)| (aid, vr)).collect())
    }

    /// Compute a diff between two artifact versions by delegating to the VCS
    /// backend.
    ///
    /// The `artifact_id` must match the string key the [`ArtifactStore`]
    /// recognizes.  Both `from` and `to` are [`VersionRef`]s previously
    /// returned from `record_change`.
    ///
    /// # Errors
    ///
    /// Propagates any [`helios_vcs`] or memory error.
    pub async fn diff_at(
        &self,
        artifact_id: &str,
        from: VersionRef,
        to: VersionRef,
    ) -> HeliosResult<DiffPlan> {
        self.vcs.diff(artifact_id, from, to).await
    }
}

// ── private helpers ──────────────────────────────────────────────────────────

/// Return `true` if `ep` was written by this recipe.
fn is_recipe_episode(ep: &Episode) -> bool {
    ep.metadata
        .get(KEY_RECIPE)
        .and_then(|v| v.as_str())
        .is_some_and(|s| s == RECIPE_TAG)
}

/// Return `true` if `ep` belongs to `artifact_id`.
fn is_artifact_episode(ep: &Episode, artifact_id: &ArtifactId) -> bool {
    if !is_recipe_episode(ep) {
        return false;
    }
    ep.metadata
        .get(KEY_ARTIFACT_ID)
        .and_then(|v| v.as_str())
        .is_some_and(|s| s == artifact_id.to_string())
}

/// Extract `(HlcStamp, ArtifactId, VersionRef)` from an episode's metadata.
fn extract_artifact_version(ep: &Episode) -> Option<(HlcStamp, ArtifactId, VersionRef)> {
    let art_str = ep.metadata.get(KEY_ARTIFACT_ID).and_then(|v| v.as_str())?;
    let ver_str = ep.metadata.get(KEY_VERSION_REF).and_then(|v| v.as_str())?;

    let artifact_id: ArtifactId = art_str.parse().ok()?;
    let version_ref: VersionRef = ver_str.parse().ok()?;
    Some((ep.hlc, artifact_id, version_ref))
}

// ── tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use async_trait::async_trait;
    use helios_core::{
        error::{HeliosError, HeliosResult, MemoryError},
        event::AgentEvent,
        id::{ArtifactId, ConversationId, HlcStamp, SessionId},
        memory::{CompactionReport, Episode, Lsn, RecallQuery, RetrievedEpisode, ScratchpadHit},
        traits::{MemoryPort, ScratchpadPort},
    };
    use helios_vcs::{ArtifactStore, DiffHunk, DiffPlan, VersionRef};

    use super::ArtifactHistory;

    // ── mock MemoryPort ──────────────────────────────────────────────────────

    /// Minimal in-memory MemoryPort sufficient for recipe tests.
    ///
    /// Stores episodes in a `Vec` (insert-ordered); recall returns everything
    /// (the recipe filters in-process, which matches production semantics for
    /// test correctness purposes).
    #[derive(Default)]
    struct MockMemoryPort {
        episodes: Mutex<Vec<Episode>>,
        lsn: Mutex<u64>,
    }

    impl MockMemoryPort {
        fn new() -> Arc<Self> {
            Arc::new(Self::default())
        }

        /// Return a snapshot of stored episodes (for test assertions).
        fn stored(&self) -> Vec<Episode> {
            self.episodes.lock().expect("mock lock poisoned").clone()
        }
    }

    #[async_trait]
    impl MemoryPort for MockMemoryPort {
        async fn project_by_conversation(
            &self,
            _session_id: SessionId,
            conversation_id: ConversationId,
            event: &AgentEvent,
        ) -> HeliosResult<Lsn> {
            // Decode the episode JSON from the UserPrompt text.
            let episode: Episode = match event {
                AgentEvent::UserPrompt { text } => serde_json::from_str(text).map_err(|e| {
                    HeliosError::Memory(MemoryError(format!(
                        "mock: failed to parse episode JSON: {e}"
                    )))
                })?,
                _ => {
                    return Err(HeliosError::Memory(MemoryError(
                        "mock: unexpected AgentEvent variant".into(),
                    )));
                },
            };

            let mut lsn = self.lsn.lock().expect("mock lock poisoned");
            *lsn += 1;
            let seq = *lsn;
            drop(lsn);

            let mut episodes = self.episodes.lock().expect("mock lock poisoned");
            // Stamp a deterministic HLC from the sequence number so chronological
            // ordering is predictable in tests.
            let mut ep = episode;
            ep.hlc = HlcStamp::from_parts(seq, 0, 0);
            ep.conversation_id = Some(conversation_id);
            episodes.push(ep);

            Ok(Lsn {
                wall_ms: seq,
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
            Arc::new(NullScratchpad)
        }

        async fn recall_by_conversation(
            &self,
            _conversation_id: ConversationId,
            query: RecallQuery,
        ) -> HeliosResult<Vec<Episode>> {
            self.recall(query).await
        }

        async fn wait_for_compaction_by_conversation(
            &self,
            _conversation_id: ConversationId,
            _lsn: Lsn,
        ) -> HeliosResult<()> {
            Ok(())
        }

        /// Return all stored episodes (no ranking — sufficient for recipe tests).
        async fn recall(&self, query: RecallQuery) -> HeliosResult<Vec<Episode>> {
            let episodes = self.episodes.lock().expect("mock lock poisoned");
            let result: Vec<Episode> = episodes
                .iter()
                .filter(|ep| {
                    // Session-scope filter: source must contain session_id.
                    let sid = query.session_id.to_string();
                    // MockMemoryPort does not enforce session scoping in tests;
                    // all stored episodes are returned and the recipe filters them.
                    let _ = sid;
                    // Optional conversation filter.
                    if let Some(cid) = query.conversation_id {
                        ep.conversation_id == Some(cid)
                    } else {
                        true
                    }
                })
                .cloned()
                .collect();
            Ok(result)
        }
    }

    struct NullScratchpad;

    #[async_trait]
    impl ScratchpadPort for NullScratchpad {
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

    // ── mock ArtifactStore ───────────────────────────────────────────────────

    /// Minimal ArtifactStore that records committed versions and returns
    /// pre-configured diffs.
    #[derive(Default)]
    struct MockArtifactStore {
        /// Canned diff result to return from `diff()`.
        canned_diff: Option<DiffPlan>,
    }

    impl MockArtifactStore {
        fn new_with_diff(diff: DiffPlan) -> Arc<Self> {
            Arc::new(Self {
                canned_diff: Some(diff),
            })
        }

        fn new_empty() -> Arc<Self> {
            Arc::new(Self::default())
        }
    }

    #[async_trait]
    impl ArtifactStore for MockArtifactStore {
        async fn commit_artifact(
            &self,
            _artifact_id: &str,
            _content: &[u8],
            _message: &str,
        ) -> HeliosResult<VersionRef> {
            Ok(VersionRef {
                oid: [1u8; 20],
                timestamp: 1,
            })
        }

        async fn list_versions(&self, _artifact_id: &str) -> HeliosResult<Vec<VersionRef>> {
            Ok(vec![])
        }

        async fn diff(
            &self,
            _artifact_id: &str,
            from: VersionRef,
            to: VersionRef,
        ) -> HeliosResult<DiffPlan> {
            if let Some(ref d) = self.canned_diff {
                Ok(d.clone())
            } else {
                Ok(DiffPlan {
                    from,
                    to,
                    hunks: vec![],
                    lines_added: 0,
                    lines_removed: 0,
                })
            }
        }
    }

    // ── helpers ──────────────────────────────────────────────────────────────

    fn make_version(byte: u8, timestamp: i64) -> VersionRef {
        VersionRef {
            oid: [byte; 20],
            timestamp,
        }
    }

    fn make_recipe(port: Arc<dyn MemoryPort>, vcs: Arc<dyn ArtifactStore>) -> ArtifactHistory {
        ArtifactHistory::new(port, vcs)
    }

    // ── tests ────────────────────────────────────────────────────────────────

    /// T1: record_change persists an Episode with artifact citation in metadata.
    #[tokio::test]
    async fn test_record_change_persists_episode_with_artifact_citation() {
        let port = MockMemoryPort::new();
        let recipe = make_recipe(port.clone(), MockArtifactStore::new_empty());

        let session_id = SessionId::new();
        let artifact_id = ArtifactId::new();
        let version = make_version(0xaa, 1_000);
        let conversation_id = ConversationId::new();

        let ep_id = recipe
            .record_change(
                session_id,
                artifact_id,
                version,
                conversation_id,
                "initial commit".into(),
                5,
                2,
            )
            .await
            .expect("record_change must succeed");

        // Verify the episode was persisted.
        let stored = port.stored();
        assert_eq!(stored.len(), 1, "exactly one episode must be stored");

        let ep = &stored[0];
        assert_eq!(ep.id, ep_id, "episode id must match returned EpisodeId");
        assert_eq!(
            ep.conversation_id,
            Some(conversation_id),
            "conversation_id must be stored on episode"
        );

        // Citation: artifact_id and version_ref in metadata.
        assert_eq!(
            ep.metadata["recipe"].as_str(),
            Some("ArtifactHistory"),
            "recipe tag must be present"
        );
        assert!(
            ep.metadata["artifact_id"]
                .as_str()
                .unwrap_or("")
                .contains("art_"),
            "artifact_id must be stored with prefix"
        );
        assert!(
            ep.metadata["version_ref"]
                .as_str()
                .unwrap_or("")
                .contains("@1000"),
            "version_ref timestamp must be stored"
        );
    }

    /// T2: history returns episodes ordered chronologically (oldest first).
    #[tokio::test]
    async fn test_history_returns_chronologically_ordered_versions() {
        let port = MockMemoryPort::new();
        let recipe = make_recipe(port.clone(), MockArtifactStore::new_empty());

        let session_id = SessionId::new();
        let artifact_id = ArtifactId::new();
        let conv_id = ConversationId::new();

        // Record three changes in sequence.
        recipe
            .record_change(
                session_id,
                artifact_id,
                make_version(0x01, 100),
                conv_id,
                "v1".into(),
                1,
                0,
            )
            .await
            .expect("record v1");
        recipe
            .record_change(
                session_id,
                artifact_id,
                make_version(0x02, 200),
                conv_id,
                "v2".into(),
                2,
                0,
            )
            .await
            .expect("record v2");
        recipe
            .record_change(
                session_id,
                artifact_id,
                make_version(0x03, 300),
                conv_id,
                "v3".into(),
                3,
                0,
            )
            .await
            .expect("record v3");

        let history = recipe
            .history(session_id, artifact_id, 10)
            .await
            .expect("history must succeed");

        assert_eq!(history.len(), 3, "all 3 versions must be returned");

        // Chronological: HLC wall_ms increases (1, 2, 3 — assigned by mock).
        let hlcs: Vec<u64> = history.iter().map(|ep| ep.hlc.wall_ms).collect();
        let mut sorted = hlcs.clone();
        sorted.sort_unstable();
        assert_eq!(hlcs, sorted, "episodes must be in chronological order");
    }

    /// T3: versions_by_conversation filters by ConversationId.
    #[tokio::test]
    async fn test_versions_by_conversation_filters_by_conversation_id() {
        let port = MockMemoryPort::new();
        let recipe = make_recipe(port.clone(), MockArtifactStore::new_empty());

        let session_id = SessionId::new();
        let artifact_id = ArtifactId::new();
        let conv_a = ConversationId::new();
        let conv_b = ConversationId::new();

        // Two changes under conv_a, one under conv_b.
        recipe
            .record_change(
                session_id,
                artifact_id,
                make_version(0xaa, 1),
                conv_a,
                "a1".into(),
                1,
                0,
            )
            .await
            .expect("record a1");
        recipe
            .record_change(
                session_id,
                artifact_id,
                make_version(0xbb, 2),
                conv_a,
                "a2".into(),
                2,
                0,
            )
            .await
            .expect("record a2");
        recipe
            .record_change(
                session_id,
                artifact_id,
                make_version(0xcc, 3),
                conv_b,
                "b1".into(),
                3,
                0,
            )
            .await
            .expect("record b1");

        let pairs_a = recipe
            .versions_by_conversation(session_id, conv_a)
            .await
            .expect("versions_by_conversation conv_a");
        assert_eq!(pairs_a.len(), 2, "conv_a must see exactly 2 versions");
        assert!(
            pairs_a
                .iter()
                .all(|(_, vr)| vr.oid[0] == 0xaa || vr.oid[0] == 0xbb),
            "conv_a versions must have oid 0xaa or 0xbb"
        );

        let pairs_b = recipe
            .versions_by_conversation(session_id, conv_b)
            .await
            .expect("versions_by_conversation conv_b");
        assert_eq!(pairs_b.len(), 1, "conv_b must see exactly 1 version");
        assert_eq!(pairs_b[0].1.oid[0], 0xcc, "conv_b version oid must be 0xcc");
    }

    /// T4: diff_at delegates to vcs and returns DiffPlan.
    #[tokio::test]
    async fn test_diff_at_delegates_to_vcs_and_returns_diff_plan() {
        let canned = DiffPlan {
            from: make_version(0x01, 1),
            to: make_version(0x02, 2),
            hunks: vec![DiffHunk {
                old_start: 0,
                old_lines: 1,
                new_start: 0,
                new_lines: 2,
                content: "-old\n+new\n+extra\n".into(),
                ast_block_tag: None,
                containing_symbols: Vec::new(),
            }],
            lines_added: 2,
            lines_removed: 1,
        };

        let port = MockMemoryPort::new();
        let recipe = make_recipe(port, MockArtifactStore::new_with_diff(canned.clone()));

        let diff = recipe
            .diff_at("src/main.rs", make_version(0x01, 1), make_version(0x02, 2))
            .await
            .expect("diff_at must succeed");

        assert_eq!(diff.lines_added, 2);
        assert_eq!(diff.lines_removed, 1);
        assert_eq!(diff.hunks.len(), 1);
        assert_eq!(diff.hunks[0].content, "-old\n+new\n+extra\n");
    }

    /// T5: empty artifact (no prior records) returns empty history.
    #[tokio::test]
    async fn test_empty_artifact_returns_empty_history() {
        let port = MockMemoryPort::new();
        let recipe = make_recipe(port, MockArtifactStore::new_empty());

        let session_id = SessionId::new();
        let artifact_id = ArtifactId::new();

        let history = recipe
            .history(session_id, artifact_id, 10)
            .await
            .expect("history on empty artifact must succeed");

        assert!(
            history.is_empty(),
            "history of an artifact with no records must be empty"
        );
    }

    /// T6: citation includes both artifact_id and version sha (oid bytes).
    #[tokio::test]
    async fn test_citation_includes_artifact_id_and_version_sha() {
        let port = MockMemoryPort::new();
        let recipe = make_recipe(port.clone(), MockArtifactStore::new_empty());

        let session_id = SessionId::new();
        let artifact_id = ArtifactId::new();
        // Distinctive oid so we can assert the sha appears in stored metadata.
        let version = VersionRef {
            oid: [
                0xde, 0xad, 0xbe, 0xef, 0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, 0xfe, 0xdc,
                0xba, 0x98, 0x76, 0x54, 0x32, 0x10,
            ],
            timestamp: 1_714_400_000,
        };
        let conv_id = ConversationId::new();

        recipe
            .record_change(
                session_id,
                artifact_id,
                version,
                conv_id,
                "test".into(),
                0,
                0,
            )
            .await
            .expect("record_change must succeed");

        let stored = port.stored();
        let ep = &stored[0];

        // artifact_id citation.
        let stored_art = ep.metadata["artifact_id"].as_str().unwrap_or("");
        let expected_art = artifact_id.to_string();
        assert_eq!(
            stored_art, expected_art,
            "artifact_id in metadata must match"
        );

        // version_ref citation — must contain the hex sha prefix.
        let stored_ver = ep.metadata["version_ref"].as_str().unwrap_or("");
        assert!(
            stored_ver.starts_with("deadbeef"),
            "version_ref must start with hex oid: got {stored_ver}"
        );
        assert!(
            stored_ver.contains("@1714400000"),
            "version_ref must contain timestamp: got {stored_ver}"
        );
    }
}
