//! Event surfaces.
//!
//! - [`StreamEvent`] — low-level SSE-derived events from the model provider.
//!   Wire-compatible with Anthropic / `OpenAI` SSE shapes so Phase 3 does
//!   not need a translation layer.
//! - [`AgentEvent`] — high-level loop events the TUI / SDK / NDJSON sink
//!   observes. Wraps [`StreamEvent`] and adds memory-first (`Recalled`,
//!   `Consolidated`, `AsOfRead`) + plan-tree (`PlanStep`, `VerifyResult`)
//!   variants per REQUIREMENTS.md CORE-02.
//! - [`AssistantMessage`] — fully-accumulated assistant turn (once streaming
//!   ends).

use serde::{Deserialize, Serialize};

use crate::hook::{HookEvent, HookOutcome};
use crate::id::{HlcStamp, MessageId, PlanNodeId, ToolCallId};
use crate::memory::{CompactionReport, Lsn};
use crate::model::{ContentBlock, StopReason, TokenUsage};
use crate::tool::{ToolCall, ToolEvent as ToolStreamEvent, ToolResult};
use crate::verify::VerifyReport;

/// Discriminator for [`StreamEvent::ContentBlockStart`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ContentBlockStart {
    /// Text block is beginning.
    Text,
    /// Tool-use block is beginning.
    ToolUse {
        /// Tool-call id.
        id: ToolCallId,
        /// Tool name.
        name: String,
    },
    /// Anthropic extended-thinking block is beginning.
    Thinking,
    /// `OpenAI` o-series reasoning block is beginning.
    Reasoning,
}

/// Low-level SSE event stream. Variants map 1:1 to Anthropic Messages SSE.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum StreamEvent {
    /// Start of a new assistant message. Usage often arrives later.
    MessageStart {
        /// Stable message identifier.
        message_id: MessageId,
        /// Model name the provider is using.
        model: String,
    },

    /// Start of a content block inside the current message.
    ContentBlockStart {
        /// Content-block index inside the message.
        index: u32,
        /// What kind of block this is.
        block: ContentBlockStart,
    },

    /// Text token delta.
    TextDelta {
        /// Content-block index.
        index: u32,
        /// Text chunk.
        text: String,
    },

    /// Tool-use block started — drives the `saw_tool_use_block` flag in the
    /// engine's stream-watcher.
    ToolUseStart {
        /// Content-block index.
        index: u32,
        /// Tool-call identifier.
        tool_use_id: ToolCallId,
        /// Tool name.
        name: String,
    },

    /// Tool-input JSON streaming (partial `input` field of a `tool_use`).
    InputJsonDelta {
        /// Content-block index.
        index: u32,
        /// Partial JSON fragment.
        json: String,
    },

    /// Thinking-block delta (Anthropic extended thinking).
    ThinkingDelta {
        /// Content-block index.
        index: u32,
        /// Thinking chunk.
        text: String,
    },

    /// Reasoning-content delta (`OpenAI` o-series).
    ReasoningDelta {
        /// Content-block index.
        index: u32,
        /// Reasoning chunk.
        text: String,
    },

    /// End of the current content block.
    ContentBlockStop {
        /// Content-block index.
        index: u32,
    },

    /// Message-level delta (usually carries final stop reason + usage).
    MessageDelta {
        /// Final stop reason (may be updated multiple times mid-stream).
        stop_reason: Option<StopReason>,
        /// Usage snapshot.
        usage: Option<TokenUsage>,
    },

    /// Message stopped.
    MessageStop,

    /// SSE keepalive (`:ping`). Resets the watchdog. No payload.
    Ping,

    /// Provider-surfaced error.
    Error {
        /// Short machine kind.
        kind: String,
        /// Human message.
        message: String,
    },
}

/// Fully-accumulated assistant message (emitted once streaming ends).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AssistantMessage {
    /// Message identifier.
    pub id: MessageId,
    /// Model name that produced the message.
    pub model: String,
    /// Ordered content blocks accumulated from the stream.
    pub content: Vec<ContentBlock>,
    /// Final stop reason (if reported).
    pub stop_reason: Option<StopReason>,
    /// Final usage (if reported).
    pub usage: Option<TokenUsage>,
}

