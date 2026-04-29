//! `ExtendedCompactor` — maintenance operations for the Phase 20 extended
//! recipes (REC-07 `SkillMemory`, REC-09 `ErrorPatterns`, REC-11
//! `CrossSessionRecall`).
//!
//! Each method reads existing episodes, applies a compaction heuristic, and —
//! for merge operations — writes a consolidated replacement episode via the
//! same [`MemoryPort`] write path. Filter-at-read methods return a count of
//! entries that *would* be filtered on the next read (no physical delete, as
//! the port has no delete API).
//!
//! # Methods
//!
//! | method | description |
//! |--------|-------------|
//! | [`ExtendedCompactor::merge_error_patterns`] | Merge duplicate signatures into one episode per signature; returns merge count written. |
//! | [`ExtendedCompactor::expire_skill_memory`] | Count expired TTL entries (filter-at-read semantics). |
//! | [`ExtendedCompactor::evict_low_score_candidates`] | Count stale low-score cross-session candidates. |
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

// ── Duplicated metadata key constants ────────────────────────────────────────
// These are intentional duplicates of the private consts in each recipe file.
// We do NOT reach into sibling modules; the compactor owns its own copies.

// error_patterns recipe keys
const EP_META_RECIPE: &str = "helios.recipe";
const EP_META_RECIPE_VAL: &str = "error_patterns";
const EP_META_SIGNATURE: &str = "helios.signature";
const EP_META_OCCURRENCES: &str = "helios.occurrences";
const EP_META_LAST_SEEN: &str = "helios.last_seen_hlc_wall";
const EP_META_FIX_EPISODES: &str = "helios.fix_episodes";

// skill_memory recipe keys
const SM_META_RECIPE_VAL: &str = "skill_memory";
const SM_META_TTL: &str = "helios.ttl_unix_secs";

// cross_session_recall recipe keys
const CSR_META_RECIPE_VAL: &str = "cross_session_recall";
const CSR_META_SCORE: &str = "helios.score";

// shared recipe marker
const META_RECIPE: &str = "helios.recipe";

// ── ExtendedCompactor ────────────────────────────────────────────────────────

/// Compaction utility for the Phase 20 extended memory recipes.
///
/// Holds a [`MemoryPort`] reference and an injectable clock function so that
/// TTL/age logic is deterministically testable without sleeping.
pub struct ExtendedCompactor {
    port: Arc<dyn MemoryPort>,
    /// Returns the current Unix wall time in seconds.
    now_fn: Arc<dyn Fn() -> u64 + Send + Sync>,
}

impl ExtendedCompactor {
    /// Construct a new `ExtendedCompactor`.
    ///
    /// `now_fn` is called every time the compactor needs the current wall
    /// time, enabling deterministic tests without sleeping.
    ///
    /// # Examples
    ///
    /// ```ignore
    /// let compactor = ExtendedCompactor::new(port, Arc::new(|| {
    ///     std::time::SystemTime::now()
    ///         .duration_since(std::time::UNIX_EPOCH)
    ///         .map_or(0, |d| d.as_secs())
    /// }));
    /// ```
    #[must_use]
    pub fn new(port: Arc<dyn MemoryPort>, now_fn: Arc<dyn Fn() -> u64 + Send + Sync>) -> Self {
        Self { port, now_fn }
    }

