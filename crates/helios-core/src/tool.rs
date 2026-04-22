//! Tool-call data shapes. The `Tool` trait itself arrives in Plan 01-04.
//!
//! This module ships only the value types needed by event / hook envelopes
//! and by Plan 04's trait signatures:
//! - [`ToolCall`] / [`ToolResult`] — request/response pair.
//! - [`ToolEvent`] — streaming events emitted during tool execution.
//! - [`ToolSchema`] — JSON Schema advertisement shown to the model.
//! - [`SessionSnapshot`] — plain-old-data view of `Session<S>` fields that
//!   policies + tools need without pulling the typestate generic.
//! - [`ToolCtx`] — placeholder context threaded into `Tool::run` and
//!   `Verifier::verify`; Phase 5 extends it with sandbox / scratchpad handles.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use crate::id::{SessionId, ToolCallId};
use crate::permission::PermissionMode;

/// Request side of a tool invocation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToolCall {
    /// Call identifier (matches the `tool_use` block id in the model stream).
    pub id: ToolCallId,
    /// Tool name (must be registered in the `Dispatcher`).
    pub name: String,
    /// Free-form JSON input; schema-validated before dispatch.
    pub input: serde_json::Value,
}

/// Terminal result of a tool invocation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToolResult {
    /// Identifier of the originating [`ToolCall`].
    pub call_id: ToolCallId,
    /// `true` when the tool reported an error (result still flows to the
    /// model; the provider displays it as a `tool_result` with `is_error`).
    pub is_error: bool,
    /// Free-form JSON output.
    pub output: serde_json::Value,
}

/// Streaming event emitted during tool execution. Dispatched to the
/// `EventSink` so the TUI / SDK can show progress.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ToolEvent {
    /// Tool dispatch started.
    Started {
        /// Originating call id.
        call_id: ToolCallId,
    },
    /// Tool reported arbitrary progress (human-readable message).
    Progress {
        /// Originating call id.
        call_id: ToolCallId,
        /// Progress message.
        message: String,
    },
    /// Tool emitted a chunk of stdout / stderr.
    Output {
        /// Originating call id.
        call_id: ToolCallId,
        /// Chunk text.
        chunk: String,
        /// Which stream produced the chunk.
        stream: OutputStream,
    },
    /// Tool completed.
    Finished {
        /// Originating call id.
        call_id: ToolCallId,
        /// Final result.
        result: ToolResult,
    },
}

/// Stream identifier for [`ToolEvent::Output`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OutputStream {
    /// Standard output.
    Stdout,
    /// Standard error.
    Stderr,
}

/// JSON-Schema-carrying tool advertisement. The `Model` receives these inside
/// [`crate::model::ModelRequest::tools`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToolSchema {
    /// Tool name (unique per Dispatcher).
    pub name: String,
    /// Human description.
    pub description: String,
    /// JSON Schema (draft-07) for the tool's input.
    pub input_schema: serde_json::Value,
}

/// Plain-old-data snapshot of `Session<S>` fields that policies / tools need
/// without depending on the generic typestate. Plan 04's `Policy::evaluate`
/// consumes this.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionSnapshot {
    /// Session id.
    pub id: SessionId,
    /// Current working directory.
    pub cwd: PathBuf,
    /// Active permission mode.
    pub permission_mode: PermissionMode,
    /// Subagent depth (0 = root).
    pub depth: u8,
}

/// Context threaded into `Tool::run` / `Dispatcher::dispatch` /
/// `Verifier::verify`. Concrete construction lives in `helios-engine` (Phase
/// 5); Phase 1 ships the SHAPE only so Plan 04's trait signatures compile.
///
/// Phase 5 will extend this with `Arc<dyn Sandbox>`, scratchpad handles, and
/// event-sink channels.
#[derive(Clone, Debug)]
pub struct ToolCtx {
    /// Session-level context the tool needs for permission / path decisions.
    pub session: SessionSnapshot,
    /// Cancellation token — tools MUST observe `cancelled()` cooperatively.
    pub cancel: CancellationToken,
}

#[cfg(test)]
mod tests {
    use super::{OutputStream, ToolCall, ToolEvent, ToolResult};
    use crate::id::ToolCallId;

    #[test]
    fn test_tool_call_carries_id_and_input() {
        let call = ToolCall {
            id: ToolCallId::new(),
            name: "Bash".into(),
            input: serde_json::json!({ "cmd": "echo hi" }),
        };
        assert_eq!(call.name, "Bash");
        assert_eq!(call.input["cmd"], "echo hi");
    }

    #[test]
    fn test_tool_event_serde_roundtrip_output() {
        let ev = ToolEvent::Output {
            call_id: ToolCallId::new(),
            chunk: "line".into(),
            stream: OutputStream::Stdout,
        };
        let j = serde_json::to_string(&ev).expect("serialize ToolEvent");
        let back: ToolEvent = serde_json::from_str(&j).expect("deserialize ToolEvent");
        assert_eq!(ev, back);
        assert!(j.contains("\"type\":\"output\""));
        assert!(j.contains("\"stream\":\"stdout\""));
    }

    #[test]
    fn test_tool_result_error_flag_serde() {
        let r = ToolResult {
            call_id: ToolCallId::new(),
            is_error: true,
            output: serde_json::json!({ "stderr": "boom" }),
        };
        let j = serde_json::to_string(&r).expect("serialize ToolResult");
        assert!(j.contains("\"is_error\":true"));
    }
}
