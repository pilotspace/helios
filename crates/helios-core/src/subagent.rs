//! Subagent orchestration types.
//!
//! [`SubagentBrief`] is the input contract dispatched to a child agent: task
//! description, allowed recipes, allowed tools, concurrency slot, and an
//! optional [`tokio_util::sync::CancellationToken`] for cooperative
//! cancellation (skipped during serialisation — tokens are process-local).
//!
//! [`SubagentSummary`] is the output contract returned when the child agent
//! terminates: outcome, produced artifacts, key facts distilled for memory
//! consolidation, episode references, and wall-clock elapsed milliseconds.
//!
//! [`RecipeKind`] enumerates the Lunaris recipes a subagent is permitted to
//! activate.  Explicit allow-listing prevents recipe-scope creep in nested
//! agent invocations.

use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use crate::id::{ArtifactId, EpisodeId};

// ── SubagentBrief ──────────────────────────────────────────────────────────

/// Input contract for spawning a child agent.
///
/// The `cancel_token` field is **not** serialised: `CancellationToken` is a
/// process-local handle and has no meaningful wire representation.  It is
/// injected by the engine immediately before dispatch and dropped once the
/// subagent terminates.
///
/// # Example
///
/// ```rust
/// use helios_core::subagent::{SubagentBrief, RecipeKind};
///
/// let brief = SubagentBrief {
///     name: "refactor-agent".into(),
///     task: "Extract method X into its own module".into(),
///     inputs: serde_json::json!({ "file": "src/main.rs" }),
///     allowed_recipes: vec![RecipeKind::EpisodicLog],
///     allowed_tools: Some(vec!["read_file".into(), "write_file".into()]),
///     cancel_token: None,
///     concurrency_slot: 0,
/// };
/// assert_eq!(brief.name, "refactor-agent");
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubagentBrief {
    /// Human-readable name for this subagent invocation (used in traces +
    /// Studio UI pills).
    pub name: String,

    /// Natural-language task description handed to the subagent as its goal.
    pub task: String,

    /// Structured inputs passed alongside the task.  Intentionally untyped
    /// (`serde_json::Value`) so callers can supply arbitrary JSON without
    /// needing a bespoke type per recipe.
    pub inputs: serde_json::Value,

    /// Lunaris recipes the subagent may activate.  Empty list = no recipe
    /// access (pure tool-use agent).
    pub allowed_recipes: Vec<RecipeKind>,

    /// Tool names the subagent may call.  `None` = inherit the parent's full
    /// tool set; `Some([])` = no tools.
    pub allowed_tools: Option<Vec<String>>,

    /// Cooperative cancellation handle.  Skipped in serde — tokens are
    /// process-local and cannot be meaningfully serialised.
    #[serde(skip)]
    pub cancel_token: Option<CancellationToken>,

    /// Index into the engine's concurrency semaphore.  `0` = slot not yet
    /// assigned (default before engine dispatch).
    pub concurrency_slot: u32,
}

// ── SubagentSummary ────────────────────────────────────────────────────────

/// Output contract returned by a child agent on termination.
///
/// # Example
///
/// ```rust
/// use helios_core::subagent::{SubagentSummary, SubagentOutcome};
/// use helios_core::id::{ArtifactId, EpisodeId};
///
/// let summary = SubagentSummary {
///     name: "refactor-agent".into(),
///     outcome: SubagentOutcome::Completed,
///     artifacts: vec![ArtifactId::new()],
///     key_facts: vec!["Extracted 3 methods".into()],
///     episode_refs: vec![EpisodeId::new()],
///     elapsed_ms: 1234,
/// };
/// assert_eq!(summary.elapsed_ms, 1234);
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubagentSummary {
    /// Matches the `name` field from the originating [`SubagentBrief`].
    pub name: String,

    /// Terminal outcome of the subagent run.
    pub outcome: SubagentOutcome,

    /// IDs of artifacts produced during the run (files written, patches
    /// applied, test reports, etc.).
    pub artifacts: Vec<ArtifactId>,

    /// Key facts distilled for memory consolidation in the parent Reflect
    /// phase.
    pub key_facts: Vec<String>,

    /// Episode IDs written to Lunaris during the run.
    pub episode_refs: Vec<EpisodeId>,

    /// Wall-clock milliseconds from dispatch to termination.
    pub elapsed_ms: u64,
}

// ── SubagentOutcome ────────────────────────────────────────────────────────

/// Terminal outcome of a subagent run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SubagentOutcome {
    /// The subagent completed its task successfully.
    Completed,

    /// The subagent was cancelled via its [`tokio_util::sync::CancellationToken`]
    /// before finishing.
    Cancelled,

    /// The subagent failed.  The inner `String` carries a human-readable
    /// error message (not a full stack-trace — that is captured in the episode
    /// log).
    Failed(String),
}

// ── RecipeKind ─────────────────────────────────────────────────────────────

/// Lunaris recipe a subagent is permitted to activate.
///
/// The allow-list is explicit to prevent recipe-scope creep in nested agent
/// invocations.  The engine validates `SubagentBrief::allowed_recipes` before
/// dispatching.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RecipeKind {
    /// Raw episode log — append and recall full episodes.
    EpisodicLog,

    /// Conversation digest — compact conversation history across sessions.
    ConversationDigest,

    /// Artifact history — track file / patch lineage.
    ArtifactHistory,

    /// Project knowledge — structured facts scoped to a repository.
    ProjectKnowledge,

    /// Helios scratchpad — per-conversation working memory (default recipe).
    HeliosScratchpad,
}

