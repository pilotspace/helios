//! `SkillMemory` recipe — per-skill state cache with TTL (REC-07).
//!
//! [`SkillMemory`] stores per-skill key/value state: cached results, learned
//! heuristics, last-used parameters. Scoped by `skill_id` string. Supports
//! TTL — expired entries are filtered at read time, not physically removed
//! (the [`MemoryPort`] trait has no delete API).
//!
//! # Storage strategy
//!
//! Episodes are written via [`MemoryPort::project_by_conversation`] using the
//! standard JSON payload envelope. A stable [`ConversationId`] is derived from
//! `"skill_memory:{skill_id}"` via deterministic dual-FNV-1a-64 hashing.
//!
//! # TTL semantics
//!
//! TTL is stored as an absolute Unix-second timestamp in
//! `"helios.ttl_unix_secs"`. Value `0` means "no expiry". At read time the
//! recipe compares against a clock injection (`now_fn`) so tests can pass a
//! fixed timestamp without sleeping.
//!
//! # Metadata keys
//!
//! | key | value |
//! |-----|-------|
//! | `"helios.recipe"` | `"skill_memory"` |
//! | `"helios.skill_id"` | `<skill_id string>` |
//! | `"helios.skill_key"` | `<key string>` |
//! | `"helios.ttl_unix_secs"` | JSON number (0 = no TTL) |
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

/// Metadata key marking episodes as belonging to the `SkillMemory` recipe.
const META_RECIPE: &str = "helios.recipe";
/// Value written to [`META_RECIPE`] for all episodes produced by this recipe.
const META_RECIPE_VAL: &str = "skill_memory";
/// Metadata key storing the skill identifier.
const META_SKILL_ID: &str = "helios.skill_id";
/// Metadata key storing the entry key string.
const META_SKILL_KEY: &str = "helios.skill_key";
/// Metadata key storing the TTL as an absolute Unix-second timestamp.
/// Value `0` means no expiry.
const META_TTL: &str = "helios.ttl_unix_secs";

// ── Return type ──────────────────────────────────────────────────────────────

/// A single skill memory entry retrieved from the store.
#[derive(Clone, Debug, PartialEq)]
pub struct SkillEntry {
    /// The recipe-layer [`EpisodeId`] assigned when the entry was written.
    pub episode_id: EpisodeId,
    /// The entry key.
    pub key: String,
    /// The entry value.
    pub value: String,
    /// Absolute Unix-second timestamp when the entry expires, or `None` if
    /// there is no TTL.
    pub expires_at_unix_secs: Option<u64>,
}

// ── SkillMemory ──────────────────────────────────────────────────────────────

/// Per-skill state cache recipe.
///
/// Bound to a single `skill_id` at construction; episodes are stored under a
/// deterministic `ConversationId` derived from `"skill_memory:{skill_id}"`.
///
/// `now_fn` injects the current Unix-second timestamp; the default is
/// `|| unix_now()`. Tests pass a fixed-timestamp closure to avoid sleeping.
pub struct SkillMemory {
    port: Arc<dyn MemoryPort>,
    skill_id: String,
    now_fn: Arc<dyn Fn() -> u64 + Send + Sync>,
}

impl SkillMemory {
    /// Construct a new recipe handle for `skill_id` with the system clock.
    #[must_use]
    pub fn new(port: Arc<dyn MemoryPort>, skill_id: String) -> Self {
        Self::with_clock(port, skill_id, Arc::new(unix_now))
    }

    /// Construct with an injected clock (for testing).
    #[must_use]
    pub fn with_clock(
        port: Arc<dyn MemoryPort>,
        skill_id: String,
        now_fn: Arc<dyn Fn() -> u64 + Send + Sync>,
    ) -> Self {
        Self {
            port,
            skill_id,
            now_fn,
        }
    }

    /// Return the stable [`ConversationId`] used for all storage under this
    /// skill.
    #[must_use]
    pub fn skill_conversation_id(&self) -> ConversationId {
        derive_cid(&format!("skill_memory:{}", self.skill_id))
    }

