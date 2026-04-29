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
    id::{ConversationId, SessionId},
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
/// Fetches the most recent digest for the conversation via
/// [`ConversationDigestRecipe::latest_digest`], then calls
/// [`ConversationDigestRecipe::unpack_to_turns`] on it.
///
/// # Arguments
///
/// - `port` — the [`MemoryPort`] backing the conversation's episode store.
/// - `session_id` — required by the port write path.
/// - `conversation_id` — the conversation whose latest digest to unpack.
///
/// # Errors
///
/// - Returns [`HeliosError::Memory`] wrapping `"no digest found"` when no
///   digest has been written for the conversation yet.
/// - Returns [`HeliosError::Memory`] if the port query fails.
pub async fn unpack_digest(
    port: Arc<dyn MemoryPort>,
    session_id: SessionId,
    conversation_id: ConversationId,
) -> HeliosResult<UnpackResult> {
    let recipe = ConversationDigestRecipe::new(port, conversation_id, session_id);

    let digest = recipe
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
        })?;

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

        let unpack_result = unpack_digest(Arc::clone(&port) as Arc<dyn MemoryPort>, sid, cid)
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

    // ── Test 3: /unpack on conversation with no digest returns error ──────────

    #[tokio::test]
    async fn test_unpack_no_digest_returns_error() {
        let port = Arc::new(InMemoryPort::new());
        let sid = SessionId::new();
        let cid = ConversationId::new();
        // No episodes, no digest written.

        let err = unpack_digest(port as Arc<dyn MemoryPort>, sid, cid)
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

        let first_unpack = unpack_digest(Arc::clone(&port) as Arc<dyn MemoryPort>, sid, cid)
            .await
            .expect("first unpack");

        // Second unpack must return same turns (idempotent — digest unchanged).
        let second_unpack = unpack_digest(Arc::clone(&port) as Arc<dyn MemoryPort>, sid, cid)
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
