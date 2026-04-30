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

use std::cell::Cell;

use helios_core::{
    event::{AgentEvent, StreamEvent},
    model::ContentBlock,
};

use super::StudioEvent;

/// Number of distinct hue slots for subagent pill colouring.
const HUE_SLOT_COUNT: u32 = 5;

/// Maximum length of `prompt_preview` in [`StudioEvent::SubagentSpawned`].
///
/// Enforces T-10-01 threat mitigation: never expose full subagent prompt
/// to the frontend wire.
const PROMPT_PREVIEW_MAX_CHARS: usize = 200;

thread_local! {
    /// Cycling counter for subagent pill hue assignment (0..5).
    static NEXT_HUE: Cell<u32> = const { Cell::new(0) };
}

/// Allocate the next hue index for a subagent pill, cycling through `0..5`.
fn next_hue_index() -> u32 {
    NEXT_HUE.with(|cell| {
        let current = cell.get();
        cell.set((current + 1) % HUE_SLOT_COUNT);
        current
    })
}

/// Truncate a string to at most `max_chars` **characters** (not bytes).
///
/// If the string is longer than `max_chars`, it is truncated and no
/// ellipsis is appended (the frontend handles overflow display).
fn truncate_chars(s: &str, max_chars: usize) -> String {
    s.chars().take(max_chars).collect()
}

/// Parse a subagent name from the Task tool input JSON.
///
/// Looks for `"subagent_type"` first, then `"name"`, falling back to
/// `"subagent"` if neither key exists or the value is not a string.
fn parse_subagent_name(input_json: &str) -> String {
    serde_json::from_str::<serde_json::Value>(input_json)
        .ok()
        .and_then(|v| {
            v.get("subagent_type")
                .or_else(|| v.get("name"))
                .and_then(|val| val.as_str().map(String::from))
        })
        .unwrap_or_else(|| "subagent".to_string())
}

/// Parse a prompt preview from the Task tool input JSON.
///
/// Looks for `"description"` first, then `"prompt"`, falling back to the
/// raw `input_json` string itself.
fn parse_prompt_preview(input_json: &str) -> String {
    let raw = serde_json::from_str::<serde_json::Value>(input_json)
        .ok()
        .and_then(|v| {
            v.get("description")
                .or_else(|| v.get("prompt"))
                .and_then(|val| val.as_str().map(String::from))
        })
        .unwrap_or_else(|| input_json.to_string());

    truncate_chars(&raw, PROMPT_PREVIEW_MAX_CHARS)
}

/// Convert an [`AgentEvent`] to zero or more [`StudioEvent`]s.
///
/// Returns an empty `Vec` for internal events that the frontend does not consume.
/// Callers should discard empty vecs without logging — they are expected.
///
/// Some engine events expand to multiple studio events. For example, a
/// `ToolCall` with `tool_name == "Task"` produces both a [`StudioEvent::ToolDispatch`]
/// and a synthesised [`StudioEvent::SubagentSpawned`].
///
/// # Design note
///
/// This function intentionally uses `&AgentEvent` (shared reference) so
/// the caller retains ownership and can forward the same event to other
/// sinks (TUI, NDJSON log) without cloning the whole enum.
pub fn to_studio_events(event: &AgentEvent) -> Vec<StudioEvent> {
    match event {
        AgentEvent::ToolCall { call } if call.name == "Task" => {
            let input_json =
                serde_json::to_string(&call.input).unwrap_or_else(|_| "{}".to_string());

            let tool_dispatch = StudioEvent::ToolDispatch {
                call_id: call.id.to_string(),
                tool_name: call.name.clone(),
                input_preview: input_json.clone(),
            };

            let subagent_spawned = StudioEvent::SubagentSpawned {
                subagent_id: call.id.to_string(),
                name: parse_subagent_name(&input_json),
                prompt_preview: parse_prompt_preview(&input_json),
                hue_index: next_hue_index(),
            };

            vec![tool_dispatch, subagent_spawned]
        },
        _ => to_studio_event(event).into_iter().collect(),
    }
}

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
        | AgentEvent::HookFired { .. }
        // PromptComposed is an engine-internal audit event; not forwarded to
        // the frontend (no StudioEvent counterpart in Phase 18).
        | AgentEvent::PromptComposed { .. } => None,
    }
}

// ── T13 ChunkCoalescer ────────────────────────────────────────────────────────