/// High-level loop events. Consumed by the TUI, SDK, and NDJSON sink.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AgentEvent {
    /// User's initial prompt or a mid-session follow-up.
    UserPrompt {
        /// Prompt text.
        text: String,
    },

    /// Complete assistant message (all content blocks accumulated).
    AssistantMessage(AssistantMessage),

    /// Low-level stream event pass-through (wrapped for SDK / NDJSON).
    Stream(StreamEvent),

    /// A tool was dispatched; carries the call metadata.
    ToolCall {
        /// The originating call.
        call: ToolCall,
    },

    /// Tool produced a streaming event during execution.
    ToolProgress {
        /// Originating call id.
        call_id: ToolCallId,
        /// Streaming event from the tool.
        event: ToolStreamEvent,
    },

    /// Tool completed; carries the final result.
    ToolResult(ToolResult),

    /// Memory — Lunaris recall returned hits.
    Recalled {
        /// Number of episodes returned.
        hits: u32,
        /// Token budget the retrieved episodes consumed.
        budget_used: u32,
        /// Whether the underlying recall signalled backpressure (e.g., via
        /// `lunaris::Hit::degraded` aggregation). Added 2026-04-22 per Phase 2
        /// D-03; older wire JSON decodes to `false` via `#[serde(default)]`.
        #[serde(default)]
        degraded: bool,
    },

    /// Memory — reactive compaction pass started. Emitted the moment the
    /// engine enters `Session<Compacting>` (W3 scope). `trigger` is a short
    /// machine-readable reason code (`"max_tokens"`, `"ratio"`, `"manual"`).
    CompactionStarted {
        /// Reason the compaction was kicked off.
        trigger: String,
    },

    /// Memory — reactive compaction finished and the engine is resuming the
    /// stream. `lsn` is the log-sequence-number produced by the compact pass
    /// (the one the `wait_for_compaction` ordering gate was satisfied for).
    CompactionResumed {
        /// LSN the engine waited for before resuming.
        #[serde(default)]
        lsn: Lsn,
    },

    /// Memory — consolidation produced a report.
    Consolidated(CompactionReport),

    /// Memory — an as-of read produced a snapshot.
    AsOfRead {
        /// HLC stamp read at.
        hlc: HlcStamp,
        /// Episode count in the snapshot.
        episode_count: u32,
    },

    /// Plan phase produced or revised a plan step.
    PlanStep {
        /// Plan-node identifier.
        node_id: PlanNodeId,
        /// Short summary.
        summary: String,
        /// Parent plan node (if any).
        parent: Option<PlanNodeId>,
    },

    /// Verify phase produced a structured report.
    VerifyResult(VerifyReport),

    /// Hook fired; included for audit.
    HookFired {
        /// Hook discriminator.
        event: HookEvent,
        /// Handler outcome.
        outcome: HookOutcome,
    },

    /// Session finished normally.
    SessionFinished {
        /// Final token usage.
        usage: TokenUsage,
    },

    /// Session cancelled.
    SessionCancelled,

    /// Session hit an error.
    SessionError {
        /// Error description.
        error: String,
    },
}

#[cfg(test)]
mod tests {
    use super::{AgentEvent, AssistantMessage, ContentBlockStart, StreamEvent};
    use crate::id::{HlcStamp, MessageId, PlanNodeId, ToolCallId};
    use crate::model::StopReason;

    #[test]
    fn test_stream_event_ping_no_payload() {
        let j = serde_json::to_string(&StreamEvent::Ping).expect("serialize Ping");
        assert_eq!(j, "{\"type\":\"ping\"}");
    }

    #[test]
    fn test_stream_event_text_delta_anthropic_shape() {
        let ev = StreamEvent::TextDelta {
            index: 0,
            text: "hi".into(),
        };
        let j = serde_json::to_string(&ev).expect("serialize TextDelta");
        assert!(j.contains("\"type\":\"text_delta\""));
        assert!(j.contains("\"index\":0"));
        assert!(j.contains("\"text\":\"hi\""));
    }

