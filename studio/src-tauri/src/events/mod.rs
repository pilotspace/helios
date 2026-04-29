//! Studio event types for Tauri IPC streaming.
//!
//! [`StudioEvent`] is the frontend-shaped projection of
//! [`helios_core::AgentEvent`]. It carries only what the React UI
//! needs — no internal engine state (compaction LSNs, HLC stamps,
//! hook outcomes) leaks to the WebView.
//!
//! # Bridge
//!
//! [`bridge::to_studio_events`] translates from `AgentEvent` to
//! `Vec<StudioEvent>`. Some engine events expand to multiple studio
//! events (e.g., `ToolCall { name: "Task" }` produces both
//! `ToolDispatch` and `SubagentSpawned`). An empty vec means the
//! event is intentionally not forwarded to the frontend.
//!
//! [`bridge::to_studio_event`] is the legacy single-event API
//! returning `Option<StudioEvent>` — prefer `to_studio_events`.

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
#[derive(Clone, Debug, Serialize, Deserialize, Type, tauri_specta::Event)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum StudioEvent {
    /// Streaming text token chunk from the model.
    TokenChunk {
        /// The text content of this chunk.
        text: String,
        /// Index of the content block this chunk belongs to.
        index: u32,
    },

    /// Coalesced batch of token chunks from the [`ChunkCoalescer`] (T13).
    ///
    /// The coalescer accumulates [`TokenChunk`] events within a 16 ms window
    /// and flushes them as a single `TokenBatch`, achieving ≥ 40 fps
    /// without a per-chunk IPC round-trip. Content is the concatenation of
    /// all chunks in the window, in emission order.
    ///
    /// [`ChunkCoalescer`]: crate::events::bridge::ChunkCoalescer
    TokenBatch {
        /// Concatenated text of all chunks in the 16 ms window.
        content: String,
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
        /// Brief recap of the conversation for quick context recovery.
        recap: Option<String>,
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

    /// A subagent (Task tool) was spawned by the agent.
    ///
    /// Synthesised in the bridge from `ToolDispatch` when `tool_name == "Task"`.
    /// Frontend renders this as a coloured pill inline in the chat transcript.
    SubagentSpawned {
        /// Unique identifier for this subagent instance (matches the tool call ID).
        subagent_id: String,
        /// Subagent name (e.g., `"@researcher"`). Parsed from the Task tool input;
        /// falls back to `"subagent"` if the input cannot be parsed.
        name: String,
        /// First ~200 characters of the subagent prompt (truncated for T-10-01
        /// threat mitigation -- never expose full subagent prompt to frontend wire).
        prompt_preview: String,
        /// Colour index `0..5` for pill rendering, assigned via a cycling counter.
        hue_index: u32,
    },

    /// A per-turn checkpoint was created after an assistant turn completed.
    ///
    /// Stored as in-memory snapshots (real Lunaris Episodes deferred to future
    /// milestone). Frontend uses these for the Cmd+Shift+Z rewind menu.
    CheckpointCreated {
        /// UUID for this checkpoint.
        checkpoint_id: String,
        /// Sequential turn number in the conversation.
        turn_index: u32,
        /// Message IDs included up to this checkpoint.
        message_ids: Vec<String>,
        /// Current artifact version IDs at this checkpoint.
        artifact_version_ids: Vec<String>,
        /// Unix timestamp in milliseconds when this checkpoint was created.
        created_at: i64,
    },

    /// Spend cap warning -- emitted when session cost approaches or exceeds the
    /// configured spend cap.
    ///
    /// Frontend renders a toast at 80 % and a blocking dialog at 100 %.
    /// Enforcement happens in the backend cost tracker; this event is
    /// display-only (T-10-02 accepted risk).
    SpendCapWarning {
        /// Current accumulated cost in USD for this session.
        current_cost_usd: f64,
        /// Configured spend cap in USD.
        cap_usd: f64,
        /// Percentage of cap consumed (`current / cap * 100`), e.g. `80.0`, `100.0`.
        percentage: f64,
    },

    /// An MCP server's connection state changed.
    ///
    /// Emitted by `McpManager` when a server transitions between
    /// [`crate::services::mcp::ConnectionState`] values. Frontend renders
    /// per-server status badges in the MCP settings panel (Phase 11).
    McpServerStatusChanged {
        /// Payload carrying server name, new state, and optional error context.
        data: crate::services::mcp::types::McpServerStatusPayload,
    },

    /// Provider configuration changed (e.g., env-var auto-detection completed).
    ///
    /// Emitted after startup env-var detection adds providers. Frontend should
    /// refetch `list_providers` to get the updated provider list.
    ProvidersChanged,

    /// A skill was activated for the current agent turn (Phase 16).
    ///
    /// Emitted by the skill dispatcher when a `SkillManifest` is matched and
    /// its system-prompt prefix is injected into the Plan phase. The frontend
    /// renders a [`SkillChip`] badge below the last assistant bubble.
    ///
    /// Cleared on the next `PhaseStart { phase: "plan" }` event so the chip
    /// disappears when a new turn begins.
    SkillActivated {
        /// The skill name from `SkillManifest.name` (e.g., `"code-reviewer"`).
        skill_name: String,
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
            StudioEvent::TokenBatch {
                content: "hello world".into(),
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
                recap: Some("3 messages sent".into()),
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
            StudioEvent::SubagentSpawned {
                subagent_id: "sa1".into(),
                name: "@researcher".into(),
                prompt_preview: "Research Rust async patterns".into(),
                hue_index: 0,
            },
            StudioEvent::CheckpointCreated {
                checkpoint_id: "cp1".into(),
                turn_index: 3,
                message_ids: vec!["m1".into(), "m2".into()],
                artifact_version_ids: vec!["v1".into()],
                created_at: 1714000000000,
            },
            StudioEvent::SpendCapWarning {
                current_cost_usd: 4.0,
                cap_usd: 5.0,
                percentage: 80.0,
            },
            StudioEvent::McpServerStatusChanged {
                data: crate::services::mcp::types::McpServerStatusPayload {
                    server_name: "github".into(),
                    state: crate::services::mcp::types::ConnectionState::Connected,
                    error_message: None,
                },
            },
            StudioEvent::ProvidersChanged,
            StudioEvent::SkillActivated {
                skill_name: "code-reviewer".into(),
            },
        ];

        assert_eq!(variants.len(), 25, "must cover all 25 StudioEvent variants");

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

    #[test]
    fn test_subagent_spawned_wire_format() {
        let ev = StudioEvent::SubagentSpawned {
            subagent_id: "sa1".into(),
            name: "@researcher".into(),
            prompt_preview: "Research patterns".into(),
            hue_index: 2,
        };
        let json = serde_json::to_string(&ev).expect("serialize");
        assert!(
            json.contains("\"type\":\"subagent_spawned\""),
            "wrong tag: {json}"
        );
        assert!(json.contains("@researcher"), "missing name: {json}");
        assert!(
            json.contains("\"hue_index\":2"),
            "missing hue_index: {json}"
        );

        // Round-trip
        let round_trip: StudioEvent =
            serde_json::from_str(&json).expect("deserialize SubagentSpawned");
        let json2 = serde_json::to_string(&round_trip).expect("re-serialize");
        assert_eq!(json, json2);
    }

    #[test]
    fn test_checkpoint_created_wire_format() {
        let ev = StudioEvent::CheckpointCreated {
            checkpoint_id: "cp1".into(),
            turn_index: 5,
            message_ids: vec!["m1".into(), "m2".into()],
            artifact_version_ids: vec!["v1".into()],
            created_at: 1714000000000,
        };
        let json = serde_json::to_string(&ev).expect("serialize");
        assert!(
            json.contains("\"type\":\"checkpoint_created\""),
            "wrong tag: {json}"
        );
        assert!(
            json.contains("\"turn_index\":5"),
            "missing turn_index: {json}"
        );
        assert!(json.contains("\"m1\""), "missing message_id: {json}");

        // Round-trip
        let round_trip: StudioEvent =
            serde_json::from_str(&json).expect("deserialize CheckpointCreated");
        let json2 = serde_json::to_string(&round_trip).expect("re-serialize");
        assert_eq!(json, json2);
    }

    #[test]
    fn test_spend_cap_warning_wire_format() {
        let ev = StudioEvent::SpendCapWarning {
            current_cost_usd: 4.0,
            cap_usd: 5.0,
            percentage: 80.0,
        };
        let json = serde_json::to_string(&ev).expect("serialize");
        assert!(
            json.contains("\"type\":\"spend_cap_warning\""),
            "wrong tag: {json}"
        );
        assert!(
            json.contains("\"percentage\":80.0"),
            "missing percentage: {json}"
        );

        // Round-trip
        let round_trip: StudioEvent =
            serde_json::from_str(&json).expect("deserialize SpendCapWarning");
        let json2 = serde_json::to_string(&round_trip).expect("re-serialize");
        assert_eq!(json, json2);
    }

    /// Regression guard: CostUpdate still round-trips unchanged after adding new variants.
    #[test]
    fn test_cost_update_regression_round_trip() {
        let ev = StudioEvent::CostUpdate {
            input_tokens: 500,
            output_tokens: 200,
            cost_usd: 0.015,
            steps: 3,
        };
        let json = serde_json::to_string(&ev).expect("serialize");
        assert!(
            json.contains("\"type\":\"cost_update\""),
            "wrong tag: {json}"
        );
        let round_trip: StudioEvent = serde_json::from_str(&json).expect("deserialize CostUpdate");
        let json2 = serde_json::to_string(&round_trip).expect("re-serialize");
        assert_eq!(json, json2);
    }

    #[test]
    fn test_mcp_server_status_changed_wire_format() {
        let ev = StudioEvent::McpServerStatusChanged {
            data: crate::services::mcp::types::McpServerStatusPayload {
                server_name: "github".into(),
                state: crate::services::mcp::types::ConnectionState::Connected,
                error_message: None,
            },
        };
        let json = serde_json::to_string(&ev).expect("serialize McpServerStatusChanged");
        // Must use snake_case tag per StudioEvent convention (not PascalCase).
        assert!(
            json.contains("\"type\":\"mcp_server_status_changed\""),
            "expected snake_case type tag: {json}"
        );
        assert!(json.contains("\"github\""), "missing server_name: {json}");
        assert!(json.contains("\"connected\""), "missing state: {json}");

        // Round-trip
        let round_trip: StudioEvent =
            serde_json::from_str(&json).expect("deserialize McpServerStatusChanged");
        let json2 = serde_json::to_string(&round_trip).expect("re-serialize");
        assert_eq!(json, json2);
    }
}