    /// Write a key/value entry for this skill.
    ///
    /// If `ttl_secs` is `Some(n)`, the entry expires `n` seconds from now
    /// (based on the injected clock). `None` means no expiry.
    ///
    /// # Errors
    ///
    /// Propagates any port error as [`HeliosError::Memory`].
    pub async fn write(
        &self,
        key: String,
        value: String,
        ttl_secs: Option<u64>,
    ) -> HeliosResult<EpisodeId> {
        let now = (self.now_fn)();
        let ttl_unix_secs: u64 = match ttl_secs {
            Some(secs) => now.saturating_add(secs),
            None => 0,
        };

        let episode_id = EpisodeId::new();

        let payload = serde_json::json!({
            META_RECIPE:    META_RECIPE_VAL,
            META_SKILL_ID:  &self.skill_id,
            META_SKILL_KEY: &key,
            META_TTL:       ttl_unix_secs,
            "helios.episode_id": episode_id.to_string(),
            "content": &value,
        });

        let event = AgentEvent::UserPrompt {
            text: payload.to_string(),
        };

        let cid = self.skill_conversation_id();
        let session = SessionId::new();

        self.port
            .project_by_conversation(session, cid, &event)
            .await
            .map_err(|e| {
                HeliosError::Memory(MemoryError(format!(
                    "SkillMemory::write: port write failed: {e}"
                )))
            })?;

        Ok(episode_id)
    }

    /// Return the latest (highest HLC) unexpired value for `key`, or `None`
    /// if no entry exists or all entries are expired.
    ///
    /// # Errors
    ///
    /// Propagates any [`HeliosError`] from the underlying port recall.
    pub async fn read(&self, key: &str) -> HeliosResult<Option<String>> {
        let now = (self.now_fn)();
        let cid = self.skill_conversation_id();
        let session = SessionId::new();

        let rq = RecallQuery {
            session_id: session,
            query: key.to_owned(),
            top_k: u32::MAX,
            filter: None,
            as_of: None,
            conversation_id: Some(cid),
        };

        let episodes = self.port.recall_by_conversation(cid, rq).await?;

        // Filter to this skill's recipe episodes matching the exact key,
        // then exclude expired entries. Take the last written (highest HLC).
        let mut matching: Vec<_> = episodes
            .into_iter()
            .filter(|ep| is_recipe_episode(ep, &self.skill_id))
            .filter(|ep| episode_key(ep).as_deref() == Some(key))
            .filter(|ep| !is_expired(ep, now))
            .collect();

        // Sort by HLC ascending so last is the most recent.
        matching.sort_by_key(|ep| ep.hlc);

        Ok(matching.last().and_then(episode_value))
    }

    /// Return the top-`k` unexpired entries for this skill matching `query`
    /// via hybrid RRF recall.
    ///
    /// # Errors
    ///
    /// Propagates any [`HeliosError`] from the underlying port recall.
    pub async fn recall(&self, query: &str, k: usize) -> HeliosResult<Vec<SkillEntry>> {
        let now = (self.now_fn)();
        let cid = self.skill_conversation_id();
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
            .filter(|ep| is_recipe_episode(ep, &self.skill_id))
            .filter(|ep| !is_expired(ep, now))
            .take(k)
            .filter_map(|ep| parse_entry(&ep))
            .collect();

        Ok(results)
    }
}

// ── Helpers ──────────────────────────────────────────────────────────────────

/// Return the current Unix timestamp in seconds.
fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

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

/// Return `true` when `ep` is a `skill_memory` episode for `skill_id`.
fn is_recipe_episode(ep: &helios_core::memory::Episode, skill_id: &str) -> bool {
    if let Some(r) = ep.metadata.get(META_RECIPE).and_then(|v| v.as_str())
        && r == META_RECIPE_VAL
    {
        let sid = ep.metadata.get(META_SKILL_ID).and_then(|v| v.as_str());
        return sid == Some(skill_id);
    }
    serde_json::from_str::<serde_json::Value>(&ep.content)
        .map(|v| {
            (v.get(META_RECIPE).and_then(|r| r.as_str()) == Some(META_RECIPE_VAL))
                && (v.get(META_SKILL_ID).and_then(|s| s.as_str()) == Some(skill_id))
        })
        .unwrap_or(false)
}

