//! `ErrorPatterns` recipe — recurring error signatures + fixes (REC-09).
//!
//! [`ErrorPatterns`] records recurring error signatures and the fix episodes
//! that resolved them. Drives `Reflect`'s revision quality: after the same
//! error → same fix cycle is observed ≥ 3 times, the consolidator writes a
//! pattern entry. Later runs can recall matching patterns to skip re-learning.
//!
//! # Storage strategy
//!
//! Episodes use a **global** namespace: the stable [`ConversationId`] is
//! derived from the fixed sentinel `"helios:error-patterns"` — error patterns
//! are machine-global heuristics, not project-specific. A
//! `"helios.signature"` metadata tag is written on every episode as a
//! defense-in-depth isolation guard between distinct signatures.
//!
//! # Metadata keys
//!
//! | key | value |
//! |-----|-------|
//! | `"helios.recipe"` | `"error_patterns"` |
//! | `"helios.signature"` | error signature string |
//! | `"helios.occurrences"` | JSON number |
//! | `"helios.last_seen_hlc_wall"` | JSON number (HLC wall as u64) |
//! | `"helios.fix_episodes"` | JSON array of EpisodeId display strings |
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

/// Metadata key marking episodes as belonging to the `ErrorPatterns` recipe.
const META_RECIPE: &str = "helios.recipe";
/// Value written to [`META_RECIPE`] for all episodes produced by this recipe.
const META_RECIPE_VAL: &str = "error_patterns";
/// Metadata key storing the error signature string.
const META_SIGNATURE: &str = "helios.signature";
/// Metadata key storing the occurrence count as a JSON number.
const META_OCCURRENCES: &str = "helios.occurrences";
/// Metadata key storing the HLC wall timestamp of the last observation.
const META_LAST_SEEN: &str = "helios.last_seen_hlc_wall";
/// Metadata key storing fix episodes as a JSON array of [`EpisodeId`] display strings.
const META_FIX_EPISODES: &str = "helios.fix_episodes";

/// Sentinel string from which the global `ConversationId` is derived.
const GLOBAL_SENTINEL: &str = "helios:error-patterns";

// ── Return type ──────────────────────────────────────────────────────────────

/// A single error pattern retrieved from the store.
#[derive(Clone, Debug, PartialEq)]
pub struct ErrorPattern {
    /// The recipe-layer [`EpisodeId`] assigned when the pattern was recorded.
    pub episode_id: EpisodeId,
    /// Normalized error signature string.
    pub signature: String,
    /// [`EpisodeId`] display strings of fix episodes that resolved this error.
    pub fix_episodes: Vec<String>,
    /// Number of times this error + fix cycle has been observed.
    pub occurrences: u32,
    /// HLC wall timestamp of the most recent observation.
    pub last_seen_hlc_wall: u64,
}

// ── ErrorPatterns ─────────────────────────────────────────────────────────────

/// Global error-pattern index recipe.
///
/// Stores and retrieves machine-global error signatures + fix references.
/// All episodes are stored under a single stable `ConversationId` derived
/// from the sentinel `"helios:error-patterns"`.
pub struct ErrorPatterns {
    port: Arc<dyn MemoryPort>,
}

impl ErrorPatterns {
    /// Construct a new recipe handle.
    ///
    /// No I/O occurs at construction.
    #[must_use]
    pub fn new(port: Arc<dyn MemoryPort>) -> Self {
        Self { port }
    }

    /// Return the stable global [`ConversationId`] used for all error patterns.
    #[must_use]
    pub fn global_conversation_id() -> ConversationId {
        derive_cid(GLOBAL_SENTINEL)
    }

    /// Record an error pattern.
    ///
    /// # Arguments
    ///
    /// - `signature` — normalized error signature (first 256 bytes of the error
    ///   message, normalized). Used as the primary lookup key.
    /// - `fix_episodes` — [`EpisodeId`]s of episodes that describe the fix.
    /// - `occurrences` — number of times this error + fix cycle was observed.
    ///
    /// # Errors
    ///
    /// Propagates any port error as [`HeliosError::Memory`].
    pub async fn record_pattern(
        &self,
        signature: String,
        fix_episodes: Vec<EpisodeId>,
        occurrences: u32,
    ) -> HeliosResult<EpisodeId> {
        let fix_json: Vec<serde_json::Value> = fix_episodes
            .iter()
            .map(|id| serde_json::Value::String(id.to_string()))
            .collect();

        // Use current wall time as the HLC wall proxy (u64 secs since epoch).
        let last_seen_hlc_wall = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());

