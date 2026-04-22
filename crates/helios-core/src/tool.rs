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
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use crate::id::{SessionId, ToolCallId};
use crate::permission::PermissionMode;
use crate::traits::{EventSink, Sandbox, ScratchpadPort};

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
/// `Verifier::verify`.
///
/// Phase 5 engine constructs the fully-populated variant via
/// `AgentContext::build_tool_ctx`; Phase 4 unit tests use
/// [`ToolCtx::for_test`] which defaults the trait-object fields to `None`.
///
/// Contract: tools that require `scratchpad` or `sandbox` MUST fail early
/// with `ToolError::MemoryError` / `ToolError::SandboxRequired` respectively
/// when the corresponding field is `None` — never unwrap.
///
/// `Debug` is implemented manually (not `derive`d): the trait-object fields
/// (`Arc<dyn ScratchpadPort>`, `Arc<dyn Sandbox>`, `Arc<dyn EventSink>`)
/// have no `Debug` supertrait, so the derive would fail. The manual impl
/// also prints stable placeholders (`"Arc<dyn ScratchpadPort>"`) rather than
/// the underlying state — see 04-00 threat register T-04-00-02 for the
/// information-disclosure rationale.
#[derive(Clone)]
pub struct ToolCtx {
    /// Session-level context the tool needs for permission / path decisions.
    pub session: SessionSnapshot,
    /// Cancellation token — tools MUST observe `cancelled()` cooperatively.
    pub cancel: CancellationToken,
    /// Resolved cwd hoisted for ergonomics — equals `session.cwd`. The path
    /// resolver (`helios_tools::path::resolve_under`) keys on this.
    pub cwd: PathBuf,
    /// Memory-first scratchpad handle (`None` in unit tests; populated by
    /// Phase 5).
    pub scratchpad: Option<Arc<dyn ScratchpadPort>>,
    /// Sandbox handle for `Bash` + `TestRunnerVerifier` (`None` in unit
    /// tests; populated by Phase 5).
    pub sandbox: Option<Arc<dyn Sandbox>>,
    /// Event sink for progress re-emission (`None` in unit tests).
    pub sink: Option<Arc<dyn EventSink>>,
    /// Originating `ToolCall.id` set by `ToolDispatcher::dispatch` before
    /// invoking `Tool::run`. Tool bodies emit
    /// `ToolEvent::Started/Finished/Output/Progress` tagged with this id so
    /// consumers (TUI, audit log) can correlate events to the originating
    /// call. `None` only in test paths; production dispatch always sets
    /// `Some(_)` per R-03 (CONTEXT Revisions).
    pub call_id: Option<ToolCallId>,
}

impl ToolCtx {
    /// Test constructor — sets trait-object fields to `None`. Production
    /// construction happens in `helios-engine::AgentContext::build_tool_ctx`.
    #[must_use]
    pub fn for_test(session: SessionSnapshot, cancel: CancellationToken) -> Self {
        let cwd = session.cwd.clone();
        Self {
            session,
            cancel,
            cwd,
            scratchpad: None,
            sandbox: None,
            sink: None,
            call_id: None,
        }
    }

    /// True only when both `scratchpad` and `sandbox` are wired. Phase 5's
    /// `Bash` tool uses this to assert production-mode execution cleanly.
    #[must_use]
    pub fn is_production(&self) -> bool {
        self.scratchpad.is_some() && self.sandbox.is_some()
    }
}

impl std::fmt::Debug for ToolCtx {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ToolCtx")
            .field("session", &self.session)
            .field("cancel", &self.cancel)
            .field("cwd", &self.cwd)
            .field(
                "scratchpad",
                &self.scratchpad.as_ref().map(|_| "Arc<dyn ScratchpadPort>"),
            )
            .field(
                "sandbox",
                &self.sandbox.as_ref().map(|_| "Arc<dyn Sandbox>"),
            )
            .field("sink", &self.sink.as_ref().map(|_| "Arc<dyn EventSink>"))
            .field("call_id", &self.call_id)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;

    use async_trait::async_trait;

