//! Hook envelope + outcome types.
//!
//! [`HookEvent`] is the 9-member discriminator pinned by D-07 — the
//! claude-code schema superset (`REFERENCES.md §3.3`) overrides CORE-02's
//! 6-member floor. [`HookEnvelope`] carries per-event payloads; [`HookOutcome`]
//! is the handler's return shape (mirrors `SyncHookJSONOutputSchema` in
//! claude-code's `coreSchemas.ts`).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::id::{AgentId, SessionId, ToolCallId};
use crate::permission::{Decision, PermissionMode};

/// Nine-variant hook discriminator. Pinned by D-07 against
/// `claude-code/entrypoints/sdk/coreSchemas.ts:355-383`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum HookEvent {
    /// Before a tool is dispatched.
    PreToolUse,
    /// After a tool succeeded.
    PostToolUse,
    /// After a tool failed.
    PostToolUseFailure,
    /// User submitted a prompt (can intercept / rewrite).
    UserPromptSubmit,
    /// Session initialized (startup / resume / clear / compact).
    SessionStart,
    /// Session is about to stop.
    Stop,
    /// A subagent is being spawned.
    SubagentStart,
    /// Context is about to be compacted.
    PreCompact,
    /// A tool-permission request is being evaluated.
    PermissionRequest,
}

/// Source of a `SessionStart` hook.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SessionStartSource {
    /// Fresh session on CLI / TUI startup.
    Startup,
    /// Session resumed from disk.
    Resume,
    /// Session re-initialized via `/clear`.
    Clear,
    /// Session restarted after a compaction pass.
    Compact,
}

/// Trigger that fired the `PreCompact` hook.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CompactTrigger {
    /// User invoked compaction.
    Manual,
    /// Engine hit `MaxTokens` and triggered automatic compaction.
    Auto,
}

/// Minimal subagent spec — carried inside [`HookPayload::SubagentStart`] so
/// Plan 04's `Spawner` trait signature compiles. Phase 5 may extend this with
/// additional fields.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SubagentSpec {
    /// Tool allowlist for the subagent.
    pub tool_allowlist: Vec<String>,
    /// Maximum recursion depth for this branch.
    pub depth_limit: u8,
    /// Starter prompt for the subagent.
    pub prompt: String,
}

/// Input payload passed to a hook handler. The variant selected lines up with
/// the envelope's [`HookEvent`] discriminator.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum HookPayload {
    /// Payload for `PreToolUse`.
    PreToolUse {
        /// Tool name about to run.
        tool_name: String,
        /// Tool input.
        tool_input: serde_json::Value,
        /// Tool-call identifier.
        tool_use_id: ToolCallId,
    },
    /// Payload for `PostToolUse` (success).
    PostToolUse {
        /// Tool name.
        tool_name: String,
        /// Tool input.
        tool_input: serde_json::Value,
        /// Tool response.
        tool_response: serde_json::Value,
        /// Tool-call identifier.
        tool_use_id: ToolCallId,
    },
    /// Payload for `PostToolUseFailure`.
    PostToolUseFailure {
        /// Tool name.
        tool_name: String,
        /// Tool input.
        tool_input: serde_json::Value,
        /// Tool-call identifier.
        tool_use_id: ToolCallId,
        /// Error description.
        error: String,
    },
    /// Payload for `UserPromptSubmit`.
    UserPromptSubmit {
        /// Raw prompt text.
        prompt: String,
    },
    /// Payload for `SessionStart`.
    SessionStart {
        /// Reason the session is starting.
        source: SessionStartSource,
    },
    /// Payload for `Stop`.
    Stop {
        /// Whether a `stop_hook` is already active upstream.
        stop_hook_active: bool,
        /// Last assistant message (if any).
        last_assistant_message: Option<String>,
    },
    /// Payload for `SubagentStart`.
    SubagentStart {
        /// Subagent specification.
        subagent_spec: SubagentSpec,
    },
    /// Payload for `PreCompact`.
    PreCompact {
        /// Trigger mode.
        trigger: CompactTrigger,
    },
    /// Payload for `PermissionRequest`.
    PermissionRequest {
        /// Tool name requesting permission.
        tool_name: String,
        /// Tool input being evaluated.
        tool_input: serde_json::Value,
    },
}

