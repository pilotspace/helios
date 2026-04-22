//! Shared test scaffolding for `registry::tests` and `dispatcher::tests`.
//!
//! Kept at crate-level as `pub(crate)` + `#[cfg(test)]` so both sibling
//! modules consume the same `StubTool` without re-declaring it. Keeping the
//! stub shape in one place keeps test invariants (especially the call-id
//! capture in [`ReadStubTool`]) from drifting across tests.

#![cfg(test)]

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use futures::stream::{self, BoxStream};
use helios_core::error::HeliosResult;
use helios_core::id::{SessionId, ToolCallId};
use helios_core::permission::PermissionMode;
use helios_core::tool::{OutputStream, SessionSnapshot, ToolCall, ToolCtx, ToolEvent, ToolSchema};
use helios_core::traits::{CancellationToken, Tool};
use serde_json::{Value, json};

/// Minimal `Tool` impl used by registry precedence tests. `run` panics (unused
/// in registry tests); `schema()` returns a stable string so tests can
/// assert dedup/resolve precedence via `description`.
pub(crate) struct StubTool {
    name: String,
    description: String,
}

impl StubTool {
    pub(crate) fn new(name: &str, description: &str) -> Self {
        Self {
            name: name.into(),
            description: description.into(),
        }
    }
}

#[async_trait]
impl Tool for StubTool {
    fn name(&self) -> &str {
        &self.name
    }

    fn schema(&self) -> ToolSchema {
        ToolSchema {
            name: self.name.clone(),
            description: self.description.clone(),
            input_schema: json!({"type": "object"}),
        }
    }

    async fn run(
        &self,
        _input: Value,
        _ctx: ToolCtx,
    ) -> HeliosResult<BoxStream<'static, ToolEvent>> {
        unimplemented!("StubTool::run not used in registry tests")
    }
}

/// `ReadStubTool` captures the incoming `ctx.call_id` and a run counter. Used
/// by dispatcher tests to assert (1) the validation gate skips the body on
/// bad input (`run_count` stays at 0), (2) valid input reaches the body, and
/// (3) R-03 — the dispatcher tagged `ctx.call_id` before calling `run`.
///
/// Registered as name `"Read"` so the dispatcher's schema router picks
/// `schema::schema_read()` for validation.
pub(crate) struct ReadStubTool {
    pub(crate) run_count: AtomicUsize,
    pub(crate) last_call_id: Mutex<Option<ToolCallId>>,
}

impl Default for ReadStubTool {
    fn default() -> Self {
        Self {
            run_count: AtomicUsize::new(0),
            last_call_id: Mutex::new(None),
        }
    }
}

impl ReadStubTool {
    pub(crate) fn run_count(&self) -> usize {
        self.run_count.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl Tool for ReadStubTool {
    // Trait signature returns `&str` bound to `&self`; clippy's
    // unnecessary_literal_bound lint suggests `&'static str`, but we cannot
    // vary from the Tool trait shape.
    #[allow(clippy::unnecessary_literal_bound)]
    fn name(&self) -> &str {
        "Read"
    }

    fn schema(&self) -> ToolSchema {
        ToolSchema {
            name: "Read".into(),
            description: "read-stub".into(),
            input_schema: json!({"type": "object"}),
        }
    }

    async fn run(
        &self,
        _input: Value,
        ctx: ToolCtx,
    ) -> HeliosResult<BoxStream<'static, ToolEvent>> {
        self.run_count.fetch_add(1, Ordering::SeqCst);
        let call_id = ctx
            .call_id
            .expect("dispatcher must set ctx.call_id before run (R-03)");
        // `ToolCallId` is `Copy`, no clone required.
        {
            let mut g = self.last_call_id.lock().expect("mutex not poisoned");
            *g = Some(call_id);
        }
        // Emit a single Output event so tests can observe the body fired.
        let events = vec![ToolEvent::Output {
            call_id,
            chunk: "read-stub-output".into(),
            stream: OutputStream::Stdout,
        }];
        Ok(Box::pin(stream::iter(events)))
    }
}

/// Build a `ToolCtx` suitable for dispatcher unit tests.
pub(crate) fn make_ctx() -> ToolCtx {
    let session = SessionSnapshot {
        id: SessionId::new(),
        cwd: "/tmp/helios-test".into(),
        permission_mode: PermissionMode::Default,
        depth: 0,
    };
    ToolCtx::for_test(session, CancellationToken::new())
}

/// Build a `ToolCall` with a fresh `ToolCallId`.
pub(crate) fn make_tool_call(name: &str, input: Value) -> ToolCall {
    ToolCall {
        id: ToolCallId::new(),
        name: name.into(),
        input,
    }
}

/// Drain a `BoxStream<ToolEvent>` into a `Vec`.
pub(crate) async fn drain(mut stream: BoxStream<'static, ToolEvent>) -> Vec<ToolEvent> {
    use futures::StreamExt;
    let mut out = Vec::new();
    while let Some(ev) = stream.next().await {
        out.push(ev);
    }
    out
}
