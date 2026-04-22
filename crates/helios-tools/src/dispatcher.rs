//! `ToolDispatcher` — schema-validation gate + delegates to `Tool::run`.
//!
//! Per CONTEXT §D-03: schema validation is centralized at the dispatcher so
//! tool bodies stay focused on behavior. Per CONTEXT §specifics (around line
//! 340) + PATTERNS §S3, validation failure and unknown-tool both emit a
//! synthetic `ToolEvent::Started` → `ToolEvent::Finished(is_error=true)`
//! lifecycle so downstream event consumers (TUI, audit log, `EventSink`) see
//! a complete lifecycle even on bad input.
//!
//! Per R-03: the dispatcher is the single write site for `ctx.call_id` so
//! tool bodies emit `ToolEvent::{Started,Finished,Output,Progress}` tagged
//! with the originating `ToolCall.id`.

use std::sync::Arc;

use async_trait::async_trait;
use futures::stream::{self, BoxStream};
use helios_core::error::{HeliosError, HeliosResult, ToolError};
use helios_core::tool::{ToolCall, ToolCtx, ToolEvent, ToolResult, ToolSchema};
use helios_core::traits::Dispatcher;
use serde_json::{Value, json};

use crate::registry::ToolRegistry;
use crate::schema;

/// Dispatcher over a [`ToolRegistry`]. Constructor-injected `Arc<ToolRegistry>`
/// so Phase 5 can share one registry across `dispatch_parallel` fanouts
/// without cloning the underlying `HashMap`s.
pub struct ToolDispatcher {
    registry: Arc<ToolRegistry>,
}

impl ToolDispatcher {
    /// Construct a dispatcher over the given registry.
    #[must_use]
    pub fn new(registry: Arc<ToolRegistry>) -> Self {
        Self { registry }
    }

    /// Expose the wrapped registry (used by Phase 5 engine + tests).
    #[must_use]
    pub fn registry(&self) -> &Arc<ToolRegistry> {
        &self.registry
    }
}

/// Validate `input` against the known builtin schemas. Unknown tool names
/// return `Ok(())` — user / sdk tools self-validate if they need to. Per
/// CONTEXT §D-03 the dispatcher gate is the SINGLE validation point; tests
/// or custom dispatchers calling `Tool::run` directly are the caller's
/// responsibility to validate.
fn validate_input(name: &str, input: &Value) -> HeliosResult<()> {
    match name {
        "Read" => schema::validate(schema::schema_read(), input),
        "Write" => schema::validate(schema::schema_write(), input),
        "Edit" => schema::validate(schema::schema_edit(), input),
        "Grep" => schema::validate(schema::schema_grep(), input),
        "Bash" => schema::validate(schema::schema_bash(), input),
        _ => Ok(()),
    }
}

/// Construct a synthetic `Started` → `Finished(is_error=true)` stream for a
/// dispatch that never reached the tool body (schema invalid / unknown tool).
fn synthetic_error_stream(
    call_id: helios_core::id::ToolCallId,
    error: &'static str,
    detail: &str,
) -> BoxStream<'static, ToolEvent> {
    // `ToolCallId` is `Copy` — free to duplicate into each event.
    let events = vec![
        ToolEvent::Started { call_id },
        ToolEvent::Finished {
            call_id,
            result: ToolResult {
                call_id,
                is_error: true,
                output: json!({ "error": error, "detail": detail }),
            },
        },
    ];
    Box::pin(stream::iter(events))
}

#[async_trait]
impl Dispatcher for ToolDispatcher {
    async fn dispatch(
        &self,
        call: ToolCall,
        ctx: ToolCtx,
    ) -> HeliosResult<BoxStream<'static, ToolEvent>> {
        // 1. Resolve the tool. Unknown → synthetic lifecycle so consumers
        //    still see Started → Finished(error).
        let Some(tool) = self.registry.resolve(&call.name) else {
            let detail = format!("tool not registered: {}", call.name);
            return Ok(synthetic_error_stream(call.id, "unknown_tool", &detail));
        };

        // 2. Validate input against the per-tool schema. SchemaInvalid →
        //    synthetic lifecycle (per CONTEXT §specifics).
        if let Err(err) = validate_input(&call.name, &call.input) {
            let detail = match err {
                HeliosError::Tool(ToolError::SchemaInvalid { detail }) => detail,
                other => other.to_string(),
            };
            return Ok(synthetic_error_stream(call.id, "schema_invalid", &detail));
        }