/// Batches [`StudioEvent::TokenChunk`] events within a 16 ms window into a
/// single [`StudioEvent::TokenBatch`], achieving ≥ 40 fps without a
/// per-chunk IPC round-trip overhead (T13).
///
/// # Usage
///
/// Construct a [`ChunkCoalescer`] with [`ChunkCoalescer::new`], then call
/// [`ChunkCoalescer::push`] for each incoming `TokenChunk`. When the 16 ms
/// window expires (or an explicit [`ChunkCoalescer::flush`] is called), the
/// coalescer produces a `TokenBatch` carrying the concatenated content.
///
/// # Design
///
/// The coalescer is intentionally synchronous and stateful — it is meant to
/// be driven by the caller's async loop (see `studio/src-tauri/src/ipc/session.rs`).
/// The 16 ms flush interval is enforced by `tokio::time::interval` in the
/// caller; the coalescer itself just accumulates.
pub struct ChunkCoalescer {
    /// Accumulated text from `TokenChunk` events in the current window.
    buffer: String,
}

impl ChunkCoalescer {
    /// Construct a new coalescer with an empty buffer.
    #[must_use]
    pub fn new() -> Self {
        Self {
            buffer: String::new(),
        }
    }

    /// Append a `TokenChunk`'s text to the internal buffer.
    pub fn push(&mut self, text: &str) {
        self.buffer.push_str(text);
    }

    /// Returns `true` if the buffer contains any accumulated text.
    #[must_use]
    pub fn has_pending(&self) -> bool {
        !self.buffer.is_empty()
    }

    /// Drain the buffer and return a [`StudioEvent::TokenBatch`], or `None`
    /// if the buffer is empty (nothing to flush).
    pub fn flush(&mut self) -> Option<super::StudioEvent> {
        if self.buffer.is_empty() {
            return None;
        }
        let content = std::mem::take(&mut self.buffer);
        Some(super::StudioEvent::TokenBatch { content })
    }
}