    /// Merge duplicate `ErrorPatterns` episodes that share the same
    /// `"helios.signature"`.
    ///
    /// For each signature that appears more than once, this method writes a
    /// **single merged episode** that:
    /// - sums the `occurrences` fields,
    /// - unions the `fix_episodes` lists (deduplicated, order-preserved),
    /// - carries the maximum `last_seen_hlc_wall`.
    ///
    /// Old duplicate episodes remain in the store (no delete API).
    ///
    /// Returns the number of merged episodes written (one per signature that
    /// had duplicates).
    ///
    /// # Errors
    ///
    /// Propagates any [`HeliosError::Memory`] from the port.
    pub async fn merge_error_patterns(&self, global_cid: ConversationId) -> HeliosResult<u32> {
        let session = SessionId::new();
        let rq = RecallQuery {
            session_id: session,
            query: String::new(),
            top_k: 4096,
            filter: None,
            as_of: None,
            conversation_id: Some(global_cid),
        };

        let episodes = self.port.recall_by_conversation(global_cid, rq).await?;

        // Group error-pattern episodes by signature.
        let mut by_signature: std::collections::HashMap<String, Vec<helios_core::memory::Episode>> =
            std::collections::HashMap::new();

        for ep in episodes {
            if !is_recipe_val(&ep, EP_META_RECIPE_VAL) {
                continue;
            }
            if let Some(s) = parse_str_field(&ep, EP_META_SIGNATURE) {
                by_signature.entry(s).or_default().push(ep);
            }
        }

        let mut merges_written: u32 = 0;

        for (signature, eps) in &by_signature {
            if eps.len() < 2 {
                continue;
            }
            // Merge: sum occurrences, union fix_episodes, max last_seen.
            #[allow(clippy::cast_possible_truncation)]
            let total_occurrences: u32 = eps
                .iter()
                .map(|ep| parse_u64_field(ep, EP_META_OCCURRENCES) as u32)
                .fold(0u32, u32::saturating_add);

            let last_seen = eps
                .iter()
                .map(|ep| parse_u64_field(ep, EP_META_LAST_SEEN))
                .max()
                .unwrap_or(0);

            let mut fix_episodes_seen = std::collections::HashSet::new();
            let mut fix_episodes: Vec<serde_json::Value> = Vec::new();
            for ep in eps {
                let fixes = parse_str_array_field(ep, EP_META_FIX_EPISODES);
                for f in fixes {
                    if fix_episodes_seen.insert(f.clone()) {
                        fix_episodes.push(serde_json::Value::String(f));
                    }
                }
            }

            let merged_id = EpisodeId::new();
            let payload = serde_json::json!({
                EP_META_RECIPE: EP_META_RECIPE_VAL,
                EP_META_SIGNATURE: signature,
                EP_META_OCCURRENCES: total_occurrences,
                EP_META_LAST_SEEN: last_seen,
                EP_META_FIX_EPISODES: fix_episodes,
                "helios.episode_id": merged_id.to_string(),
                "helios.compacted": true,
                "content": signature,
            });

            let event = AgentEvent::UserPrompt {
                text: payload.to_string(),
            };

            self.port
                .project_by_conversation(SessionId::new(), global_cid, &event)
                .await
                .map_err(|e| {
                    HeliosError::Memory(MemoryError(format!(
                        "ExtendedCompactor::merge_error_patterns: write failed: {e}"
                    )))
                })?;

            merges_written = merges_written.saturating_add(1);
        }

        Ok(merges_written)
    }

    /// Count the number of `SkillMemory` entries under `skill_cid` that are
    /// expired at the current wall time.
    ///
    /// No writes are performed — expiry is handled filter-at-read by the
    /// [`SkillMemory`] recipe itself.  This method quantifies how much stale
    /// data exists so the caller can decide whether to act.
    ///
    /// Returns the count of expired entries.
    ///
    /// # Errors
    ///
    /// Propagates any [`HeliosError::Memory`] from the port.
    ///
    /// [`SkillMemory`]: crate::recipes::skill_memory::SkillMemory
    pub async fn expire_skill_memory(&self, skill_cid: ConversationId) -> HeliosResult<u32> {
        let session = SessionId::new();
        let rq = RecallQuery {
            session_id: session,
            query: String::new(),
            top_k: 4096,
            filter: None,
            as_of: None,
            conversation_id: Some(skill_cid),
        };

        let episodes = self.port.recall_by_conversation(skill_cid, rq).await?;
        let now = (self.now_fn)();

        let expired_count = episodes
            .iter()
            .filter(|ep| is_recipe_val(ep, SM_META_RECIPE_VAL))
            .filter(|ep| {
                let ttl = parse_u64_field(ep, SM_META_TTL);
                ttl != 0 && now > ttl
            })
            .count();

        #[allow(clippy::cast_possible_truncation)]
        Ok(expired_count as u32)
    }

    /// Count the number of `CrossSessionRecall` candidates under `project_cid`
    /// that have score < `min_score` **and** whose HLC wall timestamp is older
    /// than `max_age_secs` seconds ago.
    ///
    /// No writes are performed — this is a filter-at-read count.  The caller
    /// can use the result to decide whether to run a more expensive eviction
    /// pass.
    ///
    /// Returns the count of stale low-score candidates.
    ///
    /// # Errors
    ///
    /// Propagates any [`HeliosError::Memory`] from the port.
    pub async fn evict_low_score_candidates(
        &self,
        project_cid: ConversationId,
        min_score: f32,
        max_age_secs: u64,
    ) -> HeliosResult<u32> {
        let session = SessionId::new();
        let rq = RecallQuery {
            session_id: session,
            query: String::new(),
            top_k: 4096,
            filter: None,
            as_of: None,
            conversation_id: Some(project_cid),
        };

        let episodes = self.port.recall_by_conversation(project_cid, rq).await?;
        let now = (self.now_fn)();

        let evict_count = episodes
            .iter()
            .filter(|ep| is_recipe_val(ep, CSR_META_RECIPE_VAL))
            .filter(|ep| {
                #[allow(clippy::cast_possible_truncation)]
                let score = parse_f64_field(ep, CSR_META_SCORE) as f32;
                let hlc_wall = ep.hlc.wall_ms;
                let age_secs = now.saturating_sub(hlc_wall / 1000);
                score < min_score && age_secs > max_age_secs
            })
            .count();

        #[allow(clippy::cast_possible_truncation)]
        Ok(evict_count as u32)
    }
}

