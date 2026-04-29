//! `ConversationDigest` recipe — periodic compaction of a conversation into a
//! single durable [`DigestEpisode`] with citation lineage.
//!
//! # Design summary
//!
//! A [`ConversationDigestRecipe`] wraps a [`MemoryPort`] and a
//! [`ConversationId`].  Its primary operation, [`ConversationDigestRecipe::digest`],
//! reads the last `turn_window` episodes in the conversation, synthesises a
//! deterministic summary (no LLM call — that lives at the engine layer), and
//! writes back a single digest [`Episode`] tagged with a sentinel content
//! prefix recognisable by [`latest_digest`].
//!
//! # Digest content format
//!
//! The episode written to the port is a JSON object serialised as a string and
//! stored in the `content` field:
//!
//! ```json
//! {
//!   "recipe": "ConversationDigest",
//!   "episode_ids": ["01ABCDEF...", ...],
//!   "turn_window": 10,
//!   "summary": "<deterministic summary text>"
//! }
//! ```
//!
//! This means the recipe does NOT rely on mutable episode metadata (the
//! [`MemoryPort`] trait has no update method) — the full provenance is baked
//! into the content at write time and recovered via JSON parsing.
//!
//! # `unpack_to_turns`
//!
//! Reverses a digest by reading `episode_ids` from the digest content, then
//! calling [`MemoryPort::as_of_by_conversation`] at the digest's HLC and
//! filtering to only those IDs.
//!
//! [`latest_digest`]: ConversationDigestRecipe::latest_digest

use std::sync::Arc;

use std::str::FromStr;

use helios_core::{
    error::{HeliosError, HeliosResult, MemoryError},
    id::{ConversationId, EpisodeId, HlcStamp, SessionId},
    memory::Episode,
    traits::MemoryPort,
};
use serde::{Deserialize, Serialize};

use crate::budget::approx_tokens;

/// The canonical recipe name stored in digest content JSON.
pub const RECIPE_TAG_VALUE: &str = "ConversationDigest";

/// Wire shape of the digest content written to the [`MemoryPort`].
///
/// Serialised as a JSON string and stored in [`Episode::content`].
#[derive(Clone, Debug, Serialize, Deserialize)]
struct DigestPayload {
    recipe: String,
    episode_ids: Vec<String>,
    turn_window: usize,
    summary: String,
}

/// A single digest episode written by [`ConversationDigestRecipe::digest`].
///
/// This is a thin wrapper around [`Episode`] that carries the decoded citation
/// lineage for callers who do not want to re-parse the content JSON.
#[derive(Clone, Debug, PartialEq)]
pub struct DigestEpisode {
    /// The underlying memory episode (content is a [`DigestPayload`] JSON).
    pub episode: Episode,
    /// Source episode IDs included in this digest (citation lineage).
    pub source_episode_ids: Vec<EpisodeId>,
}

impl DigestEpisode {
    /// Return the HLC timestamp of the digest episode.
    #[must_use]
    pub fn hlc(&self) -> HlcStamp {
        self.episode.hlc
    }

    /// Return the conversation this digest belongs to.
    #[must_use]
    pub fn conversation_id(&self) -> Option<ConversationId> {
        self.episode.conversation_id
    }
}

/// Recipe that periodically summarises a conversation into a compact digest.
///
/// # Thread safety
///
/// The recipe holds an `Arc<dyn MemoryPort>` which is `Send + Sync`, and
/// carries no interior mutable state beyond what the port manages.  All
/// methods take `&self` and are safe to call concurrently.
pub struct ConversationDigestRecipe {
    port: Arc<dyn MemoryPort>,
    conversation_id: ConversationId,
    /// Session id used for `project_by_conversation` writes.  Required by
    /// [`MemoryPort::project_by_conversation`].
    session_id: SessionId,
}

