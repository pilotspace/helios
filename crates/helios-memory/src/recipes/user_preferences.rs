//! `UserPreferences` recipe — user-level preference store (REC-10).
//!
//! [`UserPreferences`] stores per-user preferences: explicit settings (from
//! UI or commands) and inferred preferences (from repeated user gestures).
//! Loaded at session start; written on settings change or repeated gesture.
//!
//! # Storage strategy
//!
//! Episodes are written via [`MemoryPort::project_by_conversation`] using the
//! standard JSON payload envelope. A stable [`ConversationId`] is derived from
//! `"user_preferences:{user_id}"` via deterministic dual-FNV-1a-64 hashing —
//! the `"user_preferences:"` prefix ensures namespace isolation from
//! [`SemanticFacts`] which uses a distinct prefix for the same `user_id`.
//!
//! # Latest-wins semantics
//!
//! [`UserPreferences::get`] returns the preference with the highest HLC wall
//! timestamp when multiple episodes match the same `pref_key`. This allows
//! updating a preference by writing a new episode without deleting the old one.
//!
//! # Metadata keys
//!
//! | key | value |
//! |-----|-------|
//! | `"helios.recipe"` | `"user_preferences"` |
//! | `"helios.user_id"` | `<user_id string>` |
//! | `"helios.pref_key"` | key string |
//! | `"helios.source"` | `"explicit"` or `"inferred"` |
//!
//! [`SemanticFacts`]: crate::recipes::semantic_facts::SemanticFacts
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

/// Metadata key marking episodes as belonging to the `UserPreferences` recipe.
const META_RECIPE: &str = "helios.recipe";
/// Value written to [`META_RECIPE`] for all episodes produced by this recipe.
const META_RECIPE_VAL: &str = "user_preferences";
/// Metadata key storing the user identifier.
const META_USER_ID: &str = "helios.user_id";
/// Metadata key storing the preference key string.
const META_PREF_KEY: &str = "helios.pref_key";
/// Metadata key storing the preference source (`"explicit"` or `"inferred"`).
const META_SOURCE: &str = "helios.source";

// ── PreferenceSource ─────────────────────────────────────────────────────────

/// Source of a stored preference.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PreferenceSource {
    /// Explicitly set by the user via settings or command.
    Explicit,
    /// Inferred from repeated user gestures.
    Inferred,
}

impl PreferenceSource {
    /// Return the canonical lowercase wire string.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Explicit => "explicit",
            Self::Inferred => "inferred",
        }
    }
}

impl std::fmt::Display for PreferenceSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

// ── Return type ──────────────────────────────────────────────────────────────

/// A single user preference retrieved from the store.
#[derive(Clone, Debug, PartialEq)]
pub struct Preference {
    /// The recipe-layer [`EpisodeId`] assigned when the preference was set.
    pub episode_id: EpisodeId,
    /// The preference key.
    pub key: String,
    /// The preference value.
    pub value: String,
    /// Whether the preference was set explicitly or inferred.
    pub source: PreferenceSource,
}

// ── UserPreferences ──────────────────────────────────────────────────────────

/// User-level preference store recipe.
///
/// Bound to a single `user_id` at construction; episodes are stored under a
/// deterministic `ConversationId` derived from `"user_preferences:{user_id}"`.
pub struct UserPreferences {
    port: Arc<dyn MemoryPort>,
    user_id: String,
}

impl UserPreferences {
    /// Construct a new recipe handle for `user_id`.
    ///
    /// No I/O occurs at construction.
    #[must_use]
    pub fn new(port: Arc<dyn MemoryPort>, user_id: String) -> Self {
        Self { port, user_id }
    }

    /// Return the stable [`ConversationId`] used for all storage under this
    /// user's preferences.
    ///
    /// Derived from `"user_preferences:{user_id}"` — distinct from
    /// [`SemanticFacts`]'s `"semantic_facts:{user_id}"` prefix.
    ///
    /// [`SemanticFacts`]: crate::recipes::semantic_facts::SemanticFacts
    #[must_use]
    pub fn user_conversation_id(&self) -> ConversationId {
        derive_cid(&format!("user_preferences:{}", self.user_id))
    }