// ── Helpers ──────────────────────────────────────────────────────────────────

/// Return `true` when `ep` is tagged with `recipe_val` under `"helios.recipe"`.
fn is_recipe_val(ep: &helios_core::memory::Episode, recipe_val: &str) -> bool {
    if let Some(r) = ep.metadata.get(META_RECIPE).and_then(|v| v.as_str()) {
        return r == recipe_val;
    }
    serde_json::from_str::<serde_json::Value>(&ep.content)
        .map(|v| v.get(META_RECIPE).and_then(|r| r.as_str()) == Some(recipe_val))
        .unwrap_or(false)
}

/// Parse a `&str`-valued field from episode metadata or JSON content.
fn parse_str_field(ep: &helios_core::memory::Episode, key: &str) -> Option<String> {
    if let Some(v) = ep.metadata.get(key).and_then(|v| v.as_str()) {
        return Some(v.to_owned());
    }
    serde_json::from_str::<serde_json::Value>(&ep.content)
        .ok()
        .and_then(|v| v.get(key).and_then(|s| s.as_str()).map(str::to_owned))
}

/// Parse a `u64`-valued field from episode metadata or JSON content.
fn parse_u64_field(ep: &helios_core::memory::Episode, key: &str) -> u64 {
    if let Some(n) = ep.metadata.get(key).and_then(serde_json::Value::as_u64) {
        return n;
    }
    serde_json::from_str::<serde_json::Value>(&ep.content)
        .ok()
        .and_then(|v| v.get(key).and_then(serde_json::Value::as_u64))
        .unwrap_or(0)
}

/// Parse an `f64`-valued field from episode metadata or JSON content.
fn parse_f64_field(ep: &helios_core::memory::Episode, key: &str) -> f64 {
    if let Some(n) = ep.metadata.get(key).and_then(serde_json::Value::as_f64) {
        return n;
    }
    serde_json::from_str::<serde_json::Value>(&ep.content)
        .ok()
        .and_then(|v| v.get(key).and_then(serde_json::Value::as_f64))
        .unwrap_or(0.0)
}