/// Return `true` when `ep` has a non-zero TTL that is in the past.
fn is_expired(ep: &helios_core::memory::Episode, now: u64) -> bool {
    let ttl = ep
        .metadata
        .get(META_TTL)
        .and_then(serde_json::Value::as_u64)
        .or_else(|| {
            serde_json::from_str::<serde_json::Value>(&ep.content)
                .ok()
                .and_then(|v| v.get(META_TTL).and_then(serde_json::Value::as_u64))
        })
        .unwrap_or(0);

    ttl != 0 && ttl <= now
}

/// Extract the key string from an episode's metadata or JSON content.
fn episode_key(ep: &helios_core::memory::Episode) -> Option<String> {
    ep.metadata
        .get(META_SKILL_KEY)
        .and_then(|v| v.as_str())
        .map(str::to_owned)
        .or_else(|| {
            serde_json::from_str::<serde_json::Value>(&ep.content)
                .ok()
                .and_then(|v| {
                    v.get(META_SKILL_KEY)
                        .and_then(|k| k.as_str())
                        .map(str::to_owned)
                })
        })
}

/// Extract the value string from an episode's JSON content.
fn episode_value(ep: &helios_core::memory::Episode) -> Option<String> {
    serde_json::from_str::<serde_json::Value>(&ep.content)
        .ok()
        .and_then(|v| v.get("content").and_then(|c| c.as_str()).map(str::to_owned))
}