    use super::{OutputStream, SessionSnapshot, ToolCall, ToolCtx, ToolEvent, ToolResult};
    use crate::error::HeliosResult;
    use crate::id::{SessionId, ToolCallId};
    use crate::memory::{Lsn, ScratchpadHit};
    use crate::permission::PermissionMode;
    use crate::traits::{CancellationToken, ScratchpadPort};

    fn test_session() -> SessionSnapshot {
        SessionSnapshot {
            id: SessionId::new(),
            cwd: PathBuf::from("/tmp/helios-test"),
            permission_mode: PermissionMode::Default,
            depth: 0,
        }
    }

    struct StubScratchpad;

    #[async_trait]
    impl ScratchpadPort for StubScratchpad {
        async fn read(&self, _path: &str) -> HeliosResult<Option<String>> {
            Ok(None)
        }
        async fn write(&self, _path: &str, _content: &str) -> HeliosResult<Lsn> {
            Ok(Lsn::default())
        }
        async fn edit(
            &self,
            _path: &str,
            _old: &str,
            _new: &str,
            _replace_all: bool,
        ) -> HeliosResult<Lsn> {
            Ok(Lsn::default())
        }
        async fn grep(&self, _pattern: &str, _k: usize) -> HeliosResult<Vec<ScratchpadHit>> {
            Ok(vec![])
        }
        async fn ls(&self, _prefix: Option<&str>) -> HeliosResult<Vec<String>> {
            Ok(vec![])
        }
    }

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

    #[test]
    fn test_toolctx_for_test_defaults_none() {
        let ctx = ToolCtx::for_test(test_session(), CancellationToken::new());
        assert!(ctx.scratchpad.is_none());
        assert!(ctx.sandbox.is_none());
        assert!(ctx.sink.is_none());
        assert!(ctx.call_id.is_none());
        assert!(!ctx.is_production());
    }

    #[test]
    fn test_toolctx_cwd_matches_session_cwd() {
        let session = test_session();
        let expected = session.cwd.clone();
        let ctx = ToolCtx::for_test(session, CancellationToken::new());
        assert_eq!(ctx.cwd, expected);
    }

    #[test]
    fn test_toolctx_clone_compiles_with_arc_dyn_fields() {
        let mut ctx = ToolCtx::for_test(test_session(), CancellationToken::new());
        ctx.scratchpad = Some(Arc::new(StubScratchpad) as Arc<dyn ScratchpadPort>);
        let cloned = ctx.clone();
        // Refcount is >=2: both ctx and cloned reference the same Arc.
        assert!(cloned.scratchpad.is_some());
        assert!(ctx.scratchpad.is_some());
    }

    #[test]
    fn test_toolctx_debug_redacts_arc_dyn() {
        let mut ctx = ToolCtx::for_test(test_session(), CancellationToken::new());
        ctx.scratchpad = Some(Arc::new(StubScratchpad) as Arc<dyn ScratchpadPort>);
        let out = format!("{ctx:?}");
        assert!(
            out.contains("scratchpad: Some"),
            "missing scratchpad marker: {out}"
        );
        assert!(
            out.contains("Arc<dyn ScratchpadPort>"),
            "missing Arc placeholder: {out}"
        );
        assert!(
            out.contains("sandbox: None"),
            "missing sandbox: None: {out}"
        );
        assert!(out.contains("sink: None"), "missing sink: None: {out}");
    }

    #[test]
    fn test_toolctx_is_production_requires_scratchpad_and_sandbox() {
        let ctx = ToolCtx::for_test(test_session(), CancellationToken::new());
        assert!(!ctx.is_production());

        let mut only_scratchpad = ctx.clone();
        only_scratchpad.scratchpad = Some(Arc::new(StubScratchpad) as Arc<dyn ScratchpadPort>);
        assert!(
            !only_scratchpad.is_production(),
            "scratchpad-only must NOT be production"
        );

        // Note: we cannot construct an `Arc<dyn Sandbox>` from a trait-less
        // concrete stub here without also introducing a Sandbox test impl;
        // the asymmetric-None leg is already covered above. Full
        // both-Some coverage lands when Phase 5 wires AgentContext.
    }
}