/// Parse a JSON-array-of-strings field from episode metadata or JSON content.
fn parse_str_array_field(ep: &helios_core::memory::Episode, key: &str) -> Vec<String> {
    let from_meta = ep.metadata.get(key).and_then(|v| v.as_array()).map(|arr| {
        arr.iter()
            .filter_map(|x| x.as_str().map(str::to_owned))
            .collect::<Vec<_>>()
    });
    if let Some(v) = from_meta {
        return v;
    }
    serde_json::from_str::<serde_json::Value>(&ep.content)
        .ok()
        .and_then(|v| {
            v.get(key).and_then(|arr| arr.as_array()).map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str().map(str::to_owned))
                    .collect()
            })
        })
        .unwrap_or_default()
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
    use uuid::Uuid;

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

    // ── Helper: fixed-clock compactor ────────────────────────────────────────

    fn compactor_with_clock(port: Arc<dyn MemoryPort>, now: u64) -> ExtendedCompactor {
        ExtendedCompactor::new(port, Arc::new(move || now))
    }

    // ── Helper: derive a fake CID from a string ──────────────────────────────

    fn fake_cid(input: &str) -> ConversationId {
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

    // ── Helper: write a raw error-pattern episode directly ───────────────────

    async fn write_error_pattern(
        port: &Arc<StubPort>,
        cid: ConversationId,
        signature: &str,
        occurrences: u32,
        fix_episodes: Vec<&str>,
        last_seen: u64,
    ) {
        let fix_json: Vec<serde_json::Value> = fix_episodes
            .iter()
            .map(|s| serde_json::Value::String((*s).to_owned()))
            .collect();
        let payload = serde_json::json!({
            "helios.recipe":             "error_patterns",
            "helios.signature":          signature,
            "helios.occurrences":        occurrences,
            "helios.last_seen_hlc_wall": last_seen,
            "helios.fix_episodes":       fix_json,
            "helios.episode_id":         EpisodeId::new().to_string(),
            "content":                   signature,
        });
        let event = AgentEvent::UserPrompt {
            text: payload.to_string(),
        };
        port.project_by_conversation(SessionId::new(), cid, &event)
            .await
            .expect("write_error_pattern");
    }

    // ── Helper: write a raw skill-memory episode ─────────────────────────────

    async fn write_skill_entry(
        port: &Arc<StubPort>,
        cid: ConversationId,
        skill_id: &str,
        key: &str,
        ttl_unix_secs: u64,
        hlc_wall_ms: u64,
    ) {
        let payload = serde_json::json!({
            "helios.recipe":       "skill_memory",
            "helios.skill_id":     skill_id,
            "helios.skill_key":    key,
            "helios.ttl_unix_secs": ttl_unix_secs,
            "value":               "cached-value",
        });
        let event = AgentEvent::UserPrompt {
            text: payload.to_string(),
        };
        // Write directly to episodes vec with the desired HLC wall.
        let content = payload.to_string();
        let mut metadata = serde_json::Map::new();
        if let Ok(m) = serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&content)
        {
            for (k, v) in &m {
                metadata.insert(k.clone(), v.clone());
            }
        }
        let ep = Episode {
            id: EpisodeId::new(),
            source: format!("helios:transcript/{}/user", SessionId::new()),
            content,
            t_ref: None,
            hlc: HlcStamp::from_parts(hlc_wall_ms, 0, 0),
            conversation_id: Some(cid),
            metadata,
        };
        port.episodes
            .lock()
            .expect("write_skill_entry lock")
            .push(ep);
        let _ = event; // suppress warning
    }

    // ── Helper: write a raw cross-session-recall episode ────────────────────

    async fn write_csr_entry(
        port: &Arc<StubPort>,
        cid: ConversationId,
        score: f32,
        hlc_wall_ms: u64,
    ) {
        let payload = serde_json::json!({
            "helios.recipe":                  "cross_session_recall",
            "helios.project_id":              "proj-1",
            "helios.candidate_episode_id":    EpisodeId::new().to_string(),
            "helios.score":                   score,
            "helios.source_conversation_id":  ConversationId::new().to_string(),
            "content":                        "summary text",
        });
        let content = payload.to_string();
        let mut metadata = serde_json::Map::new();
        if let Ok(m) = serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&content)
        {
            for (k, v) in &m {
                metadata.insert(k.clone(), v.clone());
            }
        }
        let ep = Episode {
            id: EpisodeId::new(),
            source: "helios:csr".to_owned(),
            content,
            t_ref: None,
            hlc: HlcStamp::from_parts(hlc_wall_ms, 0, 0),
            conversation_id: Some(cid),
            metadata,
        };
        port.episodes.lock().expect("write_csr_entry lock").push(ep);
    }

    // ── Test 1: merge_error_patterns_deduplicates_same_signature ────────────

    #[tokio::test]
    async fn merge_error_patterns_deduplicates_same_signature() {
        let port = StubPort::new();
        let cid = fake_cid("helios:error-patterns");
        let compactor = compactor_with_clock(port.clone() as Arc<dyn MemoryPort>, 1000);

        // Write two episodes with the same signature.
        write_error_pattern(&port, cid, "borrow checker violation", 3, vec![], 100).await;
        write_error_pattern(&port, cid, "borrow checker violation", 5, vec![], 200).await;

        let merges = compactor
            .merge_error_patterns(cid)
            .await
            .expect("merge should succeed");

        assert_eq!(
            merges, 1,
            "one signature had duplicates — one merge written"
        );

        // After merge, a new episode should exist in the store summing occurrences.
        let eps = port.episodes.lock().expect("lock");
        let compacted: Vec<_> = eps
            .iter()
            .filter(|ep| {
                ep.metadata
                    .get("helios.compacted")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false)
            })
            .collect();
        assert_eq!(compacted.len(), 1, "exactly one compacted episode written");
        let occ = compacted[0]
            .metadata
            .get(EP_META_OCCURRENCES)
            .and_then(serde_json::Value::as_u64)
            .expect("occurrences in merged episode");
        assert_eq!(occ, 8, "3 + 5 = 8 occurrences merged");
    }

    // ── Test 2: merge_error_patterns_preserves_distinct_signatures ──────────

    #[tokio::test]
    async fn merge_error_patterns_preserves_distinct_signatures() {
        let port = StubPort::new();
        let cid = fake_cid("helios:error-patterns");
        let compactor = compactor_with_clock(port.clone() as Arc<dyn MemoryPort>, 1000);

        // Two episodes each with a unique signature — no merge needed.
        write_error_pattern(&port, cid, "error type A", 1, vec![], 10).await;
        write_error_pattern(&port, cid, "error type B", 2, vec![], 20).await;

        let merges = compactor
            .merge_error_patterns(cid)
            .await
            .expect("merge should succeed");

        assert_eq!(merges, 0, "no signature had duplicates — no merges written");

        let eps = port.episodes.lock().expect("lock");
        assert_eq!(eps.len(), 2, "original episodes untouched, none added");
    }

    // ── Test 3: expire_skill_memory_filters_expired_entries ─────────────────

    #[tokio::test]
    async fn expire_skill_memory_filters_expired_entries() {
        let port = StubPort::new();
        let cid = fake_cid("skill_memory:my-skill");
        // now = 2000; entries with ttl < 2000 are expired
        let compactor = compactor_with_clock(port.clone() as Arc<dyn MemoryPort>, 2000);

        // expired: ttl=500 < now=2000
        write_skill_entry(&port, cid, "my-skill", "k1", 500, 1).await;
        // expired: ttl=1999 < now=2000
        write_skill_entry(&port, cid, "my-skill", "k2", 1999, 2).await;

        let count = compactor
            .expire_skill_memory(cid)
            .await
            .expect("expire should succeed");
        assert_eq!(count, 2, "both entries are expired");
    }

    // ── Test 4: expire_skill_memory_preserves_unexpired ──────────────────────

    #[tokio::test]
    async fn expire_skill_memory_preserves_unexpired() {
        let port = StubPort::new();
        let cid = fake_cid("skill_memory:another-skill");
        let compactor = compactor_with_clock(port.clone() as Arc<dyn MemoryPort>, 1000);

        // ttl=0 means no expiry
        write_skill_entry(&port, cid, "another-skill", "k1", 0, 1).await;
        // ttl=9999 > now=1000, not expired
        write_skill_entry(&port, cid, "another-skill", "k2", 9999, 2).await;

        let count = compactor
            .expire_skill_memory(cid)
            .await
            .expect("expire should succeed");
        assert_eq!(count, 0, "no expired entries");
    }

    // ── Test 5: evict_low_score_candidates_filters_stale_low_scores ─────────

    #[tokio::test]
    async fn evict_low_score_candidates_filters_stale_low_scores() {
        let port = StubPort::new();
        let cid = fake_cid("cross_session_recall:proj-1");
        // now = 10000 secs; max_age_secs = 100; so cutoff HLC wall_ms = (10000-100)*1000 = 9_900_000
        // entries with hlc_wall_ms < 9_900_000 AND score < 0.5 should be evicted
        let compactor = compactor_with_clock(port.clone() as Arc<dyn MemoryPort>, 10_000);

        // stale (wall_ms = 1000 ms = 1 sec, age = 9999 sec > 100) + low score 0.1
        write_csr_entry(&port, cid, 0.1, 1_000).await;
        // stale + low score 0.3
        write_csr_entry(&port, cid, 0.3, 2_000).await;

        let count = compactor
            .evict_low_score_candidates(cid, 0.5, 100)
            .await
            .expect("evict should succeed");
        assert_eq!(count, 2, "two stale low-score candidates should be evicted");
    }

    // ── Test 6: evict_low_score_candidates_preserves_high_scores ────────────

    #[tokio::test]
    async fn evict_low_score_candidates_preserves_high_scores() {
        let port = StubPort::new();
        let cid = fake_cid("cross_session_recall:proj-2");
        let compactor = compactor_with_clock(port.clone() as Arc<dyn MemoryPort>, 10_000);

        // high score 0.9 (stale) — should NOT be evicted
        write_csr_entry(&port, cid, 0.9, 1_000).await;
        // low score 0.2 but very recent (wall_ms = 9_999_000 ms = 9999 sec, age = 1 sec < 100)
        write_csr_entry(&port, cid, 0.2, 9_999_000).await;

        let count = compactor
            .evict_low_score_candidates(cid, 0.5, 100)
            .await
            .expect("evict should succeed");
        assert_eq!(count, 0, "no entries should be evicted");
    }
}