/// Parse a [`SkillEntry`] from an episode's JSON payload.
fn parse_entry(ep: &helios_core::memory::Episode) -> Option<SkillEntry> {
    let v: serde_json::Value = serde_json::from_str(&ep.content).ok()?;

    let key = v.get(META_SKILL_KEY).and_then(|k| k.as_str())?.to_owned();
    let value = v.get("content").and_then(|c| c.as_str())?.to_owned();
    let ttl_unix_secs = v
        .get(META_TTL)
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0);

    let expires_at_unix_secs = if ttl_unix_secs == 0 {
        None
    } else {
        Some(ttl_unix_secs)
    };

    let episode_id_str = v
        .get("helios.episode_id")
        .and_then(|e| e.as_str())?
        .to_owned();
    let episode_id = episode_id_str.parse::<EpisodeId>().unwrap_or(ep.id);

    Some(SkillEntry {
        episode_id,
        key,
        value,
        expires_at_unix_secs,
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

    // ── Stub port (mirrors episodic_log.rs pattern) ──────────────────────────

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

            // Propagate JSON payload keys into metadata.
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

    // ── Test 1: write persists with skill-scoped ConversationId ─────────────

    #[tokio::test]
    async fn write_persists_with_skill_scoped_conversation_id() {
        let port = StubPort::new();
        let recipe = SkillMemory::new(port.clone() as Arc<dyn MemoryPort>, "my-skill".to_string());
        let expected_cid = recipe.skill_conversation_id();

        recipe
            .write("cache-key".to_string(), "cache-value".to_string(), None)
            .await
            .expect("write should succeed");

        let eps = port.episodes.lock().expect("lock");
        assert_eq!(eps.len(), 1);
        assert_eq!(
            eps[0].conversation_id,
            Some(expected_cid),
            "episode must be stored under skill-derived conversation_id"
        );
    }

    // ── Test 2: read returns latest value for same key ───────────────────────

    #[tokio::test]
    async fn read_returns_latest_value_for_key() {
        let port = StubPort::new();
        let recipe = SkillMemory::new(port.clone() as Arc<dyn MemoryPort>, "my-skill".to_string());

        recipe
            .write("k1".to_string(), "first".to_string(), None)
            .await
            .expect("first write");
        recipe
            .write("k1".to_string(), "second".to_string(), None)
            .await
            .expect("second write");

        let val = recipe.read("k1").await.expect("read");
        assert_eq!(
            val,
            Some("second".to_string()),
            "read must return latest value"
        );
    }

    // ── Test 3: expired entry not returned by read ───────────────────────────

    #[tokio::test]
    async fn expired_entry_not_returned_by_read() {
        let port = StubPort::new();

        // Clock fixed at t=1000; write with TTL 1s → expires at t=1001.
        // Then read at t=2000 → expired.
        let write_clock = Arc::new(|| 1000u64) as Arc<dyn Fn() -> u64 + Send + Sync>;
        let recipe = SkillMemory::with_clock(
            port.clone() as Arc<dyn MemoryPort>,
            "ttl-skill".to_string(),
            write_clock,
        );

        recipe
            .write("k".to_string(), "v".to_string(), Some(1))
            .await
            .expect("write with TTL");

        // Re-create with read clock at t=2000.
        let read_clock = Arc::new(|| 2000u64) as Arc<dyn Fn() -> u64 + Send + Sync>;
        let recipe_read = SkillMemory::with_clock(
            port.clone() as Arc<dyn MemoryPort>,
            "ttl-skill".to_string(),
            read_clock,
        );

        let val = recipe_read.read("k").await.expect("read");
        assert!(val.is_none(), "expired entry must not be returned");
    }

    // ── Test 4: no-TTL entry is not expired ─────────────────────────────────

    #[tokio::test]
    async fn no_ttl_entry_not_expired() {
        let port = StubPort::new();
        let recipe = SkillMemory::new(
            port.clone() as Arc<dyn MemoryPort>,
            "persist-skill".to_string(),
        );

        recipe
            .write("k".to_string(), "v".to_string(), None)
            .await
            .expect("write without TTL");

        let val = recipe.read("k").await.expect("read");
        assert_eq!(
            val,
            Some("v".to_string()),
            "no-TTL entry must always be returned"
        );
    }

    // ── Test 5: cross-skill isolation ───────────────────────────────────────

    #[tokio::test]
    async fn cross_skill_isolation() {
        let port = StubPort::new();
        let skill_a = SkillMemory::new(port.clone() as Arc<dyn MemoryPort>, "skill-a".to_string());
        let skill_b = SkillMemory::new(port.clone() as Arc<dyn MemoryPort>, "skill-b".to_string());

        skill_a
            .write("key".to_string(), "value-a".to_string(), None)
            .await
            .expect("write a");
        skill_b
            .write("key".to_string(), "value-b".to_string(), None)
            .await
            .expect("write b");

        let val_a = skill_a.read("key").await.expect("read a");
        let val_b = skill_b.read("key").await.expect("read b");

        assert_eq!(
            val_a,
            Some("value-a".to_string()),
            "skill-a must only see its own entries"
        );
        assert_eq!(
            val_b,
            Some("value-b".to_string()),
            "skill-b must only see its own entries"
        );
    }

    // ── Test 6: recall returns unexpired entries only ────────────────────────

    #[tokio::test]
    async fn recall_returns_unexpired_entries_only() {
        let port = StubPort::new();
        let write_clock = Arc::new(|| 1000u64) as Arc<dyn Fn() -> u64 + Send + Sync>;
        let recipe = SkillMemory::with_clock(
            port.clone() as Arc<dyn MemoryPort>,
            "recall-skill".to_string(),
            write_clock,
        );

        // Write one entry with TTL (expires at t=1001) and one without.
        recipe
            .write(
                "expired-key".to_string(),
                "expired-val".to_string(),
                Some(1),
            )
            .await
            .expect("write expiring");
        recipe
            .write("live-key".to_string(), "live-val".to_string(), None)
            .await
            .expect("write live");

        // Read at t=2000 — only the live entry should appear.
        let read_clock = Arc::new(|| 2000u64) as Arc<dyn Fn() -> u64 + Send + Sync>;
        let recipe_read = SkillMemory::with_clock(
            port.clone() as Arc<dyn MemoryPort>,
            "recall-skill".to_string(),
            read_clock,
        );

        let entries = recipe_read.recall("", 100).await.expect("recall");
        assert_eq!(entries.len(), 1, "only the live entry must be returned");
        assert_eq!(entries[0].key, "live-key");
    }
}