impl ConversationDigestRecipe {
    /// Construct a new recipe bound to a port + conversation.
    ///
    /// `session_id` is required because [`MemoryPort::project_by_conversation`]
    /// takes a `SessionId` (the trait signature mirrors the Lunaris write API).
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
        }
    }

    /// Build a digest from the last `turn_window` episodes in the conversation.
    ///
    /// # Steps
    ///
    /// 1. Recall all conversation episodes (unbounded query).
    /// 2. Filter out any existing digest episodes to avoid recursive compaction.
    /// 3. Take the `turn_window` most-recent non-digest episodes by HLC.
    /// 4. Synthesise a deterministic summary string.
    /// 5. Write a new episode whose content is the serialised [`DigestPayload`].
    /// 6. Return a [`DigestEpisode`] carrying the source IDs (citation lineage).
    ///
    /// # Errors
    ///
    /// Returns [`HeliosError::Memory`] if the port recall or write fails.
    pub async fn digest(&self, turn_window: usize) -> HeliosResult<DigestEpisode> {
        // 1. Recall all episodes for this conversation.
        let query = helios_core::memory::RecallQuery {
            session_id: self.session_id,
            query: String::new(),
            top_k: u32::MAX,
            filter: None,
            as_of: None,
            conversation_id: Some(self.conversation_id),
        };
        let mut all_episodes = self
            .port
            .recall_by_conversation(self.conversation_id, query)
            .await?;

        // 2. Sort ascending (oldest first) and exclude existing digests.
        all_episodes.sort_by(|a, b| a.hlc.cmp(&b.hlc));
        let non_digest: Vec<Episode> = all_episodes
            .into_iter()
            .filter(|e| !is_digest_content(&e.content))
            .collect();

        // 3. Take the tail window.
        let window: Vec<Episode> = if non_digest.len() <= turn_window {
            non_digest.clone()
        } else {
            non_digest[non_digest.len() - turn_window..].to_vec()
        };

        let source_episode_ids: Vec<EpisodeId> = window.iter().map(|e| e.id).collect();

        // 4. Deterministic summary.
        let summary = Self::synthesise_summary(&window, turn_window);

        // 5. Build the wire payload and write to port via UserPrompt event.
        let payload = DigestPayload {
            recipe: RECIPE_TAG_VALUE.to_owned(),
            // Store the full Display form ("ep_<ulid>") so EpisodeId::from_str
            // can round-trip without importing the ulid crate in helios-memory.
            episode_ids: source_episode_ids
                .iter()
                .map(std::string::ToString::to_string)
                .collect(),
            turn_window,
            summary,
        };
        let content = serde_json::to_string(&payload).map_err(|e| {
            HeliosError::Memory(MemoryError(format!(
                "ConversationDigest: failed to serialise payload: {e}"
            )))
        })?;

        // project_by_conversation serialises the AgentEvent as JSON and stores
        // it as the episode content.  We use UserPrompt so the content field
        // ends up as `{"UserPrompt":{"text":"<json>"}}` — we recover the digest
        // by deserialising only the episodes whose text starts with our tag.
        let digest_event = helios_core::event::AgentEvent::UserPrompt {
            text: content.clone(),
        };

        // Record the approximate wall-clock BEFORE the write so we can bracket
        // the search to episodes written at or after this instant.
        #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
        let write_wall_ms = chrono::Utc::now().timestamp_millis().max(0) as u64;

        let _lsn = self
            .port
            .project_by_conversation(self.session_id, self.conversation_id, &digest_event)
            .await?;

        // 6. Locate the episode we just wrote (most recent after write_wall_ms).
        let now_hlc = current_hlc();
        let all_at_now = self
            .port
            .as_of_by_conversation(self.conversation_id, now_hlc)
            .await?;

        let digest_ep = all_at_now
            .into_iter()
            .filter(|e| {
                // The episode must have been written at or after our write call
                // and carry the digest content.
                e.hlc.wall_ms >= write_wall_ms && episode_contains_digest(&e.content)
            })
            .max_by(|a, b| a.hlc.cmp(&b.hlc))
            .ok_or_else(|| {
                HeliosError::Memory(MemoryError(
                    "ConversationDigest: could not locate written digest episode".to_owned(),
                ))
            })?;

        let mut digest_ep = digest_ep;
        digest_ep.conversation_id = Some(self.conversation_id);

        Ok(DigestEpisode {
            episode: digest_ep,
            source_episode_ids,
        })
    }

    /// Return the most recent [`DigestEpisode`] for this conversation, or
    /// `None` if no digest has been written yet.
    ///
    /// # Errors
    ///
    /// Returns [`HeliosError::Memory`] if the port query fails.
    pub async fn latest_digest(&self) -> HeliosResult<Option<DigestEpisode>> {
        let now_hlc = current_hlc();
        let all = self
            .port
            .as_of_by_conversation(self.conversation_id, now_hlc)
            .await?;

        let mut digests: Vec<Episode> = all
            .into_iter()
            .filter(|e| episode_contains_digest(&e.content))
            .collect();

        if digests.is_empty() {
            return Ok(None);
        }

        // Most-recent by HLC.
        digests.sort_by(|a, b| a.hlc.cmp(&b.hlc));
        let ep = digests.remove(digests.len() - 1);
        let source_ids = decode_source_ids(&ep.content);

        Ok(Some(DigestEpisode {
            episode: ep,
            source_episode_ids: source_ids,
        }))
    }

    /// Retrieve the source episodes referenced by `digest.source_episode_ids`.
    ///
    /// Uses [`MemoryPort::as_of_by_conversation`] at the digest's HLC to
    /// retrieve all episodes visible at that time, then filters to only those
    /// whose IDs are in the citation set.
    ///
    /// Returns episodes in chronological order (oldest first).
    ///
    /// # Errors
    ///
    /// Returns [`HeliosError::Memory`] if the port query fails.
    pub async fn unpack_to_turns(&self, digest: &DigestEpisode) -> HeliosResult<Vec<Episode>> {
        if digest.source_episode_ids.is_empty() {
            return Ok(Vec::new());
        }

        // as_of returns all episodes with hlc ≤ digest.hlc — covers all source
        // episodes since they were written before the digest.
        let candidates = self
            .port
            .as_of_by_conversation(self.conversation_id, digest.hlc())
            .await?;

        let id_set: std::collections::HashSet<EpisodeId> =
            digest.source_episode_ids.iter().copied().collect();

        let mut turns: Vec<Episode> = candidates
            .into_iter()
            .filter(|e| id_set.contains(&e.id))
            .collect();

        // Chronological order (oldest first).
        turns.sort_by(|a, b| a.hlc.cmp(&b.hlc));
        Ok(turns)
    }

    /// Approximate total token count across `episodes` using the shared
    /// `budget::approx_tokens` heuristic (char × 0.25, ceiled).
    #[must_use]
    pub fn total_tokens(episodes: &[Episode]) -> u32 {
        episodes
            .iter()
            .map(|e| approx_tokens(&e.content))
            .fold(0u32, u32::saturating_add)
    }

    /// Deterministic summary: `[ep:<id>] <first 128 chars>`, newline-joined.
    ///
    /// Intentionally simple — real summarisation (LLM condensation) happens at
    /// the engine layer.  The recipe layer stays pure and testable.
    fn synthesise_summary(window: &[Episode], turn_window: usize) -> String {
        if window.is_empty() {
            return format!("<empty digest window; requested {turn_window} turns>");
        }
        let parts: Vec<String> = window
            .iter()
            .map(|e| {
                let snippet: String = e.content.chars().take(128).collect();
                let first_line = snippet.lines().next().unwrap_or("").to_owned();
                format!("[ep:{}] {first_line}", e.id)
            })
            .collect();
        parts.join("\n")
    }
}

