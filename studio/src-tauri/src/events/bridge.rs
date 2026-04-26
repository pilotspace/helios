//! Bridge from [`helios_core::event::AgentEvent`] to [`super::StudioEvent`].
//!
//! This is a **lossy** translation — internal engine events
//! (`CompactionStarted`, `CompactionResumed`, `HookFired`, `AsOfRead`)
//! are not forwarded to the frontend because the React UI has no use for
//! them in Phase 2.
//!
//! Phase-specific events (`ArtifactCreated`, `ApprovalRequest`,
//! `SessionResumed`) have no `AgentEvent` source yet — they will be wired
//! in Phases 6 and 10 respectively.
//!
//! Note: [`StudioEvent::MemoryRecalled`] and [`StudioEvent::MemoryWritten`] are
//! Studio-local events emitted directly by `MemoryService` IPC handlers.
//! They do NOT pass through the AgentEvent bridge — no match arm needed here.

use helios_core::{
    event::{AgentEvent, StreamEvent},
    model::ContentBlock,
};

use super::StudioEvent;

/// Convert an [`AgentEvent`] to zero or one [`StudioEvent`].
///
/// Returns `None` for internal events that the frontend does not consume.
/// Callers should discard `None` values without logging — they are expected.
///
/// # Design note
///
/// This function intentionally uses `&AgentEvent` (shared reference) so
/// the caller retains ownership and can forward the same event to other
/// sinks (TUI, NDJSON log) without cloning the whole enum.
pub fn to_studio_event(event: &AgentEvent) -> Option<StudioEvent> {
    match event {
        // --- Streaming token chunks ---
        AgentEvent::Stream(StreamEvent::TextDelta { index, text }) => {
            Some(StudioEvent::TokenChunk {
                text: text.clone(),
                index: *index,
            })
        },

        // Other StreamEvent variants (Ping, ContentBlockStart, etc.) are
        // not surfaced to the frontend in Phase 2.
        AgentEvent::Stream(_) => None,

        // --- Complete assistant message ---
        AgentEvent::AssistantMessage(msg) => {
            let content = msg
                .content
                .iter()
                .filter_map(|block| match block {
                    ContentBlock::Text { text } => Some(text.as_str()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("");

            Some(StudioEvent::AssistantMessage {
                message_id: msg.id.to_string(),
                content,
                model: msg.model.clone(),
            })
        },

        // --- Tool dispatch ---
        AgentEvent::ToolCall { call } => Some(StudioEvent::ToolDispatch {
            call_id: call.id.to_string(),
            tool_name: call.name.clone(),
            input_preview: serde_json::to_string(&call.input).unwrap_or_else(|_| "{}".to_string()),
        }),

        // --- Tool result ---
        // ToolResult.is_error: bool (not Option<bool>)
        // ToolResult.output: serde_json::Value (not String)
        AgentEvent::ToolResult(result) => Some(StudioEvent::ToolResult {
            call_id: result.call_id.to_string(),
            success: !result.is_error,
            summary: result.output.to_string().chars().take(500).collect(),
        }),

        // --- Memory recall ---
        AgentEvent::Recalled {
            hits, budget_used, ..
        } => Some(StudioEvent::Recalled {
            hits: *hits,
            budget_used: *budget_used,
        }),

        // --- Plan step → PhaseStart ---
        AgentEvent::PlanStep { .. } => Some(StudioEvent::PhaseStart {
            phase: "plan".to_string(),
        }),

        // --- Verify result → PhaseComplete ---
        AgentEvent::VerifyResult(_) => Some(StudioEvent::PhaseComplete {
            phase: "verify".to_string(),
            success: true,
        }),

        // --- Session finished → CostUpdate ---
        // TokenUsage uses prompt_tokens/completion_tokens (not input_tokens/output_tokens)
        AgentEvent::SessionFinished { usage } => Some(StudioEvent::CostUpdate {
            input_tokens: usage.prompt_tokens,
            output_tokens: usage.completion_tokens,
            cost_usd: 0.0, // Cost calculation wired in Phase 5 (BYOK)
            steps: 0,
        }),

        // --- Session error ---
        AgentEvent::SessionError { error } => Some(StudioEvent::Error {
            message: error.clone(),
            code: "session_error".to_string(),
        }),

        // --- Session cancelled ---
        AgentEvent::SessionCancelled => Some(StudioEvent::Error {
            message: "Session cancelled".to_string(),
            code: "cancelled".to_string(),
        }),

        // --- Internal events not surfaced to frontend ---
        //
        // UserPrompt: the frontend already knows what it sent.
        // ToolProgress: granular tool stdout chunks; TUI uses these but
        //   frontend shows high-level ToolDispatch + ToolResult only.
        // CompactionStarted / CompactionResumed: memory internals.
        // Consolidated: memory internals.
        // AsOfRead: memory internals.
        // HookFired: audit events (Phase 9 audit log).
        AgentEvent::UserPrompt { .. }
        | AgentEvent::ToolProgress { .. }
        | AgentEvent::CompactionStarted { .. }
        | AgentEvent::CompactionResumed { .. }
        | AgentEvent::Consolidated(_)
        | AgentEvent::AsOfRead { .. }
        | AgentEvent::HookFired { .. } => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use helios_core::{
        event::{AgentEvent, AssistantMessage, StreamEvent},
        id::{MessageId, ToolCallId},
        model::{ContentBlock, TokenUsage},
        tool::{ToolCall, ToolResult},
    };

    #[test]
    fn test_text_delta_maps_to_token_chunk() {
        let event = AgentEvent::Stream(StreamEvent::TextDelta {
            index: 0,
            text: "hello".to_string(),
        });
        let studio = to_studio_event(&event).expect("TextDelta should produce a StudioEvent");
        match studio {
            StudioEvent::TokenChunk { text, index } => {
                assert_eq!(text, "hello");
                assert_eq!(index, 0);
            },
            other => panic!("Expected TokenChunk, got: {other:?}"),
        }
    }

    #[test]
    fn test_internal_events_return_none() {
        let events = vec![
            AgentEvent::CompactionStarted {
                trigger: "max_tokens".to_string(),
            },
            AgentEvent::UserPrompt {
                text: "hello".to_string(),
            },
        ];
        for event in &events {
            assert!(
                to_studio_event(event).is_none(),
                "Expected None for internal event: {event:?}"
            );
        }
    }

    #[test]
    fn test_session_error_maps_to_error() {
        let event = AgentEvent::SessionError {
            error: "timeout".to_string(),
        };
        let studio = to_studio_event(&event).expect("SessionError should produce a StudioEvent");
        match studio {
            StudioEvent::Error { message, code } => {
                assert_eq!(message, "timeout");
                assert_eq!(code, "session_error");
            },
            other => panic!("Expected Error, got: {other:?}"),
        }
    }

    #[test]
    fn test_session_cancelled_maps_to_error() {
        let event = AgentEvent::SessionCancelled;
        let studio =
            to_studio_event(&event).expect("SessionCancelled should produce a StudioEvent");
        match studio {
            StudioEvent::Error { code, .. } => {
                assert_eq!(code, "cancelled");
            },
            other => panic!("Expected Error, got: {other:?}"),
        }
    }

    #[test]
    fn test_tool_call_maps_to_tool_dispatch() {
        let call = ToolCall {
            id: ToolCallId::new(),
            name: "Read".to_string(),
            input: serde_json::json!({"path": "/tmp/test.txt"}),
        };
        let event = AgentEvent::ToolCall { call: call.clone() };
        let studio = to_studio_event(&event).expect("ToolCall should produce a StudioEvent");
        match studio {
            StudioEvent::ToolDispatch {
                call_id,
                tool_name,
                input_preview,
            } => {
                assert_eq!(call_id, call.id.to_string());
                assert_eq!(tool_name, "Read");
                assert!(input_preview.contains("path"));
            },
            other => panic!("Expected ToolDispatch, got: {other:?}"),
        }
    }

    #[test]
    fn test_tool_result_success_mapping() {
        let call_id = ToolCallId::new();
        let result = ToolResult {
            call_id: call_id.clone(),
            is_error: false,
            output: serde_json::json!("file contents here"),
        };
        let event = AgentEvent::ToolResult(result);
        let studio = to_studio_event(&event).expect("ToolResult should produce a StudioEvent");
        match studio {
            StudioEvent::ToolResult {
                call_id: out_id,
                success,
                ..
            } => {
                assert_eq!(out_id, call_id.to_string());
                assert!(success, "is_error=false should map to success=true");
            },
            other => panic!("Expected ToolResult, got: {other:?}"),
        }
    }

    #[test]
    fn test_tool_result_error_mapping() {
        let result = ToolResult {
            call_id: ToolCallId::new(),
            is_error: true,
            output: serde_json::json!("permission denied"),
        };
        let event = AgentEvent::ToolResult(result);
        let studio = to_studio_event(&event).expect("ToolResult should produce a StudioEvent");
        match studio {
            StudioEvent::ToolResult { success, .. } => {
                assert!(!success, "is_error=true should map to success=false");
            },
            other => panic!("Expected ToolResult, got: {other:?}"),
        }
    }

    #[test]
    fn test_assistant_message_maps_text_content() {
        let msg = AssistantMessage {
            id: MessageId::new(),
            model: "claude-opus-4-7".to_string(),
            content: vec![ContentBlock::Text {
                text: "Hello, world!".to_string(),
            }],
            stop_reason: None,
            usage: None,
        };
        let event = AgentEvent::AssistantMessage(msg);
        let studio =
            to_studio_event(&event).expect("AssistantMessage should produce a StudioEvent");
        match studio {
            StudioEvent::AssistantMessage { content, model, .. } => {
                assert_eq!(content, "Hello, world!");
                assert_eq!(model, "claude-opus-4-7");
            },
            other => panic!("Expected AssistantMessage, got: {other:?}"),
        }
    }

    #[test]
    fn test_session_finished_maps_to_cost_update() {
        let usage = TokenUsage {
            prompt_tokens: 100,
            completion_tokens: 50,
            cache_read_tokens: 0,
            cache_creation_tokens: 0,
        };
        let event = AgentEvent::SessionFinished { usage };
        let studio = to_studio_event(&event).expect("SessionFinished should produce a StudioEvent");
        match studio {
            StudioEvent::CostUpdate {
                input_tokens,
                output_tokens,
                cost_usd,
                ..
            } => {
                assert_eq!(input_tokens, 100);
                assert_eq!(output_tokens, 50);
                assert_eq!(cost_usd, 0.0);
            },
            other => panic!("Expected CostUpdate, got: {other:?}"),
        }
    }
}