    #[test]
    fn test_stream_event_message_delta_optional_stop_reason_roundtrip() {
        let ev = StreamEvent::MessageDelta {
            stop_reason: None,
            usage: None,
        };
        let j = serde_json::to_string(&ev).expect("serialize");
        let back: StreamEvent = serde_json::from_str(&j).expect("deserialize");
        assert_eq!(ev, back);
    }

    #[test]
    fn test_stream_event_content_block_start_tool_use_roundtrip() {
        let ev = StreamEvent::ContentBlockStart {
            index: 2,
            block: ContentBlockStart::ToolUse {
                id: ToolCallId::new(),
                name: "Bash".into(),
            },
        };
        let j = serde_json::to_string(&ev).expect("serialize");
        let back: StreamEvent = serde_json::from_str(&j).expect("deserialize");
        assert_eq!(ev, back);
    }

    #[test]
    fn test_agent_event_recalled_variant_roundtrip() {
        let ev = AgentEvent::Recalled {
            hits: 12,
            budget_used: 4096,
            degraded: false,
        };
        let j = serde_json::to_string(&ev).expect("serialize Recalled");
        assert!(j.contains("\"type\":\"recalled\""));
        let back: AgentEvent = serde_json::from_str(&j).expect("deserialize");
        assert_eq!(ev, back);
    }

    #[test]
    fn test_agent_event_recalled_degraded_defaults_false_for_old_wire() {
        // Back-compat: pre-retrofit wire JSON (no `degraded` field) must still parse.
        // `#[serde(default)]` materializes the missing field as `bool::default() == false`.
        let old_wire = r#"{"type":"recalled","hits":7,"budget_used":1024}"#;
        let back: AgentEvent =
            serde_json::from_str(old_wire).expect("deserialize old-wire Recalled");
        match back {
            AgentEvent::Recalled {
                hits,
                budget_used,
                degraded,
            } => {
                assert_eq!(hits, 7);
                assert_eq!(budget_used, 1024);
                assert!(!degraded, "absent field must default to false");
            },
            other => panic!("wrong variant: {other:?}"),
        }
    }

    #[test]
    fn test_agent_event_recalled_degraded_true_roundtrip() {
        let ev = AgentEvent::Recalled {
            hits: 3,
            budget_used: 512,
            degraded: true,
        };
        let j = serde_json::to_string(&ev).expect("serialize Recalled degraded=true");
        assert!(
            j.contains("\"degraded\":true"),
            "degraded flag missing: {j}"
        );
        let back: AgentEvent = serde_json::from_str(&j).expect("deserialize");
        assert_eq!(ev, back);
    }

    #[test]
    fn test_agent_event_plan_step_variant_roundtrip() {
        let ev = AgentEvent::PlanStep {
            node_id: PlanNodeId::new(),
            summary: "bootstrap".into(),
            parent: None,
        };
        let j = serde_json::to_string(&ev).expect("serialize PlanStep");
        let back: AgentEvent = serde_json::from_str(&j).expect("deserialize");
        assert_eq!(ev, back);
    }

    #[test]
    fn test_agent_event_as_of_read_variant_roundtrip() {
        let ev = AgentEvent::AsOfRead {
            hlc: HlcStamp::from_parts(42, 1, 0),
            episode_count: 9,
        };
        let j = serde_json::to_string(&ev).expect("serialize AsOfRead");
        let back: AgentEvent = serde_json::from_str(&j).expect("deserialize");
        assert_eq!(ev, back);
    }

    #[test]
    fn test_assistant_message_with_stop_reason() {
        let msg = AssistantMessage {
            id: MessageId::new(),
            model: "claude-opus-4-7".into(),
            content: vec![],
            stop_reason: Some(StopReason::EndTurn),
            usage: None,
        };
        let j = serde_json::to_string(&msg).expect("serialize AssistantMessage");
        let back: AssistantMessage = serde_json::from_str(&j).expect("deserialize");
        assert_eq!(msg, back);
    }
}