// ── helpers ───────────────────────────────────────────────────────────────────

/// Returns `true` when `content` is a serialised [`DigestPayload`] JSON object
/// whose `recipe` field equals [`RECIPE_TAG_VALUE`].
///
/// The `InMemoryPort` wraps `AgentEvent` as JSON, so the stored content looks like:
/// `{"UserPrompt":{"text":"{\"recipe\":\"ConversationDigest\",...}"}}`
/// We check for the recipe tag string appearing anywhere in the content string.
fn is_digest_content(content: &str) -> bool {
    content.contains(RECIPE_TAG_VALUE)
}

/// Alias used in contexts where we want to emphasise we're checking an episode.
fn episode_contains_digest(content: &str) -> bool {
    is_digest_content(content)
}

/// Decode source episode IDs from a stored digest episode's `content` string.
///
/// The content is a JSON-encoded [`AgentEvent::UserPrompt`] whose `text` field
/// holds the [`DigestPayload`] JSON.  We find the payload by extracting the
/// inner JSON and parsing it.
fn decode_source_ids(content: &str) -> Vec<EpisodeId> {
    // `AgentEvent` uses `#[serde(tag = "type", rename_all = "snake_case")]`,
    // so `AgentEvent::UserPrompt { text }` serialises as:
    //   {"type":"user_prompt","text":"<DigestPayload JSON>"}
    //
    // We extract the `"text"` field at the top level of the outer object,
    // then parse the inner string as `DigestPayload`.
    //
    // Fallback: if the outer object has no `"text"` key (e.g., a future adapter
    // stores only the raw DigestPayload), attempt to parse `content` directly
    // as a `DigestPayload`. This makes the function forward-compatible.
    let outer: serde_json::Value = match serde_json::from_str(content) {
        Ok(v) => v,
        Err(_) => return Vec::new(),
    };

    // Primary path: `{"type":"user_prompt","text":"<DigestPayload JSON>"}`.
    let inner_text_owned;
    let inner_text: &str = if let Some(t) = outer.get("text").and_then(|v| v.as_str()) {
        t
    } else {
        // Fallback: maybe the content IS the DigestPayload JSON directly.
        inner_text_owned = content.to_owned();
        &inner_text_owned
    };

    let payload: DigestPayload = match serde_json::from_str(inner_text) {
        Ok(p) => p,
        Err(_) => return Vec::new(),
    };

    // IDs are stored as "ep_<ulid>" Display strings; EpisodeId::from_str
    // handles the "ep_" prefix stripping + Ulid parse in one shot.
    payload
        .episode_ids
        .iter()
        .filter_map(|s| EpisodeId::from_str(s).ok())
        .collect()
}

