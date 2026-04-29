//! `ToolOutcomes` recipe — per-session tool call index (REC-08).
//!
//! [`ToolOutcomes`] records every tool call and its result, queryable by
//! `tool_id`, path, or exit code. Powers "did `cargo test` pass yesterday?".
//! Entries are append-only; old entries are naturally ranked lower by HLC.
//! No TTL, no merge.
//!
//! # Storage strategy
//!
//! Episodes are written via [`MemoryPort::project_by_conversation`] using
//! the standard JSON payload envelope. A stable [`ConversationId`] is derived
//! from `"tool_outcomes:{session_id}"` via deterministic dual-FNV-1a-64
//! hashing — session-scoped, unlike SemanticFacts/SkillMemory.
//!
//! # Metadata keys
//!
//! | key | value |
//! |-----|-------|
//! | `"helios.recipe"` | `"tool_outcomes"` |
//! | `"helios.tool_id"` | tool name string |
//! | `"helios.exit_code"` | JSON number (0 = success, -1 = no exit code) |
//! | `"helios.session_id"` | session_id display string |
//!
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

/// Metadata key marking episodes as belonging to the `ToolOutcomes` recipe.
const META_RECIPE: &str = "helios.recipe";
/// Value written to [`META_RECIPE`] for all episodes produced by this recipe.
const META_RECIPE_VAL: &str = "tool_outcomes";
/// Metadata key storing the tool name.
const META_TOOL_ID: &str = "helios.tool_id";
/// Metadata key storing the exit code as a JSON number.
const META_EXIT_CODE: &str = "helios.exit_code";
/// Metadata key storing the session_id display string.
const META_SESSION_ID: &str = "helios.session_id";

// ── Return type ──────────────────────────────────────────────────────────────

/// A single tool outcome retrieved from the store.
#[derive(Clone, Debug, PartialEq)]
pub struct ToolOutcome {
    /// The recipe-layer [`EpisodeId`] assigned when the outcome was recorded.
    pub episode_id: EpisodeId,
    /// The tool name.
    pub tool_id: String,
    /// Arguments passed to the tool (arbitrary JSON).
    pub args: serde_json::Value,
    /// Tool result text.
    pub result: String,
    /// Exit code: 0 = success, non-zero = failure, -1 = no exit code.
    pub exit_code: i32,
}

// ── ToolOutcomes ─────────────────────────────────────────────────────────────

/// Session-scoped tool call index recipe.
///
/// Bound to a single `session_id` at construction; episodes are stored under
/// a deterministic `ConversationId` derived from
/// `"tool_outcomes:{session_id}"`.
pub struct ToolOutcomes {
    port: Arc<dyn MemoryPort>,
    session_id: SessionId,
}

impl ToolOutcomes {
    /// Construct a new recipe handle for `session_id`.
    ///
    /// No I/O occurs at construction.
    #[must_use]
    pub fn new(port: Arc<dyn MemoryPort>, session_id: SessionId) -> Self {
        Self { port, session_id }
    }

    /// Return the stable [`ConversationId`] used for all storage under this
    /// session's tool outcomes.
    #[must_use]
    pub fn session_conversation_id(&self) -> ConversationId {
        derive_cid(&format!("tool_outcomes:{}", self.session_id))
    }

    /// Record a tool call outcome.
    ///
    /// # Arguments
    ///
    /// - `tool_id` — name of the tool invoked.
    /// - `args` — arguments passed to the tool as a JSON value.
    /// - `result` — tool output text.
    /// - `exit_code` — 0 for success, non-zero for failure, -1 if not applicable.
    ///
    /// # Errors
    ///
    /// Propagates any port error as [`HeliosError::Memory`].
    pub async fn record(
        &self,
        tool_id: String,
        args: serde_json::Value,
        result: String,
        exit_code: i32,
    ) -> HeliosResult<EpisodeId> {
        let episode_id = EpisodeId::new();

        let payload = serde_json::json!({
            META_RECIPE:     META_RECIPE_VAL,
            META_TOOL_ID:    &tool_id,
            META_EXIT_CODE:  exit_code,
            META_SESSION_ID: self.session_id.to_string(),
            "helios.episode_id": episode_id.to_string(),
            "helios.args":   args,
            "content":       &result,
        });

        let event = AgentEvent::UserPrompt {
            text: payload.to_string(),
        };

        let cid = self.session_conversation_id();

        self.port
            .project_by_conversation(self.session_id, cid, &event)
            .await
            .map_err(|e| {
                HeliosError::Memory(MemoryError(format!(
                    "ToolOutcomes::record: port write failed: {e}"
                )))
            })?;

        Ok(episode_id)
    }

