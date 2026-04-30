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

/// Identifies a slot in the composed model prompt.
///
/// Emitted inside [`AgentEvent::PromptComposed`] to let audit consumers
/// understand how the prompt was assembled without re-deriving it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PromptSource {
    /// The static system-instruction block.
    System,
    /// A memory slice recalled from Lunaris for the given recipe name.
    Memory {
        /// Name of the Lunaris recipe that produced this slice.
        recipe: String,
    },
    /// Prior conversation history (user + assistant turns).
    History,
    /// The current user prompt text.
    UserPrompt,
    /// Serialized tool schemas injected for tool-use routing.
    Tools,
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

    /// Smart-prompt assembled — emitted once per phase before `model.stream`.
    ///
    /// Carries the ordered slot taxonomy and byte sizes so audit consumers
    /// can verify what was in scope without replaying the whole conversation.
    /// The taxonomy reflects the *current* prompt composition; richer slot
    /// assembly (multi-recipe memory slices, HELIOS.md injection) lands in
    /// v1.2 when the smart-prompt composer ships.
    PromptComposed {
        /// Ordered slots used to build the prompt (system → memory → history
        /// → user → tools).
        sources: Vec<PromptSource>,
        /// Byte length of each slot's serialized content, in `sources` order.
        sizes: Vec<usize>,
    },
}

#[cfg(test)]
mod tests {
    use super::{AgentEvent, AssistantMessage, ContentBlockStart, PromptSource, StreamEvent};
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

    // ── T11 PromptComposed tests ────────────────────────────────────────────

    #[test]
    fn test_prompt_composed_roundtrip() {
        let ev = AgentEvent::PromptComposed {
            sources: vec![
                PromptSource::System,
                PromptSource::Memory {
                    recipe: "helios_scratchpad".into(),
                },
                PromptSource::History,
                PromptSource::UserPrompt,
                PromptSource::Tools,
            ],
            sizes: vec![512, 1024, 2048, 128, 4096],
        };
        let j = serde_json::to_string(&ev).expect("serialize PromptComposed");
        assert!(
            j.contains("\"type\":\"prompt_composed\""),
            "missing type tag: {j}"
        );
        let back: AgentEvent = serde_json::from_str(&j).expect("deserialize PromptComposed");
        assert_eq!(ev, back);
    }

    #[test]
    fn test_prompt_composed_sources_match_slot_order() {
        // Sources must be emitted in canonical order: System < Memory < History
        // < UserPrompt < Tools (slot index order).
        let sources = vec![
            PromptSource::System,
            PromptSource::Memory {
                recipe: "r1".into(),
            },
            PromptSource::History,
            PromptSource::UserPrompt,
            PromptSource::Tools,
        ];
        let sizes: Vec<usize> = vec![10, 20, 30, 40, 50];
        let ev = AgentEvent::PromptComposed {
            sources: sources.clone(),
            sizes: sizes.clone(),
        };
        match &ev {
            AgentEvent::PromptComposed {
                sources: s,
                sizes: z,
            } => {
                assert_eq!(s.len(), 5, "expected 5 slots");
                assert!(matches!(s[0], PromptSource::System));
                assert!(matches!(&s[1], PromptSource::Memory { recipe } if recipe == "r1"));
                assert!(matches!(s[2], PromptSource::History));
                assert!(matches!(s[3], PromptSource::UserPrompt));
                assert!(matches!(s[4], PromptSource::Tools));
                assert_eq!(z, &sizes);
            },
            _ => panic!("wrong variant"),
        }
    }

    #[test]
    fn test_prompt_composed_sizes_are_byte_lengths() {
        // sizes[i] must equal the byte length of the corresponding slot content.
        let system_text = "You are a helpful assistant.";
        let user_text = "Hello!";
        let tool_json = r#"[{"name":"Read"}]"#;
        let ev = AgentEvent::PromptComposed {
            sources: vec![
                PromptSource::System,
                PromptSource::UserPrompt,
                PromptSource::Tools,
            ],
            sizes: vec![system_text.len(), user_text.len(), tool_json.len()],
        };
        match &ev {
            AgentEvent::PromptComposed { sizes, .. } => {
                assert_eq!(sizes[0], 28, "system byte length mismatch");
                assert_eq!(sizes[1], 6, "user_prompt byte length mismatch");
                assert_eq!(sizes[2], 17, "tools byte length mismatch");
            },
            _ => panic!("wrong variant"),
        }
    }

    #[test]
    fn test_prompt_source_memory_recipe_roundtrip() {
        let src = PromptSource::Memory {
            recipe: "episodic_log".into(),
        };
        let j = serde_json::to_string(&src).expect("serialize PromptSource::Memory");
        assert!(j.contains("\"kind\":\"memory\""), "missing kind tag: {j}");
        assert!(j.contains("\"episodic_log\""), "missing recipe: {j}");
        let back: PromptSource = serde_json::from_str(&j).expect("deserialize PromptSource");
        assert_eq!(src, back);
    }
}