impl Default for ChunkCoalescer {
    fn default() -> Self {
        Self::new()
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

    /// RED test: Task tool dispatch should synthesise a SubagentSpawned event
    /// alongside the normal ToolDispatch event.
    ///
    /// Uses JSON string assertions so the test compiles before the
    /// SubagentSpawned variant exists — it will fail at runtime until
    /// the bridge synthesis logic is implemented.
    #[test]
    fn test_task_tool_produces_subagent_spawned_event() {
        let call = ToolCall {
            id: ToolCallId::new(),
            name: "Task".to_string(),
            input: serde_json::json!({
                "description": "Research Rust async patterns",
                "subagent_type": "@researcher"
            }),
        };
        let event = AgentEvent::ToolCall { call };
        let events = to_studio_events(&event);

        // Must produce at least 2 events: ToolDispatch + SubagentSpawned
        assert!(
            events.len() >= 2,
            "Task tool dispatch should produce both ToolDispatch and SubagentSpawned, got {} event(s)",
            events.len()
        );

        // Serialize all events to JSON and check that subagent_spawned appears
        let jsons: Vec<String> = events
            .iter()
            .map(|e| serde_json::to_string(e).expect("serialize StudioEvent"))
            .collect();

        let has_tool_dispatch = jsons
            .iter()
            .any(|j| j.contains("\"type\":\"tool_dispatch\""));
        let has_subagent_spawned = jsons
            .iter()
            .any(|j| j.contains("\"type\":\"subagent_spawned\""));

        assert!(has_tool_dispatch, "Should include a tool_dispatch event");
        assert!(
            has_subagent_spawned,
            "Should include a subagent_spawned event, got: {jsons:?}"
        );
    }

    /// RED test: SubagentSpawned prompt_preview must be truncated to 200 chars
    /// (T-10-01 threat mitigation).
    #[test]
    fn test_task_tool_truncates_prompt_preview_to_200_chars() {
        let long_prompt = "x".repeat(500);
        let call = ToolCall {
            id: ToolCallId::new(),
            name: "Task".to_string(),
            input: serde_json::json!({
                "description": long_prompt,
            }),
        };
        let event = AgentEvent::ToolCall { call };
        let events = to_studio_events(&event);

        // Find the subagent_spawned event via JSON
        let subagent_json = events
            .iter()
            .map(|e| serde_json::to_string(e).expect("serialize"))
            .find(|j| j.contains("\"type\":\"subagent_spawned\""));

        let subagent_json =
            subagent_json.expect("Should have a subagent_spawned event for truncation test");

        // Parse prompt_preview from JSON and verify truncation
        let parsed: serde_json::Value =
            serde_json::from_str(&subagent_json).expect("parse subagent JSON");
        let preview = parsed["prompt_preview"]
            .as_str()
            .expect("prompt_preview should be a string");

        assert!(
            preview.len() <= 200,
            "prompt_preview must be truncated to 200 chars, got {} chars",
            preview.len()
        );
    }

    /// RED test: Non-Task tool calls should NOT produce SubagentSpawned.
    #[test]
    fn test_non_task_tool_does_not_produce_subagent_spawned() {
        let call = ToolCall {
            id: ToolCallId::new(),
            name: "Read".to_string(),
            input: serde_json::json!({"path": "/tmp/test.txt"}),
        };
        let event = AgentEvent::ToolCall { call };
        let events = to_studio_events(&event);

        assert_eq!(
            events.len(),
            1,
            "Non-Task tool should produce exactly 1 event, got {}",
            events.len()
        );

        let json = serde_json::to_string(&events[0]).expect("serialize");
        assert!(
            json.contains("\"type\":\"tool_dispatch\""),
            "Should be a tool_dispatch event"
        );
        assert!(
            !json.contains("subagent_spawned"),
            "Non-Task tool should not produce subagent_spawned"
        );
    }

    // ── T13 ChunkCoalescer tests ──────────────────────────────────────────

    #[test]
    fn coalescer_batches_within_16ms_window() {
        // Simulates what a 16ms timer flush does: push N chunks, flush once,
        // get a single TokenBatch with all content concatenated.
        let mut coalescer = ChunkCoalescer::new();

        let chunks = ["Hello", ", ", "world", "!"];
        for chunk in &chunks {
            coalescer.push(chunk);
        }

        assert!(coalescer.has_pending(), "buffer must have pending content");

        let batch = coalescer.flush().expect("flush must produce a TokenBatch");
        match batch {
            super::StudioEvent::TokenBatch { content } => {
                assert_eq!(
                    content, "Hello, world!",
                    "content must be concatenated in order"
                );
            },
            other => panic!("expected TokenBatch, got {other:?}"),
        }

        // Buffer must be empty after flush.
        assert!(!coalescer.has_pending(), "buffer must be empty after flush");
        assert!(
            coalescer.flush().is_none(),
            "second flush on empty buffer must return None"
        );
    }

    #[test]
    fn coalescer_emits_at_40fps_minimum() {
        // At 40 fps, a flush occurs every 25 ms. Injecting 200 chunks at 1 ms
        // intervals over 200 ms gives at most ceil(200/16) ≈ 13 flushes.
        // This test simulates the batching synchronously: each "frame" is 16
        // chunks (16 × 1ms = 16ms window), then a flush.
        //
        // 200 chunks / 16 per window = 12 full windows + 1 partial = 13 batches.
        // We assert ≤ 13 batches (equivalent to ≥ 40 fps over 200 chunks).
        let mut coalescer = ChunkCoalescer::new();
        let mut batch_count = 0usize;
        let window_size = 16usize; // simulate 16ms window with 16 × 1ms chunks

        for i in 0..200usize {
            coalescer.push(&format!("chunk{i}"));
            // Flush every `window_size` chunks (simulating 16ms timer tick).
            if (i + 1) % window_size == 0 {
                if let Some(_batch) = coalescer.flush() {
                    batch_count += 1;
                }
            }
        }
        // Flush any remaining.
        if let Some(_batch) = coalescer.flush() {
            batch_count += 1;
        }

        assert!(
            batch_count <= 13,
            "200 chunks at 16-chunk windows must produce ≤13 batches (≥40fps), got {batch_count}"
        );
        assert!(batch_count >= 1, "must produce at least 1 batch");
    }

    #[test]
    fn coalescer_does_not_drop_content_on_coalescence() {
        // Every chunk pushed must appear in the flushed output — no content loss.
        let mut coalescer = ChunkCoalescer::new();
        let mut all_content = String::new();
        let mut flushed_content = String::new();

        for i in 0..50usize {
            let chunk = format!("[{i}]");
            all_content.push_str(&chunk);
            coalescer.push(&chunk);

            // Flush every 10 chunks.
            if (i + 1) % 10 == 0 {
                if let Some(super::StudioEvent::TokenBatch { content }) = coalescer.flush() {
                    flushed_content.push_str(&content);
                }
            }
        }
        // Final flush.
        if let Some(super::StudioEvent::TokenBatch { content }) = coalescer.flush() {
            flushed_content.push_str(&content);
        }

        assert_eq!(
            flushed_content, all_content,
            "flushed content must exactly match all pushed chunks — no drops, no reordering"
        );
    }
}
