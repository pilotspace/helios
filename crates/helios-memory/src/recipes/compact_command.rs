//! Handler implementations for the `/compact` and `/unpack` built-in slash
//! commands.
//!
//! # Design
//!
//! This module provides the **execution logic** for two built-in slash commands
//! whose **metadata** (name, description, args) lives in
//! `helios-extensibility::builtins::compact`.  The split respects crate tier
//! ordering — `helios-extensibility` (tier-unknown, infra) must not depend on
//! `helios-memory` (tier 1).
//!
//! | Component            | Location                                   |
//! |----------------------|--------------------------------------------|
//! | Metadata (`name` etc.)| `helios-extensibility::builtins::compact` |
//! | Handler (recipe calls)| this module (`helios-memory`)             |
//! | Wiring (meta ↔ handler)| engine bootstrap (Phase 18)              |
//!
//! # `/compact` — [`compact_conversation`]
//!
//! Calls [`ConversationDigestRecipe::digest`] for a given conversation and
//! returns the resulting [`DigestEpisode`].  Accepts an optional `turn_window`
//! (default [`DEFAULT_TURN_WINDOW`]).
//!
//! # `/unpack` — [`unpack_digest`]
//!
//! Calls [`ConversationDigestRecipe::unpack_to_turns`] on the most recent
//! digest for the conversation, or on a specific digest when one is supplied.
//! Returns the source [`Episode`]s in chronological order, or an error when
//! no digest exists.

use std::sync::Arc;

use helios_core::{
    error::{HeliosError, HeliosResult, MemoryError},
    id::{ConversationId, EpisodeId, SessionId},
    memory::Episode,
    traits::MemoryPort,
};

use crate::recipes::conversation_digest::{ConversationDigestRecipe, DigestEpisode};

/// Default number of turns included in a compaction window when the caller
/// does not supply an explicit `turn_window` argument.
pub const DEFAULT_TURN_WINDOW: usize = 20;

/// Outcome of a successful [`compact_conversation`] call.
#[derive(Debug, Clone)]
pub struct CompactResult {
    /// The digest episode produced by the compaction.
    pub digest: DigestEpisode,
    /// Number of source episodes included in the digest.
    pub source_count: usize,
}

/// Outcome of a successful [`unpack_digest`] call.
#[derive(Debug, Clone)]
pub struct UnpackResult {
    /// Source episodes recovered from the digest, in chronological order.
    pub turns: Vec<Episode>,
    /// The digest episode that was unpacked.
    pub digest: DigestEpisode,
}

/// Execute the `/compact` command for `conversation_id`.
///
/// Builds a [`ConversationDigestRecipe`] for the given port + conversation,
/// then calls [`ConversationDigestRecipe::digest`] with `turn_window`.
///
/// # Arguments
///
/// - `port` — the [`MemoryPort`] backing the conversation's episode store.
/// - `session_id` — required by the port write path.
/// - `conversation_id` — the conversation to compact.
/// - `turn_window` — how many recent non-digest episodes to include (defaults
///   to [`DEFAULT_TURN_WINDOW`] when `None`).
///
/// # Errors
///
/// Returns [`HeliosError::Memory`] if the recipe's digest call fails.
pub async fn compact_conversation(
    port: Arc<dyn MemoryPort>,
    session_id: SessionId,
    conversation_id: ConversationId,
    turn_window: Option<usize>,
) -> HeliosResult<CompactResult> {
    let window = turn_window.unwrap_or(DEFAULT_TURN_WINDOW);
    let recipe = ConversationDigestRecipe::new(port, conversation_id, session_id);
    let digest = recipe.digest(window).await.map_err(|e| {
        HeliosError::Memory(MemoryError(format!(
            "/compact: ConversationDigestRecipe::digest({window}) failed: {e}"
        )))
    })?;
    let source_count = digest.source_episode_ids.len();
    Ok(CompactResult {
        digest,
        source_count,
    })
}