/// Build an HLC stamp representing "now" for as-of queries.
///
/// Uses wall-clock millis with `counter = u32::MAX` to ensure the stamp is
/// later than any episode written before this call.
fn current_hlc() -> HlcStamp {
    #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
    let wall_ms = chrono::Utc::now().timestamp_millis().max(0) as u64;
    HlcStamp::from_parts(wall_ms, u32::MAX, 0)
}

/// Public alias of [`current_hlc`] for use by sibling modules (e.g.
/// `compact_command`) that need a "now" HLC for `as_of_by_conversation` queries
/// without importing the private helper.
#[must_use]
pub fn current_hlc_for_query() -> HlcStamp {
    current_hlc()
}

/// Construct a [`DigestEpisode`] from a raw [`Episode`] known to be a digest,
/// filling `source_episode_ids` by parsing the stored content.
///
/// Returns `None` if the content cannot be decoded as a digest payload.
/// Used by `compact_command::unpack_digest` when looking up a digest by ID.
#[must_use]
pub fn digest_episode_from_raw(
    mut ep: Episode,
    conversation_id: ConversationId,
) -> Option<DigestEpisode> {
    if !episode_contains_digest(&ep.content) {
        return None;
    }
    let source_ids = decode_source_ids(&ep.content);
    ep.conversation_id = Some(conversation_id);
    Some(DigestEpisode {
        episode: ep,
        source_episode_ids: source_ids,
    })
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

    use crate::in_memory::InMemoryPort;
    use crate::recipes::conversation_digest::{
        ConversationDigestRecipe, DigestEpisode, RECIPE_TAG_VALUE,
    };

    /// Seed `n` user-message episodes for `conv_id` into `port`.
    async fn seed_episodes(
        port: &InMemoryPort,
        session_id: SessionId,
        conversation_id: ConversationId,
        n: usize,
    ) {
        for i in 0..n {
            let event = AgentEvent::UserPrompt {
                text: format!("User turn {i}: This is episode content number {i}."),
            };
            port.project_by_conversation(session_id, conversation_id, &event)
                .await
                .expect("seed project_by_conversation");
        }
    }

    // ── Test 1: digest creates Episode tagged ConversationDigest ─────────────

    #[tokio::test]
    async fn test_digest_creates_episode_tagged_conversation_digest() {
        let port = Arc::new(InMemoryPort::new());
        let sid = SessionId::new();
        let cid = ConversationId::new();
        seed_episodes(&*port, sid, cid, 5).await;

        let recipe =
            ConversationDigestRecipe::new(Arc::clone(&port) as Arc<dyn MemoryPort>, cid, sid);
        let digest = recipe.digest(3).await.expect("digest should succeed");

        // The episode content must embed the recipe tag.
        assert!(
            digest.episode.content.contains(RECIPE_TAG_VALUE),
            "digest episode content must contain the recipe tag '{RECIPE_TAG_VALUE}'; \
             got: {}",
            &digest.episode.content[..digest.episode.content.len().min(200)]
        );
    }

    // ── Test 2: digest preserves citation lineage (episode_ids) ──────────────

    #[tokio::test]
    async fn test_digest_preserves_citation_lineage() {
        let port = Arc::new(InMemoryPort::new());
        let sid = SessionId::new();
        let cid = ConversationId::new();
        seed_episodes(&*port, sid, cid, 4).await;

        let recipe =
            ConversationDigestRecipe::new(Arc::clone(&port) as Arc<dyn MemoryPort>, cid, sid);
        let digest = recipe.digest(4).await.expect("digest");

        // Must carry 4 source episode IDs.
        assert_eq!(
            digest.source_episode_ids.len(),
            4,
            "digest of 4 turns must cite 4 source episodes"
        );

        // The content JSON must embed the episode_ids array.
        assert!(
            digest.episode.content.contains("episode_ids"),
            "digest content must embed episode_ids for citation lineage"
        );
    }

    // ── Test 3: latest_digest returns most recent ─────────────────────────────

    #[tokio::test]
    async fn test_latest_digest_returns_most_recent() {
        let port = Arc::new(InMemoryPort::new());
        let sid = SessionId::new();
        let cid = ConversationId::new();
        seed_episodes(&*port, sid, cid, 6).await;

        let recipe =
            ConversationDigestRecipe::new(Arc::clone(&port) as Arc<dyn MemoryPort>, cid, sid);

        let _first = recipe.digest(2).await.expect("first digest");

        // Add more episodes between digests.
        seed_episodes(&*port, sid, cid, 2).await;
        let second = recipe.digest(2).await.expect("second digest");

        let latest = recipe
            .latest_digest()
            .await
            .expect("latest_digest ok")
            .expect("should have a digest");

        assert_eq!(
            latest.episode.hlc, second.episode.hlc,
            "latest_digest must return the most-recently written digest"
        );
    }

    // ── Test 4: unpack_to_turns reverses digest ───────────────────────────────

    #[tokio::test]
    async fn test_unpack_to_turns_reverses_digest() {
        let port = Arc::new(InMemoryPort::new());
        let sid = SessionId::new();
        let cid = ConversationId::new();
        seed_episodes(&*port, sid, cid, 3).await;

        let recipe =
            ConversationDigestRecipe::new(Arc::clone(&port) as Arc<dyn MemoryPort>, cid, sid);
        let digest = recipe.digest(3).await.expect("digest");

        let turns = recipe
            .unpack_to_turns(&digest)
            .await
            .expect("unpack_to_turns");

        assert_eq!(
            turns.len(),
            digest.source_episode_ids.len(),
            "unpack must recover all {} source episodes",
            digest.source_episode_ids.len()
        );

        let id_set: std::collections::HashSet<_> =
            digest.source_episode_ids.iter().copied().collect();
        for turn in &turns {
            assert!(
                id_set.contains(&turn.id),
                "unpack returned unexpected episode id {:?}",
                turn.id
            );
        }
    }

    // ── Test 5: latest_digest returns None when no digest exists ──────────────

    #[tokio::test]
    async fn test_latest_digest_returns_none_when_no_digest_exists() {
        let port = Arc::new(InMemoryPort::new());
        let sid = SessionId::new();
        let cid = ConversationId::new();

        let recipe =
            ConversationDigestRecipe::new(Arc::clone(&port) as Arc<dyn MemoryPort>, cid, sid);
        let result = recipe.latest_digest().await.expect("latest_digest ok");
        assert!(
            result.is_none(),
            "latest_digest must return None before any digest is written"
        );
    }

    // ── Test 6: digest on empty conversation succeeds with no source_ids ──────

    #[tokio::test]
    async fn test_digest_on_empty_conversation_returns_no_source_ids() {
        let port = Arc::new(InMemoryPort::new());
        let sid = SessionId::new();
        let cid = ConversationId::new();

        let recipe =
            ConversationDigestRecipe::new(Arc::clone(&port) as Arc<dyn MemoryPort>, cid, sid);
        let digest = recipe
            .digest(5)
            .await
            .expect("digest on empty conversation");

        assert!(
            digest.source_episode_ids.is_empty(),
            "source_episode_ids must be empty when no episodes exist before digest"
        );
        assert!(
            digest.episode.content.contains(RECIPE_TAG_VALUE),
            "digest episode must carry the recipe tag"
        );
    }

    // ── Test 7: total_tokens sums episode content correctly ───────────────────

    #[tokio::test]
    async fn test_total_tokens_sums_correctly() {
        use helios_core::{id::EpisodeId, memory::Episode};

        fn make_ep(content: &str) -> Episode {
            Episode {
                id: EpisodeId::new(),
                source: "test".into(),
                content: content.to_owned(),
                t_ref: None,
                hlc: helios_core::id::HlcStamp::from_parts(1, 0, 0),
                conversation_id: None,
                metadata: Default::default(),
            }
        }

        // 4 bytes = 1 token each; 3 episodes → 3 tokens.
        let episodes = vec![make_ep("aaaa"), make_ep("bbbb"), make_ep("cccc")];
        let total = ConversationDigestRecipe::total_tokens(&episodes);
        assert_eq!(total, 3, "3 × 4-byte episodes = 3 tokens");
    }

    // ── Test 8: unpack_to_turns with empty source_ids returns empty ───────────

    #[tokio::test]
    async fn test_unpack_to_turns_empty_source_ids_returns_empty() {
        use helios_core::{id::EpisodeId, memory::Episode};

        let port = Arc::new(InMemoryPort::new());
        let sid = SessionId::new();
        let cid = ConversationId::new();
        let recipe =
            ConversationDigestRecipe::new(Arc::clone(&port) as Arc<dyn MemoryPort>, cid, sid);

        let fake_digest = DigestEpisode {
            episode: Episode {
                id: EpisodeId::new(),
                source: "test".into(),
                content: "digest".into(),
                t_ref: None,
                hlc: helios_core::id::HlcStamp::from_parts(1, 0, 0),
                conversation_id: Some(cid),
                metadata: Default::default(),
            },
            source_episode_ids: vec![],
        };

        let turns = recipe
            .unpack_to_turns(&fake_digest)
            .await
            .expect("unpack empty");
        assert!(turns.is_empty(), "empty source_ids → empty turns");
    }
}