// ── Tests ──────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::id::{ArtifactId, EpisodeId};

    fn minimal_brief() -> SubagentBrief {
        SubagentBrief {
            name: "test-agent".into(),
            task: "do something".into(),
            inputs: serde_json::json!({"key": "value"}),
            allowed_recipes: vec![RecipeKind::EpisodicLog],
            allowed_tools: None,
            cancel_token: None,
            concurrency_slot: 1,
        }
    }

    fn minimal_summary() -> SubagentSummary {
        SubagentSummary {
            name: "test-agent".into(),
            outcome: SubagentOutcome::Completed,
            artifacts: vec![ArtifactId::new()],
            key_facts: vec!["fact one".into()],
            episode_refs: vec![EpisodeId::new()],
            elapsed_ms: 500,
        }
    }

    // ── Test 1 ──────────────────────────────────────────────────────────────

    #[test]
    fn test_subagent_brief_serde_roundtrip() {
        let brief = minimal_brief();
        let json = serde_json::to_string(&brief).expect("serialize SubagentBrief");
        let back: SubagentBrief = serde_json::from_str(&json).expect("deserialize SubagentBrief");
        assert_eq!(brief.name, back.name);
        assert_eq!(brief.task, back.task);
        assert_eq!(brief.concurrency_slot, back.concurrency_slot);
        assert_eq!(brief.allowed_recipes, back.allowed_recipes);
        assert!(back.allowed_tools.is_none());
    }

    // ── Test 2 ──────────────────────────────────────────────────────────────

    #[test]
    fn test_subagent_summary_serde_roundtrip() {
        let summary = minimal_summary();
        let json = serde_json::to_string(&summary).expect("serialize SubagentSummary");
        let back: SubagentSummary =
            serde_json::from_str(&json).expect("deserialize SubagentSummary");
        assert_eq!(summary.name, back.name);
        assert_eq!(summary.outcome, back.outcome);
        assert_eq!(summary.elapsed_ms, back.elapsed_ms);
        assert_eq!(summary.key_facts, back.key_facts);
        assert_eq!(summary.artifacts.len(), back.artifacts.len());
        assert_eq!(summary.episode_refs.len(), back.episode_refs.len());
    }

    // ── Test 3 ──────────────────────────────────────────────────────────────

    #[test]
    fn test_subagent_outcome_failed_carries_message() {
        let msg = "network timeout after 30s";
        let outcome = SubagentOutcome::Failed(msg.into());
        let json = serde_json::to_string(&outcome).expect("serialize SubagentOutcome::Failed");
        let back: SubagentOutcome =
            serde_json::from_str(&json).expect("deserialize SubagentOutcome::Failed");
        assert_eq!(outcome, back);
        // Verify the message survives the round-trip intact.
        match back {
            SubagentOutcome::Failed(s) => assert_eq!(s, msg),
            other => panic!("expected Failed, got {other:?}"),
        }
    }

    // ── Test 4 ──────────────────────────────────────────────────────────────

    /// `cancel_token` must be absent from the serialised JSON because it is
    /// process-local and cannot be meaningfully transmitted over the wire.
    #[test]
    fn test_subagent_brief_cancel_token_skipped_in_serde() {
        let mut brief = minimal_brief();
        brief.cancel_token = Some(CancellationToken::new());

        let json = serde_json::to_string(&brief).expect("serialize brief with token");
        // The key "cancel_token" must not appear in the JSON output.
        assert!(
            !json.contains("cancel_token"),
            "cancel_token must be skipped in JSON; got: {json}"
        );

        // Deserialising the JSON must succeed and produce `None`.
        let back: SubagentBrief = serde_json::from_str(&json).expect("deserialize");
        assert!(
            back.cancel_token.is_none(),
            "cancel_token must deserialise as None"
        );
    }

    // ── Test 5 ──────────────────────────────────────────────────────────────

    #[test]
    fn test_recipe_kind_all_variants_serialize() {
        let variants = [
            RecipeKind::EpisodicLog,
            RecipeKind::ConversationDigest,
            RecipeKind::ArtifactHistory,
            RecipeKind::ProjectKnowledge,
            RecipeKind::HeliosScratchpad,
        ];
        for variant in &variants {
            let json = serde_json::to_string(variant)
                .unwrap_or_else(|e| panic!("failed to serialize {variant:?}: {e}"));
            let back: RecipeKind = serde_json::from_str(&json)
                .unwrap_or_else(|e| panic!("failed to deserialize {json}: {e}"));
            assert_eq!(variant, &back, "roundtrip failed for {variant:?}");
        }
    }

    // ── Test 6 ──────────────────────────────────────────────────────────────

    #[test]
    fn test_subagent_summary_elapsed_ms() {
        let mut summary = minimal_summary();
        summary.elapsed_ms = u64::MAX;
        let json = serde_json::to_string(&summary).expect("serialize");
        let back: SubagentSummary = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(
            back.elapsed_ms,
            u64::MAX,
            "elapsed_ms must survive u64::MAX roundtrip"
        );

        summary.elapsed_ms = 0;
        let json = serde_json::to_string(&summary).expect("serialize zero");
        let back: SubagentSummary = serde_json::from_str(&json).expect("deserialize zero");
        assert_eq!(back.elapsed_ms, 0, "elapsed_ms must survive 0 roundtrip");
    }
}