/// Execute the `/unpack` command for `conversation_id`.
///
/// When `episode_id` is `Some(id)`, locates that specific episode in the
/// conversation, verifies it is a digest episode (errors if not), then calls
/// [`ConversationDigestRecipe::unpack_to_turns`] on it.
///
/// When `episode_id` is `None`, falls back to
/// [`ConversationDigestRecipe::latest_digest`] and unpacks the most recent
/// digest.
///
/// # Arguments
///
/// - `port` — the [`MemoryPort`] backing the conversation's episode store.
/// - `session_id` — required by the port write path.
/// - `conversation_id` — the conversation whose digest to unpack.
/// - `episode_id` — when `Some`, unpack that specific digest episode; when
///   `None`, unpack the most recent digest.
///
/// # Errors
///
/// - Returns [`HeliosError::Memory`] wrapping `"no digest found"` when no
///   digest has been written for the conversation yet (only when `None`).
/// - Returns [`HeliosError::Memory`] wrapping `"not a digest episode"` when the
///   supplied `episode_id` does not point to a digest episode.
/// - Returns [`HeliosError::Memory`] wrapping `"episode not found"` when the
///   supplied `episode_id` does not exist in the conversation.
/// - Returns [`HeliosError::Memory`] if the port query fails.
pub async fn unpack_digest(
    port: Arc<dyn MemoryPort>,
    session_id: SessionId,
    conversation_id: ConversationId,
    episode_id: Option<EpisodeId>,
) -> HeliosResult<UnpackResult> {
    let recipe = ConversationDigestRecipe::new(Arc::clone(&port), conversation_id, session_id);

    let digest = match episode_id {
        None => {
            // Fall back to the most recent digest in the conversation.
            recipe
                .latest_digest()
                .await
                .map_err(|e| {
                    HeliosError::Memory(MemoryError(format!(
                        "/unpack: latest_digest query failed: {e}"
                    )))
                })?
                .ok_or_else(|| {
                    HeliosError::Memory(MemoryError(format!(
                        "/unpack: no digest found for conversation {conversation_id}"
                    )))
                })?
        },
        Some(id) => {
            // Locate the specific episode by ID.
            let hlc = crate::recipes::conversation_digest::current_hlc_for_query();
            let all = port
                .as_of_by_conversation(conversation_id, hlc)
                .await
                .map_err(|e| {
                    HeliosError::Memory(MemoryError(format!(
                        "/unpack: as_of_by_conversation failed: {e}"
                    )))
                })?;

            let ep = all.into_iter().find(|e| e.id == id).ok_or_else(|| {
                HeliosError::Memory(MemoryError(format!(
                    "/unpack: episode not found: {id} in conversation {conversation_id}"
                )))
            })?;

            // Guard: the located episode must be a digest episode.
            if !ep
                .content
                .contains(crate::recipes::conversation_digest::RECIPE_TAG_VALUE)
            {
                return Err(HeliosError::Memory(MemoryError(format!(
                    "/unpack: not a digest episode: {id}"
                ))));
            }

            // Re-parse via latest_digest path to get source_episode_ids decoded.
            // We build a DigestEpisode manually using the decode helper exposed
            // from conversation_digest.
            crate::recipes::conversation_digest::digest_episode_from_raw(ep, conversation_id)
                .ok_or_else(|| {
                    HeliosError::Memory(MemoryError(format!(
                        "/unpack: failed to decode digest episode for id {id}"
                    )))
                })?
        },
    };

    let turns = recipe.unpack_to_turns(&digest).await.map_err(|e| {
        HeliosError::Memory(MemoryError(format!("/unpack: unpack_to_turns failed: {e}")))
    })?;

    Ok(UnpackResult { turns, digest })
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(all(test, feature = "dev-no-lunaris"))]
mod tests {
    use std::sync::Arc;

    use helios_core::{
        event::AgentEvent,
        id::{ConversationId, SessionId},
        traits::MemoryPort,
    };

    use crate::in_memory::InMemoryPort;

    use super::*;

    /// Seed `n` user-message episodes into `port` for `(session_id, conv_id)`.
    async fn seed(
        port: &InMemoryPort,
        session_id: SessionId,
        conversation_id: ConversationId,
        n: usize,
    ) {
        for i in 0..n {
            let ev = AgentEvent::UserPrompt {
                text: format!("turn {i}: content for episode {i}"),
            };
            port.project_by_conversation(session_id, conversation_id, &ev)
                .await
                .expect("seed");
        }
    }

    // ── Test 1: /compact invokes digest and returns a digest_id ──────────────

    #[tokio::test]
    async fn test_compact_invokes_digest_and_returns_digest_id() {
        let port = Arc::new(InMemoryPort::new());
        let sid = SessionId::new();
        let cid = ConversationId::new();
        seed(&*port, sid, cid, 5).await;

        let result = compact_conversation(port as Arc<dyn MemoryPort>, sid, cid, Some(5))
            .await
            .expect("compact_conversation");

        // The digest episode must have a non-zero HLC (was written to port).
        assert_ne!(result.digest.hlc().wall_ms, 0, "digest HLC must be set");
        // source_count must match seeded episodes (≤ turn_window).
        assert_eq!(result.source_count, 5);
        // DigestEpisode must carry citation lineage.
        assert_eq!(result.digest.source_episode_ids.len(), 5);
    }

    // ── Test 2: /unpack invokes unpack_to_turns and returns source episodes ───

