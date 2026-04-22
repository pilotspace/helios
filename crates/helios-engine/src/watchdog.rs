//! Stream-watchdog value types — [`StreamOutcome`], [`ToolUseBlock`],
//! and [`DEFAULT_IDLE_BUDGET`].
//!
//! The actual consumer lives in [`crate::stream`]. This module is a
//! deliberately thin surface so downstream Phase 5 plans can import
//! `StreamOutcome` without pulling the consumer's generic machinery.
//!
//! References: plan 05-01, CONTEXT D-05 / D-06, REFERENCES §3.5.

use std::time::Duration;

use helios_core::id::ToolCallId;
use helios_core::model::StopReason;
use serde_json::Value;

/// Default idle budget before the stream watchdog trips — 45 s (D-06).
///
/// Callers typically thread `AgentContext::watchdog_duration` into
/// [`crate::stream::consume_stream_with_watchdog`]; this constant is the
/// default value on `AgentContext` and mirrored here for standalone use.
pub const DEFAULT_IDLE_BUDGET: Duration = Duration::from_secs(45);

/// An accumulated `tool_use` content block assembled from
/// `ToolUseStart` + a sequence of `InputJsonDelta` fragments.
///
/// `input` is parsed from the concatenated JSON fragments once the matching
/// `ContentBlockStop` fires (or the stream ends while a partial block is
/// still open).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolUseBlock {
    /// Tool-call identifier carried on the originating `ToolUseStart`.
    pub id: ToolCallId,
    /// Tool name (e.g., `"Read"`, `"Bash"`).
    pub name: String,
    /// Parsed `input` JSON (defaults to `{}` when no fragment arrived).
    pub input: Value,
}

/// Result of consuming one model-response stream to completion.
///
/// The load-bearing field is [`StreamOutcome::saw_tool_use_block`] — it is
/// the dispatch gate the Phase 5 agent loop consults AFTER the stream
/// ends. `stop_reason` is advisory (REFERENCES §3.5 / D-05): a reliable
/// harness dispatches iff `saw_tool_use_block`, regardless of `stop_reason`.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct StreamOutcome {
    /// True iff the stream emitted at least one `StreamEvent::ToolUseStart`.
    /// This is the D-05 dispatch gate — set once, never cleared.
    pub saw_tool_use_block: bool,
    /// Captured from the last `MessageDelta` that carried one.
    pub stop_reason: Option<StopReason>,
    /// Assembled tool-use blocks in stream order.
    pub tool_use_blocks: Vec<ToolUseBlock>,
    /// Concatenation of every `TextDelta.text`.
    pub text: String,
}

#[cfg(test)]
mod tests {
    use super::{DEFAULT_IDLE_BUDGET, StreamOutcome};
    use std::time::Duration;

    #[test]
    fn default_idle_budget_is_forty_five_seconds() {
        assert_eq!(DEFAULT_IDLE_BUDGET, Duration::from_secs(45));
    }

    #[test]
    fn stream_outcome_default_is_empty() {
        let o = StreamOutcome::default();
        assert!(!o.saw_tool_use_block);
        assert!(o.stop_reason.is_none());
        assert!(o.tool_use_blocks.is_empty());
        assert!(o.text.is_empty());
    }

    #[test]
    fn stream_outcome_is_clone_and_eq() {
        let o = StreamOutcome::default();
        let o2 = o.clone();
        assert_eq!(o, o2);
    }
}