/// Hook envelope — matches claude-code's `BaseHookInputSchema`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HookEnvelope {
    /// Parent session.
    pub session_id: SessionId,
    /// Path to the on-disk transcript (JSONL).
    pub transcript_path: PathBuf,
    /// Session cwd.
    pub cwd: PathBuf,
    /// Current permission mode (may change over the session's life).
    pub permission_mode: Option<PermissionMode>,
    /// Agent id (for subagent contexts).
    pub agent_id: Option<AgentId>,
    /// Agent type identifier (opaque string).
    pub agent_type: Option<String>,
    /// Hook discriminator — selects which `payload` variant is in use.
    pub event: HookEvent,
    /// Event-specific payload.
    pub payload: HookPayload,
}

/// Coarse permission gate produced by a hook.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HookDecision {
    /// Hook approved the call (equivalent to `Decision::Allow`).
    Approve,
    /// Hook blocked the call (produces `Decision::Deny { HookBlock }`).
    Block,
}

/// Event-specific fine-grained outcome. Mirrors claude-code's per-hook sync
/// output shapes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "hookEventName")]
pub enum HookSpecificOutcome {
    /// `PreToolUse` fine-grained outcome.
    PreToolUse {
        /// Per-call permission decision override.
        permission_decision: Option<Decision>,
        /// Rewritten tool input (if the hook modified it).
        updated_input: Option<serde_json::Value>,
        /// Additional system-context string to inject.
        additional_context: Option<String>,
    },
    /// `PostToolUse` fine-grained outcome.
    PostToolUse {
        /// Additional system-context string to inject.
        additional_context: Option<String>,
        /// Rewritten MCP tool output (if applicable).
        updated_mcp_tool_output: Option<serde_json::Value>,
    },
}

/// Hook handler output. Mirrors claude-code's `SyncHookJSONOutputSchema`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct HookOutcome {
    /// If `Some(false)`, the loop aborts after this hook.
    ///
    /// Serialized as `"continue"` on the wire (`continue` is a Rust keyword,
    /// so the field name is `continue_`).
    #[serde(rename = "continue")]
    pub continue_: Option<bool>,
    /// If `true`, the CLI / TUI suppresses the hook's stdout/stderr.
    pub suppress_output: Option<bool>,
    /// Short reason string (shown to the user on stop).
    pub stop_reason: Option<String>,
    /// Coarse permission gate.
    pub decision: Option<HookDecision>,
    /// System-level message injected into the assistant's next turn.
    pub system_message: Option<String>,
    /// Human-readable reason for the outcome.
    pub reason: Option<String>,
    /// Event-specific fine-grained outcome.
    pub hook_specific: Option<HookSpecificOutcome>,
}

impl HookOutcome {
    /// A terminal outcome halts the hook cascade in the engine.
    ///
    /// Returns `true` when either `continue_` is `Some(false)` or `decision`
    /// is `Some(HookDecision::Block)`.
    #[must_use]
    pub fn is_terminal(&self) -> bool {
        matches!(self.continue_, Some(false)) || matches!(self.decision, Some(HookDecision::Block))
    }
}

#[cfg(test)]
mod tests {
    use super::{
        CompactTrigger, HookDecision, HookEnvelope, HookEvent, HookOutcome, HookPayload,
        SessionStartSource, SubagentSpec,
    };
    use crate::id::SessionId;

    #[test]
    fn test_all_nine_variants_serde_pascal_case() {
        let variants = [
            (HookEvent::PreToolUse, "\"PreToolUse\""),
            (HookEvent::PostToolUse, "\"PostToolUse\""),
            (HookEvent::PostToolUseFailure, "\"PostToolUseFailure\""),
            (HookEvent::UserPromptSubmit, "\"UserPromptSubmit\""),
            (HookEvent::SessionStart, "\"SessionStart\""),
            (HookEvent::Stop, "\"Stop\""),
            (HookEvent::SubagentStart, "\"SubagentStart\""),
            (HookEvent::PreCompact, "\"PreCompact\""),
            (HookEvent::PermissionRequest, "\"PermissionRequest\""),
        ];
        for (ev, expect) in variants {
            let j = serde_json::to_string(&ev).expect("serialize HookEvent");
            assert_eq!(j, expect, "PascalCase drift for {ev:?}");
            let back: HookEvent = serde_json::from_str(&j).expect("deserialize");
            assert_eq!(back, ev);
        }
    }