    #[tokio::test]
    async fn test_unpack_returns_source_episodes() {
        let port = Arc::new(InMemoryPort::new());
        let sid = SessionId::new();
        let cid = ConversationId::new();
        seed(&*port, sid, cid, 4).await;

        // First compact to create a digest.
        let compact_result =
            compact_conversation(Arc::clone(&port) as Arc<dyn MemoryPort>, sid, cid, Some(4))
                .await
                .expect("compact");

        let unpack_result = unpack_digest(Arc::clone(&port) as Arc<dyn MemoryPort>, sid, cid, None)
            .await
            .expect("unpack");

        // Unpacked turns must match the citation lineage of the digest.
        assert_eq!(
            unpack_result.turns.len(),
            compact_result.digest.source_episode_ids.len(),
            "unpack must recover all source episodes"
        );

        // Every returned turn id must be in the citation set.
        let id_set: std::collections::HashSet<_> = compact_result
            .digest
            .source_episode_ids
            .iter()
            .copied()
            .collect();
        for turn in &unpack_result.turns {
            assert!(
                id_set.contains(&turn.id),
                "unpack returned unexpected id {:?}",
                turn.id
            );
        }
    }

    // ── Test 3a: /unpack on a non-digest episode id returns "not a digest" error

    #[tokio::test]
    async fn test_unpack_non_digest_episode_returns_not_a_digest_error() {
        use crate::recipes::conversation_digest::current_hlc_for_query;

        let port = Arc::new(InMemoryPort::new());
        let sid = SessionId::new();
        let cid = ConversationId::new();

        // Seed plain (non-digest) episodes.
        seed(&*port, sid, cid, 3).await;

        // Retrieve the ID of one of the plain episodes.
        let hlc = current_hlc_for_query();
        let all = (port.as_ref() as &dyn MemoryPort)
            .as_of_by_conversation(cid, hlc)
            .await
            .expect("as_of");
        let plain_id = all
            .into_iter()
            .find(|e| !e.content.contains("ConversationDigest"))
            .map(|e| e.id)
            .expect("must have a plain episode");

        // Supplying a non-digest episode_id must return "not a digest episode".
        let err = unpack_digest(port as Arc<dyn MemoryPort>, sid, cid, Some(plain_id))
            .await
            .expect_err("unpack of non-digest episode must fail");

        let msg = err.to_string();
        assert!(
            msg.contains("not a digest episode"),
            "error must mention 'not a digest episode'; got: {msg}"
        );
    }

    // ── Test 3b: /unpack with None on conversation with no digest returns error ─

    #[tokio::test]
    async fn test_unpack_no_digest_returns_error() {
        let port = Arc::new(InMemoryPort::new());
        let sid = SessionId::new();
        let cid = ConversationId::new();
        // No episodes, no digest written.

        let err = unpack_digest(port as Arc<dyn MemoryPort>, sid, cid, None)
            .await
            .expect_err("unpack on empty conversation must fail");

        // Error message must mention "no digest found".
        let msg = err.to_string();
        assert!(
            msg.contains("no digest found"),
            "error must mention 'no digest found'; got: {msg}"
        );
    }

    // ── Test 4: /compact with default turn_window succeeds ────────────────────

    #[tokio::test]
    async fn test_compact_with_default_turn_window() {
        let port = Arc::new(InMemoryPort::new());
        let sid = SessionId::new();
        let cid = ConversationId::new();
        seed(&*port, sid, cid, 3).await;

        // Pass None → DEFAULT_TURN_WINDOW (20) used internally.
        let result = compact_conversation(port as Arc<dyn MemoryPort>, sid, cid, None)
            .await
            .expect("compact with default window");

        // All 3 episodes fit within the 20-turn window.
        assert_eq!(result.source_count, 3);
    }

    // ── Test 5: /compact then /unpack roundtrip is idempotent ────────────────

    #[tokio::test]
    async fn test_compact_unpack_roundtrip_is_idempotent() {
        let port = Arc::new(InMemoryPort::new());
        let sid = SessionId::new();
        let cid = ConversationId::new();
        seed(&*port, sid, cid, 6).await;

        compact_conversation(Arc::clone(&port) as Arc<dyn MemoryPort>, sid, cid, Some(6))
            .await
            .expect("first compact");

        let first_unpack = unpack_digest(Arc::clone(&port) as Arc<dyn MemoryPort>, sid, cid, None)
            .await
            .expect("first unpack");

        // Second unpack must return same turns (idempotent — digest unchanged).
        let second_unpack = unpack_digest(Arc::clone(&port) as Arc<dyn MemoryPort>, sid, cid, None)
            .await
            .expect("second unpack");

        assert_eq!(
            first_unpack.turns.len(),
            second_unpack.turns.len(),
            "repeated unpack must return same turn count"
        );

        let first_ids: std::collections::HashSet<_> =
            first_unpack.turns.iter().map(|e| e.id).collect();
        let second_ids: std::collections::HashSet<_> =
            second_unpack.turns.iter().map(|e| e.id).collect();
        assert_eq!(
            first_ids, second_ids,
            "repeated unpack must return same episodes"
        );
    }
}
