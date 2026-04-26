//! Studio event types for Tauri IPC streaming.
//!
//! [`StudioEvent`] is the frontend-shaped projection of
//! [`helios_core::AgentEvent`]. It carries only what the React UI
//! needs — no internal engine state (compaction LSNs, HLC stamps,
//! hook outcomes) leaks to the WebView.
//!
//! # Bridge
//!
//! [`bridge::to_studio_event`] translates from `AgentEvent` to
//! `Option<StudioEvent>`. Returning `None` means the event is
//! intentionally not forwarded to the frontend.

pub mod bridge;

use serde::{Deserialize, Serialize};
use specta::Type;

/// A single memory citation hit for the frontend.
///
/// Carried inside [`StudioEvent::MemoryRecalled`] to provide rich
/// citation data for inline citation chips (MEM-S03).
#[derive(Clone, Debug, Serialize, Deserialize, Type)]
pub struct CitationHitResponse {
    /// Human-readable title of the memory source.
    pub source_title: String,
    /// Preview snippet of the memory content (max ~200 chars).
    pub snippet: String,
    /// HLC timestamp of the memory entry (unix ms).
    pub hlc_timestamp: i64,
    /// Relevance score from recall (0.0 to 1.0).
    pub relevance_score: f64,
}

/// Events streamed from the Tauri backend to the React frontend
/// via `Channel<StudioEvent>`.
///
/// # Derives
///
/// - `Clone` + `Serialize` are required by [`tauri::ipc::Channel<T>`].
/// - `Type` enables Specta v2 TypeScript binding generation.
/// - `Deserialize` is added for serde round-trip tests.
///
/// # Wire format
///
/// Serialises as a tagged JSON object (`"type"` discriminator,
/// `snake_case` variant names). Example:
/// ```json
/// {"type":"token_chunk","text":"hello","index":0}
/// ```
#[derive(Clone, Debug, Serialize, Deserialize, Type)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum StudioEvent {
    /// Streaming text token chunk from the model.
    TokenChunk {
        /// The text content of this chunk.
        text: String,
        /// Index of the content block this chunk belongs to.
        index: u32,
    },

    /// Complete assistant message (accumulated from token chunks).
    AssistantMessage {
        /// Message identifier (from the provider).
        message_id: String,
        /// The full text content of the message.
        content: String,
        /// Model that generated this message (e.g. `"claude-opus-4-7"`).
        model: String,
    },

    /// A tool was dispatched to execute.
    ToolDispatch {
        /// Tool call identifier (matches the `tool_use` block id).
        call_id: String,
        /// Tool name (e.g., `"Read"`, `"Write"`, `"Bash"`).
        tool_name: String,
        /// Tool input serialised as a JSON string (truncated for display).
        input_preview: String,
    },

    /// Tool execution completed with a result.
    ToolResult {
        /// Tool call identifier (matches the originating `ToolDispatch`).
        call_id: String,
        /// `true` if the tool succeeded, `false` if it reported an error.
        success: bool,
        /// Result summary (truncated to 500 chars for display).
        summary: String,
    },

    /// An artifact was created by the agent.
    ///
    /// Placeholder in Phase 2 — real data sourced from Phase 6 artifact tools.
    ArtifactCreated {
        /// Artifact identifier (UUID string).
        artifact_id: String,
        /// Artifact kind: `code`, `markdown`, `html`, `react`, `svg`,
        /// `mermaid`, `python`, `json`, or `csv`.
        kind: String,
        /// Human-readable artifact title.
        title: String,
        /// Initial version identifier for MVCC tracking.
        version_id: String,
    },

    /// An existing artifact was updated (new MVCC version created).
    ///
    /// Placeholder in Phase 2 — real data from Phase 6.
    ArtifactUpdated {
        /// Artifact identifier.
        artifact_id: String,
        /// New version identifier.
        version_id: String,
    },

    /// An agent phase has started (`plan`, `act`, `verify`, `reflect`).
    PhaseStart {
        /// Phase name (lower-case).
        phase: String,
    },

    /// An agent phase has completed.
    PhaseComplete {
        /// Phase name (lower-case).
        phase: String,
        /// `true` if the phase succeeded; `false` on failure or timeout.
        success: bool,
    },

    /// Memory recall completed — indicates Lunaris returned episodes.
    Recalled {
        /// Number of episodes recalled from Lunaris.
        hits: u32,
        /// Token budget consumed by the recalled episodes.
        budget_used: u32,
    },

    /// Rich memory recall with citation data for inline citation chips (MEM-S03).
    ///
    /// Emitted by `MemoryService` during `build_context()`, NOT by the engine
    /// `Recalled` event. This is a Studio-local event — the engine's `Recalled`
    /// variant remains for budget tracking.
    MemoryRecalled {
        /// Citation hits with source titles, snippets, timestamps, scores.
        hits: Vec<CitationHitResponse>,
    },

    /// A memory entry was written (MEM-S05). Frontend fires toast-with-undo.
    MemoryWritten {
        /// Model-generated summary of the memory entry (max 48 chars).
        summary: String,
        /// Entry ID for undo (delete) operations.
        entry_id: String,
    },

    /// A tool requires user approval before execution.
    ///
    /// Placeholder in Phase 2 — real routing from Phase 10.
    ApprovalRequest {
        /// Request identifier used to submit the approval decision.
        request_id: String,
        /// Tool name requiring approval.
        tool_name: String,
        /// Approval tier: `"auto"`, `"default"`, or `"critical"`.
        tier: String,
        /// Human-readable description of what the tool wants to do.
        description: String,
    },

    /// Cost and token usage update for the current session.
    CostUpdate {
        /// Total input (prompt) tokens used in this session.
        input_tokens: u32,
        /// Total output (completion) tokens used in this session.
        output_tokens: u32,
        /// Estimated cost in USD (cost calculation wired in Phase 5).
        cost_usd: f64,
        /// Number of agentic steps completed.
        steps: u32,
    },

    /// A session was resumed from Lunaris memory.
    SessionResumed {
        /// Session identifier that was resumed.
        session_id: String,
        /// Number of messages restored from memory.
        message_count: u32,
    },

    /// A session title was auto-generated (CHAT-14).
    SessionTitled {
        /// Session identifier.
        session_id: String,
        /// The auto-generated title.
        title: String,
    },

    /// Rate limit detected, retrying after a delay (MDL-09).
    ///
    /// Forwarded from [`ResilientModelWrapper`]'s resilience event channel.
    /// Frontend renders a countdown banner.
    RateLimited {
        /// Milliseconds until the next retry attempt.
        retry_after_ms: u64,
    },

    /// Circuit breaker state change for a provider (MDL-10).
    ///
    /// Forwarded from [`ResilientModelWrapper`]'s resilience event channel.
    /// Frontend renders a pill showing fallback info and probe countdown.
    CircuitState {
        /// Provider name whose circuit changed state.
        provider: String,
        /// Current circuit state: `"open"`, `"half_open"`, `"recovered"`, `"exhausted"`.
        state: String,
        /// Fallback provider name (if falling back).
        fallback: Option<String>,
        /// Milliseconds until the next probe attempt (when state is `"open"`).
        probe_in_ms: Option<u64>,
    },

    /// An error occurred in the backend.
    Error {
        /// Human-readable error message.
        message: String,
        /// Machine-readable error code for programmatic handling.
        code: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Verifies the serde round-trip for every StudioEvent variant.
    /// This is the canonical round-trip test referenced in the plan.
    #[test]
    fn test_studio_event_serde_round_trip_all_variants() {
        let variants = vec![
            StudioEvent::TokenChunk {
                text: "hi".into(),
                index: 0,
            },
            StudioEvent::AssistantMessage {
                message_id: "m1".into(),
                content: "hello".into(),
                model: "claude-4-sonnet".into(),
            },
            StudioEvent::ToolDispatch {
                call_id: "tc1".into(),
                tool_name: "Read".into(),
                input_preview: "{}".into(),
            },
            StudioEvent::ToolResult {
                call_id: "tc1".into(),
                success: true,
                summary: "ok".into(),
            },
            StudioEvent::ArtifactCreated {
                artifact_id: "a1".into(),
                kind: "code".into(),
                title: "test.rs".into(),
                version_id: "v1".into(),
            },
            StudioEvent::ArtifactUpdated {
                artifact_id: "a1".into(),
                version_id: "v2".into(),
            },
            StudioEvent::PhaseStart {
                phase: "plan".into(),
            },
            StudioEvent::PhaseComplete {
                phase: "verify".into(),
                success: true,
            },
            StudioEvent::Recalled {
                hits: 3,
                budget_used: 500,
            },
            StudioEvent::ApprovalRequest {
                request_id: "r1".into(),
                tool_name: "Write".into(),
                tier: "default".into(),
                description: "Write to file".into(),
            },
            StudioEvent::CostUpdate {
                input_tokens: 100,
                output_tokens: 50,
                cost_usd: 0.002,
                steps: 1,
            },
            StudioEvent::SessionResumed {
                session_id: "s1".into(),
                message_count: 5,
            },
            StudioEvent::Error {
                message: "oops".into(),
                code: "internal".into(),
            },
            StudioEvent::SessionTitled {
                session_id: "s2".into(),
                title: "Auto-generated title".into(),
            },
            StudioEvent::RateLimited {
                retry_after_ms: 2000,
            },
            StudioEvent::CircuitState {
                provider: "anthropic".into(),
                state: "open".into(),
                fallback: Some("openai".into()),
                probe_in_ms: Some(30000),
            },
            StudioEvent::MemoryRecalled {
                hits: vec![CitationHitResponse {
                    source_title: "pricing".into(),
                    snippet: "prefers monthly".into(),
                    hlc_timestamp: 1714000000000,
                    relevance_score: 0.85,
                }],
            },
            StudioEvent::MemoryWritten {
                summary: "Prefers dark mode".into(),
                entry_id: "mem1".into(),
            },
        ];

        assert_eq!(variants.len(), 18, "must cover all 18 StudioEvent variants");

        for variant in &variants {
            let json = serde_json::to_string(variant).expect("serialize StudioEvent variant");
            let round_trip: StudioEvent =
                serde_json::from_str(&json).expect("deserialize StudioEvent variant");
            let json2 = serde_json::to_string(&round_trip).expect("re-serialize StudioEvent");
            assert_eq!(json, json2, "Round-trip failed for: {json}");
        }
    }

    #[test]
    fn test_memory_recalled_wire_format() {
        let ev = StudioEvent::MemoryRecalled { hits: vec![] };
        let json = serde_json::to_string(&ev).expect("serialize");
        assert!(
            json.contains("\"type\":\"memory_recalled\""),
            "wrong tag: {json}"
        );
    }

    #[test]
    fn test_memory_written_wire_format() {
        let ev = StudioEvent::MemoryWritten {
            summary: "test".into(),
            entry_id: "e1".into(),
        };
        let json = serde_json::to_string(&ev).expect("serialize");
        assert!(
            json.contains("\"type\":\"memory_written\""),
            "wrong tag: {json}"
        );
    }

    #[test]
    fn test_citation_hit_response_round_trip() {
        let hit = CitationHitResponse {
            source_title: "pricing".into(),
            snippet: "prefers monthly".into(),
            hlc_timestamp: 1714000000000,
            relevance_score: 0.85,
        };
        let json = serde_json::to_string(&hit).expect("serialize CitationHitResponse");
        let round_trip: CitationHitResponse =
            serde_json::from_str(&json).expect("deserialize CitationHitResponse");
        assert_eq!(round_trip.source_title, "pricing");
        assert_eq!(round_trip.snippet, "prefers monthly");
        assert_eq!(round_trip.hlc_timestamp, 1714000000000);
        assert!(
            (round_trip.relevance_score - 0.85).abs() < f64::EPSILON,
            "relevance_score mismatch"
        );
    }

    #[test]
    fn test_studio_event_wire_format_has_type_tag() {
        let ev = StudioEvent::TokenChunk {
            text: "hello".into(),
            index: 1,
        };
        let json = serde_json::to_string(&ev).expect("serialize");
        assert!(
            json.contains("\"type\":\"token_chunk\""),
            "expected snake_case type tag: {json}"
        );
    }

    #[test]
    fn test_studio_event_error_wire_format() {
        let ev = StudioEvent::Error {
            message: "timeout".into(),
            code: "session_error".into(),
        };
        let json = serde_json::to_string(&ev).expect("serialize");
        assert!(json.contains("\"type\":\"error\""), "wrong tag: {json}");
        assert!(json.contains("timeout"), "missing message: {json}");
    }
}