        let episode_id = EpisodeId::new();

        let payload = serde_json::json!({
            META_RECIPE:      META_RECIPE_VAL,
            META_SIGNATURE:   &signature,
            META_OCCURRENCES: occurrences,
            META_LAST_SEEN:   last_seen_hlc_wall,
            META_FIX_EPISODES: fix_json,
            "helios.episode_id": episode_id.to_string(),
            "content": &signature,
        });

        let event = AgentEvent::UserPrompt {
            text: payload.to_string(),
        };

        let cid = Self::global_conversation_id();
        let session = SessionId::new();

        self.port
            .project_by_conversation(session, cid, &event)
            .await
            .map_err(|e| {
                HeliosError::Memory(MemoryError(format!(
                    "ErrorPatterns::record_pattern: port write failed: {e}"
                )))
            })?;

        Ok(episode_id)
    }

    /// Return the top-`k` patterns matching `signature` exactly (by metadata
    /// tag).
    ///
    /// # Errors
    ///
    /// Propagates any [`HeliosError`] from the underlying port recall.
    pub async fn find_by_signature(
        &self,
        signature: &str,
        k: usize,
    ) -> HeliosResult<Vec<ErrorPattern>> {
        let all = self.recall(signature, k.saturating_mul(4).max(64)).await?;
        Ok(all
            .into_iter()
            .filter(|p| p.signature == signature)
            .take(k)
            .collect())
    }

    /// Return the top-`k` patterns matching `query` via hybrid RRF recall.
    ///
    /// # Errors
    ///
    /// Propagates any [`HeliosError`] from the underlying port recall.
    pub async fn recall(&self, query: &str, k: usize) -> HeliosResult<Vec<ErrorPattern>> {
        let cid = Self::global_conversation_id();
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

        let results = episodes
            .into_iter()
            .filter(is_recipe_episode)
            .take(k)
            .filter_map(|ep| parse_pattern(&ep))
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

/// Return `true` when `ep` is an `error_patterns` episode.
fn is_recipe_episode(ep: &helios_core::memory::Episode) -> bool {
    if let Some(r) = ep.metadata.get(META_RECIPE).and_then(|v| v.as_str()) {
        return r == META_RECIPE_VAL;
    }
    serde_json::from_str::<serde_json::Value>(&ep.content)
        .map(|v| v.get(META_RECIPE).and_then(|r| r.as_str()) == Some(META_RECIPE_VAL))
        .unwrap_or(false)
}

/// Parse an [`ErrorPattern`] from an episode's JSON payload.
fn parse_pattern(ep: &helios_core::memory::Episode) -> Option<ErrorPattern> {
    let v: serde_json::Value = serde_json::from_str(&ep.content).ok()?;

    let signature = v.get(META_SIGNATURE).and_then(|s| s.as_str())?.to_owned();
    #[allow(clippy::cast_possible_truncation)]
    let occurrences = v
        .get(META_OCCURRENCES)
        .and_then(serde_json::Value::as_u64)
        .map_or(0, |n| n as u32);
    let last_seen_hlc_wall = v
        .get(META_LAST_SEEN)
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0);
    let fix_episodes = v
        .get(META_FIX_EPISODES)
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
    let episode_id = episode_id_str.parse::<EpisodeId>().unwrap_or(ep.id);

    Some(ErrorPattern {
        episode_id,
        signature,
        fix_episodes,
        occurrences,
        last_seen_hlc_wall,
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

    // ── Test 1: record_pattern persists signature ────────────────────────────

    #[tokio::test]
    async fn record_pattern_persists_signature() {
        let port = StubPort::new();
        let recipe = ErrorPatterns::new(port.clone() as Arc<dyn MemoryPort>);

        recipe
            .record_pattern("borrow checker violation".to_string(), vec![], 1)
            .await
            .expect("record should succeed");

        let eps = port.episodes.lock().expect("lock");
        assert_eq!(eps.len(), 1);
        let sig = eps[0]
            .metadata
            .get(META_SIGNATURE)
            .and_then(|v| v.as_str())
            .expect("helios.signature must be in metadata");
        assert_eq!(sig, "borrow checker violation");
    }

    // ── Test 2: find_by_signature returns matching entries ───────────────────

    #[tokio::test]
    async fn find_by_signature_returns_matching_entries() {
        let port = StubPort::new();
        let recipe = ErrorPatterns::new(port.clone() as Arc<dyn MemoryPort>);

        recipe
            .record_pattern("borrow checker violation".to_string(), vec![], 3)
            .await
            .expect("record pattern");

        let matches = recipe
            .find_by_signature("borrow checker violation", 10)
            .await
            .expect("find_by_signature");
        assert_eq!(matches.len(), 1, "one match found");
        assert_eq!(matches[0].signature, "borrow checker violation");
        assert_eq!(matches[0].occurrences, 3);
    }

    // ── Test 3: find_by_signature cross-contamination check ─────────────────

    #[tokio::test]
    async fn find_by_signature_cross_contamination() {
        let port = StubPort::new();
        let recipe = ErrorPatterns::new(port.clone() as Arc<dyn MemoryPort>);

        recipe
            .record_pattern("error type A".to_string(), vec![], 5)
            .await
            .expect("record A");
        recipe
            .record_pattern("error type B".to_string(), vec![], 2)
            .await
            .expect("record B");

        let matches_a = recipe
            .find_by_signature("error type A", 10)
            .await
            .expect("find A");
        assert_eq!(matches_a.len(), 1, "A must not see B's pattern");
        assert_eq!(matches_a[0].signature, "error type A");

        let matches_b = recipe
            .find_by_signature("error type B", 10)
            .await
            .expect("find B");
        assert_eq!(matches_b.len(), 1, "B must not see A's pattern");
        assert_eq!(matches_b[0].signature, "error type B");
    }

    // ── Test 4: occurrences stored as number in metadata ────────────────────

    #[tokio::test]
    async fn occurrences_stored_as_number_in_metadata() {
        let port = StubPort::new();
        let recipe = ErrorPatterns::new(port.clone() as Arc<dyn MemoryPort>);

        recipe
            .record_pattern("some error".to_string(), vec![], 7)
            .await
            .expect("record");

        let eps = port.episodes.lock().expect("lock");
        let occurrences = eps[0]
            .metadata
            .get(META_OCCURRENCES)
            .and_then(serde_json::Value::as_u64)
            .expect("helios.occurrences must be a number in metadata");
        assert_eq!(occurrences, 7, "occurrences must match what was recorded");
    }

    // ── Test 5: fix_episodes roundtrip from metadata ─────────────────────────

    #[tokio::test]
    async fn fix_episodes_roundtrip_from_metadata() {
        let port = StubPort::new();
        let recipe = ErrorPatterns::new(port.clone() as Arc<dyn MemoryPort>);

        let fix1 = EpisodeId::new();
        let fix2 = EpisodeId::new();

        recipe
            .record_pattern("nullable dereference".to_string(), vec![fix1, fix2], 4)
            .await
            .expect("record with fix episodes");

        let patterns = recipe
            .find_by_signature("nullable dereference", 10)
            .await
            .expect("find");
        assert_eq!(patterns.len(), 1);
        assert_eq!(
            patterns[0].fix_episodes.len(),
            2,
            "both fix episodes must round-trip"
        );
        assert!(
            patterns[0].fix_episodes[0].starts_with("ep_"),
            "fix episode must have ep_ prefix"
        );
    }

    // ── Test 6: recall semantic query matches signature text ─────────────────

    #[tokio::test]
    async fn recall_semantic_query_matches_signature_text() {
        let port = StubPort::new();
        let recipe = ErrorPatterns::new(port.clone() as Arc<dyn MemoryPort>);

        recipe
            .record_pattern("lifetime mismatch in generic bound".to_string(), vec![], 2)
            .await
            .expect("record");

        let results = recipe
            .recall("lifetime mismatch", 10)
            .await
            .expect("recall");
        assert_eq!(results.len(), 1, "recall must return the pattern");
        assert!(
            results[0].signature.contains("lifetime mismatch"),
            "signature text must be preserved"
        );
    }
}