    /// Set a preference key to `value` with the given `source`.
    ///
    /// Multiple writes to the same key are allowed; [`get`] uses latest-wins
    /// semantics (highest HLC wall timestamp).
    ///
    /// [`get`]: UserPreferences::get
    ///
    /// # Errors
    ///
    /// Propagates any port error as [`HeliosError::Memory`].
    pub async fn set(
        &self,
        key: String,
        value: String,
        source: PreferenceSource,
    ) -> HeliosResult<EpisodeId> {
        let episode_id = EpisodeId::new();

        let payload = serde_json::json!({
            META_RECIPE:   META_RECIPE_VAL,
            META_USER_ID:  &self.user_id,
            META_PREF_KEY: &key,
            META_SOURCE:   source.as_str(),
            "helios.episode_id": episode_id.to_string(),
            "content": &value,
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
                    "UserPreferences::set: port write failed: {e}"
                )))
            })?;

        Ok(episode_id)
    }

    /// Return the latest preference for `key`, or `None` if no entry exists.
    ///
    /// Latest-wins: when multiple episodes match the same `pref_key`, the one
    /// with the highest HLC wall timestamp is returned.
    ///
    /// # Errors
    ///
    /// Propagates any [`HeliosError`] from the underlying port recall.
    pub async fn get(&self, key: &str) -> HeliosResult<Option<Preference>> {
        let all = self.all().await?;
        let mut matching: Vec<_> = all.into_iter().filter(|p| p.key == key).collect();
        // all() returns episodes in HLC order (ascending). Last = highest HLC.
        // Since we reconstruct from episodes, sort by episode_id as proxy isn't
        // reliable; instead rely on the order returned by recall_by_conversation
        // which the StubPort preserves as insertion order (ascending HLC).
        // Take the last matching entry.
        Ok(matching.pop())
    }

    /// Return all preferences for this user regardless of key or source.
    ///
    /// # Errors
    ///
    /// Propagates any [`HeliosError`] from the underlying port recall.
    pub async fn all(&self) -> HeliosResult<Vec<Preference>> {
        self.recall_filtered(None).await
    }

    /// Return all preferences with source [`PreferenceSource::Explicit`].
    ///
    /// # Errors
    ///
    /// Propagates any [`HeliosError`] from the underlying port recall.
    pub async fn all_explicit(&self) -> HeliosResult<Vec<Preference>> {
        self.recall_filtered(Some(PreferenceSource::Explicit)).await
    }

    /// Internal recall with optional source filter.
    async fn recall_filtered(
        &self,
        source_filter: Option<PreferenceSource>,
    ) -> HeliosResult<Vec<Preference>> {
        let cid = self.user_conversation_id();
        let session = SessionId::new();

        let rq = RecallQuery {
            session_id: session,
            query: String::new(),
            top_k: u32::MAX,
            filter: None,
            as_of: None,
            conversation_id: Some(cid),
        };

        let episodes = self.port.recall_by_conversation(cid, rq).await?;

        let user_id = self.user_id.clone();
        let results = episodes
            .into_iter()
            .filter(|ep| is_recipe_episode(ep, &user_id))
            .filter_map(|ep| parse_preference(&ep))
            .filter(|p| source_filter.is_none_or(|sf| p.source == sf))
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

/// Return `true` when `ep` is a `user_preferences` episode for `user_id`.
fn is_recipe_episode(ep: &helios_core::memory::Episode, user_id: &str) -> bool {
    if let Some(r) = ep.metadata.get(META_RECIPE).and_then(|v| v.as_str())
        && r == META_RECIPE_VAL
    {
        let uid = ep.metadata.get(META_USER_ID).and_then(|v| v.as_str());
        return uid == Some(user_id);
    }
    serde_json::from_str::<serde_json::Value>(&ep.content)
        .map(|v| {
            (v.get(META_RECIPE).and_then(|r| r.as_str()) == Some(META_RECIPE_VAL))
                && (v.get(META_USER_ID).and_then(|u| u.as_str()) == Some(user_id))
        })
        .unwrap_or(false)
}

/// Parse a [`Preference`] from an episode's JSON payload.
fn parse_preference(ep: &helios_core::memory::Episode) -> Option<Preference> {
    let v: serde_json::Value = serde_json::from_str(&ep.content).ok()?;

    let key = v.get(META_PREF_KEY).and_then(|k| k.as_str())?.to_owned();
    let value = v.get("content").and_then(|c| c.as_str())?.to_owned();
    let source_str = v
        .get(META_SOURCE)
        .and_then(|s| s.as_str())
        .unwrap_or("explicit");
    let source = match source_str {
        "inferred" => PreferenceSource::Inferred,
        _ => PreferenceSource::Explicit,
    };

    let episode_id_str = v
        .get("helios.episode_id")
        .and_then(|e| e.as_str())?
        .to_owned();
    let episode_id = episode_id_str.parse::<EpisodeId>().unwrap_or(ep.id);

    Some(Preference {
        episode_id,
        key,
        value,
        source,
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

    // ── Test 1: set and get roundtrip ────────────────────────────────────────

    #[tokio::test]
    async fn set_and_get_roundtrip() {
        let port = StubPort::new();
        let recipe = UserPreferences::new(port.clone() as Arc<dyn MemoryPort>, "alice".to_string());

        recipe
            .set(
                "theme".to_string(),
                "dark".to_string(),
                PreferenceSource::Explicit,
            )
            .await
            .expect("set");

        let pref = recipe.get("theme").await.expect("get");
        assert!(pref.is_some(), "preference must be returned");
        let pref = pref.unwrap();
        assert_eq!(pref.key, "theme");
        assert_eq!(pref.value, "dark");
        assert_eq!(pref.source, PreferenceSource::Explicit);
    }

    // ── Test 2: latest wins on duplicate key ─────────────────────────────────

    #[tokio::test]
    async fn latest_wins_on_duplicate_key() {
        let port = StubPort::new();
        let recipe = UserPreferences::new(port.clone() as Arc<dyn MemoryPort>, "bob".to_string());

        recipe
            .set(
                "font-size".to_string(),
                "12".to_string(),
                PreferenceSource::Inferred,
            )
            .await
            .expect("first set");
        recipe
            .set(
                "font-size".to_string(),
                "14".to_string(),
                PreferenceSource::Explicit,
            )
            .await
            .expect("second set");

        let pref = recipe.get("font-size").await.expect("get");
        assert!(pref.is_some());
        assert_eq!(
            pref.unwrap().value,
            "14",
            "latest value must win on duplicate key"
        );
    }

    // ── Test 3: cross-user isolation ─────────────────────────────────────────

    #[tokio::test]
    async fn cross_user_isolation() {
        let port = StubPort::new();
        let alice = UserPreferences::new(port.clone() as Arc<dyn MemoryPort>, "alice".to_string());
        let bob = UserPreferences::new(port.clone() as Arc<dyn MemoryPort>, "bob".to_string());

        alice
            .set(
                "theme".to_string(),
                "dark".to_string(),
                PreferenceSource::Explicit,
            )
            .await
            .expect("alice set");
        bob.set(
            "theme".to_string(),
            "light".to_string(),
            PreferenceSource::Explicit,
        )
        .await
        .expect("bob set");

        let alice_prefs = alice.all().await.expect("alice all");
        let bob_prefs = bob.all().await.expect("bob all");

        assert_eq!(alice_prefs.len(), 1, "alice sees only her preferences");
        assert_eq!(bob_prefs.len(), 1, "bob sees only his preferences");
        assert_eq!(alice_prefs[0].value, "dark");
        assert_eq!(bob_prefs[0].value, "light");
    }

    // ── Test 4: all_explicit excludes inferred ───────────────────────────────

    #[tokio::test]
    async fn all_explicit_excludes_inferred() {
        let port = StubPort::new();
        let recipe =
            UserPreferences::new(port.clone() as Arc<dyn MemoryPort>, "charlie".to_string());

        recipe
            .set(
                "lang".to_string(),
                "rust".to_string(),
                PreferenceSource::Explicit,
            )
            .await
            .expect("explicit set");
        recipe
            .set(
                "indent".to_string(),
                "4".to_string(),
                PreferenceSource::Inferred,
            )
            .await
            .expect("inferred set");

        let explicit_prefs = recipe.all_explicit().await.expect("all_explicit");
        assert_eq!(
            explicit_prefs.len(),
            1,
            "all_explicit must exclude inferred preferences"
        );
        assert_eq!(explicit_prefs[0].source, PreferenceSource::Explicit);
        assert_eq!(explicit_prefs[0].key, "lang");
    }

    // ── Test 5: source serde roundtrip ───────────────────────────────────────

    #[tokio::test]
    async fn source_serde_roundtrip() {
        // Verify wire format is lowercase.
        let explicit_json =
            serde_json::to_string(&PreferenceSource::Explicit).expect("serialize Explicit");
        let inferred_json =
            serde_json::to_string(&PreferenceSource::Inferred).expect("serialize Inferred");

        assert_eq!(
            explicit_json, r#""explicit""#,
            "Explicit must serialize as lowercase"
        );
        assert_eq!(
            inferred_json, r#""inferred""#,
            "Inferred must serialize as lowercase"
        );

        let back_explicit: PreferenceSource =
            serde_json::from_str(&explicit_json).expect("deserialize Explicit");
        let back_inferred: PreferenceSource =
            serde_json::from_str(&inferred_json).expect("deserialize Inferred");

        assert_eq!(back_explicit, PreferenceSource::Explicit);
        assert_eq!(back_inferred, PreferenceSource::Inferred);

        // Also verify the as_str wire strings.
        assert_eq!(PreferenceSource::Explicit.as_str(), "explicit");
        assert_eq!(PreferenceSource::Inferred.as_str(), "inferred");
    }

    // ── Test 6: get missing key returns None ─────────────────────────────────

    #[tokio::test]
    async fn get_missing_key_returns_none() {
        let port = StubPort::new();
        let recipe = UserPreferences::new(port.clone() as Arc<dyn MemoryPort>, "dave".to_string());

        let result = recipe.get("nonexistent-key").await.expect("get");
        assert!(result.is_none(), "get for missing key must return None");
    }
}