    /// Return the top-`k` outcomes for `tool_id` in this session.
    ///
    /// # Errors
    ///
    /// Propagates any [`HeliosError`] from the underlying port recall.
    pub async fn recall_by_tool(
        &self,
        tool_id: &str,
        k: usize,
    ) -> HeliosResult<Vec<ToolOutcome>> {
        let all = self.recall(tool_id, k.saturating_mul(4).max(64)).await?;
        Ok(all
            .into_iter()
            .filter(|o| o.tool_id == tool_id)
            .take(k)
            .collect())
    }

    /// Return the top-`k` failed outcomes (non-zero exit code) in this session.
    ///
    /// # Errors
    ///
    /// Propagates any [`HeliosError`] from the underlying port recall.
    pub async fn recall_failures(&self, k: usize) -> HeliosResult<Vec<ToolOutcome>> {
        let all = self.recall("", k.saturating_mul(4).max(64)).await?;
        Ok(all
            .into_iter()
            .filter(|o| o.exit_code != 0)
            .take(k)
            .collect())
    }

    /// Return the top-`k` outcomes matching `query` via hybrid RRF recall.
    ///
    /// # Errors
    ///
    /// Propagates any [`HeliosError`] from the underlying port recall.
    pub async fn recall(&self, query: &str, k: usize) -> HeliosResult<Vec<ToolOutcome>> {
        let cid = self.session_conversation_id();

        let rq = RecallQuery {
            session_id: self.session_id,
            query: query.to_owned(),
            top_k: u32::try_from(k.saturating_mul(4).max(64)).unwrap_or(u32::MAX),
            filter: None,
            as_of: None,
            conversation_id: Some(cid),
        };

        let episodes = self.port.recall_by_conversation(cid, rq).await?;

        let session_str = self.session_id.to_string();
        let results = episodes
            .into_iter()
            .filter(|ep| is_recipe_episode(ep, &session_str))
            .take(k)
            .filter_map(|ep| parse_outcome(&ep))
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

/// Return `true` when `ep` is a `tool_outcomes` episode for `session_id`.
fn is_recipe_episode(ep: &helios_core::memory::Episode, session_id: &str) -> bool {
    if let Some(r) = ep.metadata.get(META_RECIPE).and_then(|v| v.as_str())
        && r == META_RECIPE_VAL
    {
        let sid = ep.metadata.get(META_SESSION_ID).and_then(|v| v.as_str());
        return sid == Some(session_id);
    }
    serde_json::from_str::<serde_json::Value>(&ep.content)
        .map(|v| {
            (v.get(META_RECIPE).and_then(|r| r.as_str()) == Some(META_RECIPE_VAL))
                && (v.get(META_SESSION_ID).and_then(|s| s.as_str()) == Some(session_id))
        })
        .unwrap_or(false)
}

/// Parse a [`ToolOutcome`] from an episode's JSON payload.
fn parse_outcome(ep: &helios_core::memory::Episode) -> Option<ToolOutcome> {
    let v: serde_json::Value = serde_json::from_str(&ep.content).ok()?;

    let tool_id = v.get(META_TOOL_ID).and_then(|t| t.as_str())?.to_owned();
    let result = v.get("content").and_then(|c| c.as_str())?.to_owned();
    #[allow(clippy::cast_possible_truncation)]
    let exit_code = v
        .get(META_EXIT_CODE)
        .and_then(serde_json::Value::as_i64)
        .map(|c| c as i32)
        .unwrap_or(-1);
    let args = v
        .get("helios.args")
        .cloned()
        .unwrap_or(serde_json::Value::Null);

    let episode_id_str = v
        .get("helios.episode_id")
        .and_then(|e| e.as_str())?
        .to_owned();
    let episode_id = episode_id_str.parse::<EpisodeId>().unwrap_or(ep.id);

    Some(ToolOutcome {
        episode_id,
        tool_id,
        args,
        result,
        exit_code,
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

    // ── Test 1: record persists tool_id in metadata ──────────────────────────

    #[tokio::test]
    async fn record_persists_tool_id_in_metadata() {
        let port = StubPort::new();
        let session = SessionId::new();
        let recipe = ToolOutcomes::new(port.clone() as Arc<dyn MemoryPort>, session);

        recipe
            .record(
                "cargo_test".to_string(),
                serde_json::json!({}),
                "all tests passed".to_string(),
                0,
            )
            .await
            .expect("record should succeed");

        let eps = port.episodes.lock().expect("lock");
        assert_eq!(eps.len(), 1);
        let tool_id = eps[0]
            .metadata
            .get(META_TOOL_ID)
            .and_then(|v| v.as_str())
            .expect("helios.tool_id must be in metadata");
        assert_eq!(tool_id, "cargo_test");
    }

    // ── Test 2: recall_by_tool filters to named tool ─────────────────────────

    #[tokio::test]
    async fn recall_by_tool_filters_to_named_tool() {
        let port = StubPort::new();
        let session = SessionId::new();
        let recipe = ToolOutcomes::new(port.clone() as Arc<dyn MemoryPort>, session);

        recipe
            .record(
                "cargo_test".to_string(),
                serde_json::json!({}),
                "tests pass".to_string(),
                0,
            )
            .await
            .expect("record cargo_test");
        recipe
            .record(
                "grep".to_string(),
                serde_json::json!({"pattern": "foo"}),
                "found 3 matches".to_string(),
                0,
            )
            .await
            .expect("record grep");

        let cargo_results = recipe
            .recall_by_tool("cargo_test", 10)
            .await
            .expect("recall_by_tool");
        assert_eq!(cargo_results.len(), 1, "only cargo_test entries returned");
        assert_eq!(cargo_results[0].tool_id, "cargo_test");
    }

    // ── Test 3: recall_failures returns only non-zero exit ───────────────────

    #[tokio::test]
    async fn recall_failures_returns_only_nonzero_exit() {
        let port = StubPort::new();
        let session = SessionId::new();
        let recipe = ToolOutcomes::new(port.clone() as Arc<dyn MemoryPort>, session);

        recipe
            .record(
                "cargo_test".to_string(),
                serde_json::json!({}),
                "pass".to_string(),
                0,
            )
            .await
            .expect("success record");
        recipe
            .record(
                "cargo_build".to_string(),
                serde_json::json!({}),
                "error: expected token".to_string(),
                1,
            )
            .await
            .expect("failure record");
        recipe
            .record(
                "grep".to_string(),
                serde_json::json!({}),
                "no match".to_string(),
                1,
            )
            .await
            .expect("failure record 2");

        let failures = recipe.recall_failures(10).await.expect("recall_failures");
        assert_eq!(failures.len(), 2, "exactly two failures; got {failures:?}");
        for f in &failures {
            assert_ne!(f.exit_code, 0, "all returned outcomes must be failures");
        }
    }

    // ── Test 4: cross-session isolation ──────────────────────────────────────

    #[tokio::test]
    async fn cross_session_isolation() {
        let port = StubPort::new();
        let session_a = SessionId::new();
        let session_b = SessionId::new();

        let recipe_a = ToolOutcomes::new(port.clone() as Arc<dyn MemoryPort>, session_a);
        let recipe_b = ToolOutcomes::new(port.clone() as Arc<dyn MemoryPort>, session_b);

        recipe_a
            .record(
                "tool-a".to_string(),
                serde_json::json!({}),
                "result-a".to_string(),
                0,
            )
            .await
            .expect("record a");
        recipe_b
            .record(
                "tool-b".to_string(),
                serde_json::json!({}),
                "result-b".to_string(),
                0,
            )
            .await
            .expect("record b");

        let outcomes_a = recipe_a.recall("", 100).await.expect("recall a");
        let outcomes_b = recipe_b.recall("", 100).await.expect("recall b");

        assert_eq!(outcomes_a.len(), 1, "session A sees only its outcomes");
        assert_eq!(outcomes_b.len(), 1, "session B sees only its outcomes");
        assert_eq!(outcomes_a[0].tool_id, "tool-a");
        assert_eq!(outcomes_b[0].tool_id, "tool-b");
    }

    // ── Test 5: args JSON roundtrips ─────────────────────────────────────────

    #[tokio::test]
    async fn args_json_roundtrips() {
        let port = StubPort::new();
        let session = SessionId::new();
        let recipe = ToolOutcomes::new(port.clone() as Arc<dyn MemoryPort>, session);

        let complex_args = serde_json::json!({
            "path": "/workspace/helios",
            "flags": ["--all-features", "--workspace"],
            "env": { "RUST_LOG": "debug", "CI": true },
            "timeout_ms": 120000
        });

        recipe
            .record(
                "cargo_test".to_string(),
                complex_args.clone(),
                "passed".to_string(),
                0,
            )
            .await
            .expect("record with complex args");

        let outcomes = recipe.recall("", 10).await.expect("recall");
        assert_eq!(outcomes.len(), 1);
        assert_eq!(
            outcomes[0].args, complex_args,
            "complex args must round-trip through JSON"
        );
    }

    // ── Test 6: recall semantic query matches result text ────────────────────

    #[tokio::test]
    async fn recall_semantic_query_matches_result_text() {
        let port = StubPort::new();
        let session = SessionId::new();
        let recipe = ToolOutcomes::new(port.clone() as Arc<dyn MemoryPort>, session);

        recipe
            .record(
                "cargo_test".to_string(),
                serde_json::json!({}),
                "borrow checker violation in main.rs:42".to_string(),
                1,
            )
            .await
            .expect("record");

        // The stub port returns all episodes for the conversation on any query,
        // so this tests that the result text is preserved and parseable.
        let outcomes = recipe.recall("borrow checker", 10).await.expect("recall");
        assert_eq!(outcomes.len(), 1);
        assert!(
            outcomes[0].result.contains("borrow checker"),
            "result text must be preserved"
        );
    }
}