        // 3. Tag ctx.call_id with the originating call id per R-03. `ToolCtx`
        //    derives Clone; `dispatch` owns `ctx`, so in-place mutation is
        //    sufficient and avoids a second clone. `ToolCallId` is Copy.
        let mut ctx = ctx;
        ctx.call_id = Some(call.id);

        // 4. Delegate to the tool body. Per CONTEXT §D-03 the tool is
        //    responsible for emitting its own Started / Finished events.
        tool.run(call.input, ctx).await
    }

    fn schemas(&self) -> Vec<ToolSchema> {
        self.registry.all_schemas()
    }

    fn has_tool(&self, name: &str) -> bool {
        self.registry.resolve(name).is_some()
    }

    fn is_concurrency_safe(&self, name: &str, input: &Value) -> bool {
        self.registry
            .resolve(name)
            .is_some_and(|t| t.is_concurrency_safe(input))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{
        SCHEMA_BASH_SRC, SCHEMA_EDIT_SRC, SCHEMA_GREP_SRC, SCHEMA_READ_SRC, SCHEMA_WRITE_SRC,
    };
    use crate::test_support::{ReadStubTool, StubTool, drain, make_ctx, make_tool_call};
    use std::sync::atomic::Ordering;

    #[tokio::test]
    async fn test_dispatcher_unknown_tool_emits_error() {
        let reg = Arc::new(ToolRegistry::new());
        let d = ToolDispatcher::new(reg);
        let call = make_tool_call("Nonexistent", json!({}));
        let stream = d
            .dispatch(call.clone(), make_ctx())
            .await
            .expect("dispatch ok");
        let events = drain(stream).await;

        assert_eq!(events.len(), 2, "synthetic Started + Finished lifecycle");
        assert!(matches!(events[0], ToolEvent::Started { .. }));
        let ToolEvent::Finished { ref result, .. } = events[1] else {
            panic!("expected Finished, got {:?}", events[1]);
        };
        assert!(result.is_error, "unknown_tool → is_error=true");
        assert_eq!(
            result.output.get("error").and_then(|v| v.as_str()),
            Some("unknown_tool")
        );
    }

    #[tokio::test]
    async fn test_dispatcher_validates_schema_before_tool_body() {
        // Use a ReadStubTool registered as "Read" so validate_input routes
        // through schema::schema_read. Pass an invalid payload (missing
        // required `path`). The stub MUST NOT be invoked.
        let mut reg = ToolRegistry::new();
        let stub = Arc::new(ReadStubTool::default());
        reg.register_builtin("Read", stub.clone() as Arc<dyn helios_core::traits::Tool>);
        let d = ToolDispatcher::new(Arc::new(reg));

        let call = make_tool_call("Read", json!({})); // missing required path
        let stream = d.dispatch(call, make_ctx()).await.expect("dispatch ok");
        let events = drain(stream).await;

        assert_eq!(
            stub.run_count(),
            0,
            "tool body MUST NOT be invoked on schema invalid"
        );
        assert_eq!(events.len(), 2, "synthetic Started + Finished lifecycle");
        let ToolEvent::Finished { ref result, .. } = events[1] else {
            panic!("expected Finished");
        };
        assert!(result.is_error, "schema_invalid → is_error=true");
        assert_eq!(
            result.output.get("error").and_then(|v| v.as_str()),
            Some("schema_invalid")
        );
    }

    #[tokio::test]
    async fn test_dispatcher_valid_input_delegates_to_tool() {
        let mut reg = ToolRegistry::new();
        let stub = Arc::new(ReadStubTool::default());
        reg.register_builtin("Read", stub.clone() as Arc<dyn helios_core::traits::Tool>);
        let d = ToolDispatcher::new(Arc::new(reg));

        let call = make_tool_call("Read", json!({"path": "src/main.rs"}));
        let stream = d.dispatch(call, make_ctx()).await.expect("dispatch ok");
        let events = drain(stream).await;

        assert_eq!(stub.run_count(), 1, "valid input must reach tool body");
        // ReadStubTool emits exactly one Output event for observability.
        assert!(
            events.iter().any(|e| matches!(e, ToolEvent::Output { .. })),
            "expected stub Output event, got {events:?}"
        );
    }

    #[tokio::test]
    async fn test_dispatcher_schemas_passthrough() {
        let mut reg = ToolRegistry::new();
        let t = Arc::new(StubTool::new("Custom", "custom-tool"));
        reg.register_user("Custom", t as Arc<dyn helios_core::traits::Tool>);
        let reg = Arc::new(reg);
        let d = ToolDispatcher::new(reg.clone());

        let from_dispatcher = d.schemas();
        let from_registry = reg.all_schemas();
        assert_eq!(from_dispatcher.len(), from_registry.len());
        assert_eq!(from_dispatcher.len(), 1);
        assert_eq!(from_dispatcher[0].name, "Custom");

        assert!(d.has_tool("Custom"));
        assert!(!d.has_tool("NotThere"));
    }

    /// B3 invariant: every one of the five builtin schema sources is a valid
    /// draft-07 document AND round-trips through `schema::validate` cleanly
    /// for a minimal happy-path example; an invalid example produces
    /// `HeliosError::Tool(ToolError::SchemaInvalid { .. })`.
    #[test]
    fn test_dispatcher_validates_all_builtins_via_draft7() {
        // (schema-source, happy-path input, invalid input, tool-name) for each of the 5.
        let table: &[(&str, Value, Value, &str)] = &[
            (
                SCHEMA_READ_SRC,
                json!({"path": "main.rs"}),
                json!({}),
                "Read",
            ),
            (
                SCHEMA_WRITE_SRC,
                json!({"path": "main.rs", "content": "hi"}),
                json!({"path": "main.rs"}),
                "Write",
            ),
            (
                SCHEMA_EDIT_SRC,
                json!({"path": "main.rs", "old_string": "a", "new_string": "b"}),
                json!({"path": "main.rs"}),
                "Edit",
            ),
            (
                SCHEMA_GREP_SRC,
                json!({"pattern": "TODO"}),
                json!({}),
                "Grep",
            ),
            (
                SCHEMA_BASH_SRC,
                json!({"command": "echo hi"}),
                json!({}),
                "Bash",
            ),
        ];

        for (src, happy, bad, name) in table {
            // Compile as draft-07.
            let value: Value = serde_json::from_str(src).expect("schema JSON parses");
            let compiled = jsonschema::options()
                .with_draft(jsonschema::Draft::Draft7)
                .build(&value)
                .expect("compiles as draft7");
            schema::validate(&compiled, happy).expect("happy input validates");
            let err = schema::validate(&compiled, bad).expect_err("bad input fails");
            assert!(matches!(
                err,
                HeliosError::Tool(ToolError::SchemaInvalid { .. })
            ));

            // Also drive the dispatcher's `validate_input` by tool-name —
            // proves the name → schema routing matches the crate const.
            validate_input(name, happy).expect("dispatcher validate happy");
            let err2 = validate_input(name, bad).expect_err("dispatcher validate bad");
            assert!(matches!(
                err2,
                HeliosError::Tool(ToolError::SchemaInvalid { .. })
            ));
        }
    }

    /// R-03: dispatcher sets `ctx.call_id = Some(call.id)` before invoking
    /// `Tool::run`. `ReadStubTool` captures `ctx.call_id` on invocation; we
    /// assert the captured value matches the originating `call.id`.
    #[tokio::test]
    async fn test_dispatcher_sets_call_id_on_ctx_before_run() {
        let mut reg = ToolRegistry::new();
        let stub = Arc::new(ReadStubTool::default());
        reg.register_builtin("Read", stub.clone() as Arc<dyn helios_core::traits::Tool>);
        let d = ToolDispatcher::new(Arc::new(reg));

        let call = make_tool_call("Read", json!({"path": "src/main.rs"}));
        let expected_id = call.id;
        let _ = d.dispatch(call, make_ctx()).await.expect("dispatch ok");

        // Drain side-effect counter so we know `run` actually fired.
        assert_eq!(stub.run_count.load(Ordering::SeqCst), 1);
        let captured = (*stub.last_call_id.lock().expect("not poisoned")).expect("call_id was set");
        assert_eq!(captured, expected_id, "dispatcher tagged ctx.call_id");
    }
}