    #[test]
    fn test_hook_event_variant_count_is_nine() {
        // Exhaustive match — if any variant is added/removed, this test fails
        // to compile, keeping D-07 in sync with the code.
        let count = |e: HookEvent| -> u8 {
            match e {
                HookEvent::PreToolUse
                | HookEvent::PostToolUse
                | HookEvent::PostToolUseFailure
                | HookEvent::UserPromptSubmit
                | HookEvent::SessionStart
                | HookEvent::Stop
                | HookEvent::SubagentStart
                | HookEvent::PreCompact
                | HookEvent::PermissionRequest => 1,
            }
        };
        assert_eq!(count(HookEvent::PreToolUse), 1);
    }

    #[test]
    fn test_hook_outcome_is_terminal_truth_table() {
        // Default: not terminal.
        let default = HookOutcome::default();
        assert!(!default.is_terminal());

        // continue_ = Some(false): terminal.
        let stop = HookOutcome {
            continue_: Some(false),
            ..Default::default()
        };
        assert!(stop.is_terminal());

        // decision = Block: terminal.
        let block = HookOutcome {
            decision: Some(HookDecision::Block),
            ..Default::default()
        };
        assert!(block.is_terminal());

        // decision = Approve: not terminal.
        let approve = HookOutcome {
            decision: Some(HookDecision::Approve),
            ..Default::default()
        };
        assert!(!approve.is_terminal());
    }

    #[test]
    fn test_hook_outcome_continue_field_renamed_on_wire() {
        let o = HookOutcome {
            continue_: Some(true),
            ..Default::default()
        };
        let j = serde_json::to_string(&o).expect("serialize HookOutcome");
        assert!(
            j.contains("\"continue\":true"),
            "continue_ must serialize as 'continue': {j}"
        );
        assert!(!j.contains("continue_"));
    }

    #[test]
    fn test_envelope_subagent_start_payload_roundtrip() {
        let env = HookEnvelope {
            session_id: SessionId::new(),
            transcript_path: "/tmp/t.jsonl".into(),
            cwd: "/tmp".into(),
            permission_mode: None,
            agent_id: None,
            agent_type: None,
            event: HookEvent::SubagentStart,
            payload: HookPayload::SubagentStart {
                subagent_spec: SubagentSpec {
                    tool_allowlist: vec!["Read".into(), "Bash".into()],
                    depth_limit: 2,
                    prompt: "inspect logs".into(),
                },
            },
        };
        let j = serde_json::to_string(&env).expect("serialize envelope");
        let back: HookEnvelope = serde_json::from_str(&j).expect("deserialize envelope");
        assert_eq!(env, back);
    }

    #[test]
    fn test_pre_compact_payload_roundtrip() {
        let env = HookEnvelope {
            session_id: SessionId::new(),
            transcript_path: "/tmp/t.jsonl".into(),
            cwd: "/tmp".into(),
            permission_mode: None,
            agent_id: None,
            agent_type: None,
            event: HookEvent::PreCompact,
            payload: HookPayload::PreCompact {
                trigger: CompactTrigger::Auto,
            },
        };
        let j = serde_json::to_string(&env).expect("serialize");
        let back: HookEnvelope = serde_json::from_str(&j).expect("deserialize");
        assert_eq!(env, back);
        assert!(matches!(
            env.payload,
            HookPayload::PreCompact {
                trigger: CompactTrigger::Auto
            }
        ));
    }

    #[test]
    fn test_session_start_source_serde_lowercase() {
        assert_eq!(
            serde_json::to_string(&SessionStartSource::Startup).unwrap(),
            "\"startup\""
        );
        assert_eq!(
            serde_json::to_string(&SessionStartSource::Resume).unwrap(),
            "\"resume\""
        );
    }
}
