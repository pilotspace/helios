//! `Bash` tool — strict sandbox-only command execution.
//!
//! Security invariant per CLAUDE.md + CONTEXT §D-07: every Bash invocation
//! MUST flow through `ctx.sandbox`. There is no filesystem / `tokio::process`
//! fallback. When `ctx.sandbox` is `None`, the tool surfaces
//! [`ToolError::SandboxRequired`] — tests assert zero
//! `tokio::process::Command` / `std::process::Command` usage in this file
//! (grepped in acceptance criteria).
//!
//! Schema per CONTEXT §D-07: `{command, timeout_ms? (default 120_000, max
//! 300_000), cwd?, description?, run_in_background? (default false)}`.
//! `run_in_background=true` short-circuits with
//! [`ToolError::NotYetImplemented`] (v0.2.0 ENG-BG-01).
//!
//! Streaming pattern (PATTERNS §P5): `async_stream::stream!` + biased
//! `tokio::select!` so `ctx.cancel.cancelled()` wins against a verbose
//! sandbox stream. `SandboxEvent::Line { stream, text }` → `ToolEvent::Output`
//! (same `OutputStream` enum, zero conversion). `SandboxEvent::Finished
//! { exit_code, wall_ms }` → `ToolEvent::Finished` with
//! `is_error = exit_code != 0` and `output = {exit_code, wall_ms}`.

use std::sync::Arc;

use async_trait::async_trait;
use futures::StreamExt as _;
use futures::stream::{self, BoxStream};
use helios_core::error::{HeliosError, HeliosResult, ToolError};
use helios_core::id::ToolCallId;
use helios_core::tool::{ToolCtx, ToolEvent, ToolResult, ToolSchema};
use helios_core::traits::{Sandbox, SandboxCommand, SandboxEvent, SandboxLimits, Tool};
use serde::Deserialize;
use serde_json::json;

use crate::path::resolve_under;

#[derive(Deserialize)]
struct BashInput {
    command: String,
    #[serde(default = "default_timeout_ms")]
    timeout_ms: u32,
    #[serde(default)]
    cwd: Option<String>,
    #[serde(default)]
    #[allow(dead_code)] // schema-accepted but not read by the body
    description: Option<String>,
    #[serde(default)]
    run_in_background: bool,
}

fn default_timeout_ms() -> u32 {
    120_000
}

/// `Bash` tool — sandbox-only command execution. See module docs for the
/// security invariant and streaming pattern.
pub struct Bash;

#[async_trait]
#[allow(clippy::too_many_lines)] // adapter body is largely the streaming state machine; splitting it would obscure the biased tokio::select! cancel/sandbox race.
impl Tool for Bash {
    // Trait signature binds lifetime to &self; returning &'static str would
    // not type-check.
    #[allow(clippy::unnecessary_literal_bound)]
    fn name(&self) -> &str {
        "Bash"
    }

    fn schema(&self) -> ToolSchema {
        ToolSchema {
            name: "Bash".into(),
            description: "Run a shell command inside the session sandbox. Default \
                          timeout 120 s; max 300 s. Streams stdout/stderr. \
                          `run_in_background=true` is deferred to v0.2.0."
                .into(),
            input_schema: serde_json::from_str(crate::schema::SCHEMA_BASH_SRC)
                .expect("SCHEMA_BASH_SRC must be valid JSON"),
        }
    }

    /// R-04: Bash is side-effecting by contract. Even `echo` is NOT
    /// concurrency-safe — two parallel Bash sandboxes can race on ctx.sandbox
    /// resources. Matches claude-code `BashTool` (non-concurrent).
    fn is_concurrency_safe(&self, _input: &serde_json::Value) -> bool {
        false
    }

    /// R-04: Bash mutates external state (filesystem, network, subprocess).
    /// `PermissionMode::Plan` rejects Bash.
    fn is_read_only(&self, _input: &serde_json::Value) -> bool {
        false
    }

    async fn run(
        &self,
        input: serde_json::Value,
        ctx: ToolCtx,
    ) -> HeliosResult<BoxStream<'static, ToolEvent>> {
        // R-03: production dispatch guarantees ctx.call_id = Some(_); test
        // paths fall back to a fresh UUID.
        let call_id = match ctx.call_id {
            Some(id) => id,
            None => ToolCallId::new(),
        };

        // Deserialize up front so shape errors surface before we spin up
        // anything else.
        let args: BashInput = match serde_json::from_value(input) {
            Ok(v) => v,
            Err(e) => {
                return Ok(error_stream(
                    call_id,
                    &ToolError::SchemaInvalid {
                        detail: e.to_string(),
                    },
                ));
            },
        };

        if args.run_in_background {
            return Ok(error_stream(
                call_id,
                &ToolError::NotYetImplemented {
                    feature: "Bash.run_in_background (v0.2.0 ENG-BG-01)",
                },
            ));
        }

        // Resolve cwd (threat T-04-04-03). When the model supplies a cwd we
        // run resolve_under against ctx.cwd; absent, the sandbox uses its
        // default cwd (None).
        let resolved_cwd = match &args.cwd {
            Some(p) => match resolve_under(&ctx.cwd, p).await {
                Ok(r) => Some(r),
                Err(e) => return Ok(error_stream_from_helios(call_id, &e)),
            },
            None => None,
        };

        // Sandbox handle MUST be present (security invariant — no FS
        // fallback).
        let sandbox: Arc<dyn Sandbox> = match ctx.sandbox.as_ref() {
            Some(s) => Arc::clone(s),
            None => {
                return Ok(error_stream(call_id, &ToolError::SandboxRequired));
            },
        };

        let cmd = SandboxCommand {
            cmd: "/bin/sh".into(),
            args: vec!["-c".into(), args.command],
            env: vec![],
            cwd: resolved_cwd,
        };
        let limits = SandboxLimits {
            wall_timeout_ms: u64::from(args.timeout_ms),
            memory_mb: 512,
        };

        // Invoke sandbox; wrap the resulting stream in an async_stream
        // adapter that re-emits as ToolEvent with biased cancel.
        let sandbox_stream = match sandbox.exec(cmd, limits).await {
            Ok(s) => s,
            Err(e) => {
                return Ok(error_stream_from_helios(call_id, &e));
            },
        };

        let cancel = ctx.cancel.clone();
        let adapted = async_stream::stream! {
            yield ToolEvent::Started { call_id };
            let mut sandbox_stream = sandbox_stream;
            loop {
                let next = tokio::select! {
                    biased;
                    () = cancel.cancelled() => {
                        // Cooperative cancellation per CLAUDE.md
                        // "design for failure".
                        yield ToolEvent::Finished {
                            call_id,
                            result: ToolResult {
                                call_id,
                                is_error: true,
                                output: json!({
                                    "error": "cancelled",
                                    "detail": "ctx.cancel.cancelled()",
                                }),
                            },
                        };
                        break;
                    }
                    ev = sandbox_stream.next() => ev,
                };
                match next {
                    Some(SandboxEvent::Started) => {
                        // Sandbox's own Started is purely informational;
                        // ToolEvent::Started was already emitted above.
                    },
                    Some(SandboxEvent::Line { stream, text }) => {
                        yield ToolEvent::Output {
                            call_id,
                            chunk: text,
                            stream,
                        };
                    },
                    Some(SandboxEvent::Finished { exit_code, wall_ms }) => {
                        yield ToolEvent::Finished {
                            call_id,
                            result: ToolResult {
                                call_id,
                                is_error: exit_code != 0,
                                output: json!({
                                    "exit_code": exit_code,
                                    "wall_ms": wall_ms,
                                }),
                            },
                        };
                        break;
                    },
                    None => {
                        // Sandbox stream ended without a Finished — synthesize
                        // an error-Finished so the lifecycle invariant holds.
                        yield ToolEvent::Finished {
                            call_id,
                            result: ToolResult {
                                call_id,
                                is_error: true,
                                output: json!({
                                    "error": "sandbox stream ended without Finished",
                                }),
                            },
                        };
                        break;
                    },
                }
            }
        };

        Ok(Box::pin(adapted))
    }
}

/// Synthetic `[Started, Finished(is_error=true)]` stream for pre-sandbox
/// error paths (schema invalid, path escape, sandbox missing, etc.).
fn error_stream(call_id: ToolCallId, err: &ToolError) -> BoxStream<'static, ToolEvent> {
    let started = ToolEvent::Started { call_id };
    let finished = ToolEvent::Finished {
        call_id,
        result: ToolResult {
            call_id,
            is_error: true,
            output: json!({ "error": err.to_string() }),
        },
    };
    Box::pin(stream::iter(vec![started, finished]))
}

/// Variant of [`error_stream`] that takes a full `HeliosError` (for Sandbox
/// errors that aren't part of the `ToolError` family).
fn error_stream_from_helios(
    call_id: ToolCallId,
    err: &HeliosError,
) -> BoxStream<'static, ToolEvent> {
    let started = ToolEvent::Started { call_id };
    let finished = ToolEvent::Finished {
        call_id,
        result: ToolResult {
            call_id,
            is_error: true,
            output: json!({ "error": err.to_string() }),
        },
    };
    Box::pin(stream::iter(vec![started, finished]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::MockSandbox;
    use futures::StreamExt;
    use helios_core::permission::PermissionMode;
    use helios_core::tool::{OutputStream, SessionSnapshot};
    use helios_core::traits::CancellationToken;
    use jsonschema::Draft;
    use serde_json::json;
    use tempfile::TempDir;

    async fn temp_ctx() -> (TempDir, ToolCtx) {
        let tmp = TempDir::new().expect("tempdir");
        let cwd = tokio::fs::canonicalize(tmp.path())
            .await
            .expect("canonicalize tempdir");
        let session = SessionSnapshot {
            id: helios_core::id::SessionId::new(),
            cwd: cwd.clone(),
            permission_mode: PermissionMode::Default,
            depth: 0,
        };
        let ctx = ToolCtx::for_test(session, CancellationToken::new());
        (tmp, ctx)
    }

    fn with_sandbox(mut ctx: ToolCtx, sb: MockSandbox) -> ToolCtx {
        ctx.sandbox = Some(Arc::new(sb) as Arc<dyn Sandbox>);
        ctx
    }

    async fn drain(stream: BoxStream<'static, ToolEvent>) -> Vec<ToolEvent> {
        stream.collect().await
    }

    async fn run_and_drain(input: serde_json::Value, ctx: ToolCtx) -> Vec<ToolEvent> {
        let stream = Bash.run(input, ctx).await.expect("run ok");
        drain(stream).await
    }

    fn final_result(events: &[ToolEvent]) -> ToolResult {
        match events.last() {
            Some(ToolEvent::Finished { result, .. }) => result.clone(),
            other => panic!("last event must be Finished, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn test_bash_requires_sandbox() {
        let (_tmp, ctx) = temp_ctx().await;
        // No sandbox on ctx — MUST error with SandboxRequired.
        let events = run_and_drain(json!({"command": "echo hi"}), ctx).await;
        let result = final_result(&events);
        assert!(result.is_error, "expected error, got {result:?}");
        let err_msg = result.output["error"].as_str().expect("error");
        assert!(err_msg.contains("sandbox required"), "got: {err_msg}");
    }

    #[tokio::test]
    async fn test_bash_streams_output_events() {
        let (_tmp, ctx) = temp_ctx().await;
        let sb = MockSandbox::builder()
            .push_exec(vec![
                SandboxEvent::Line {
                    stream: OutputStream::Stdout,
                    text: "hello".into(),
                },
                SandboxEvent::Line {
                    stream: OutputStream::Stderr,
                    text: "warn".into(),
                },
                SandboxEvent::Finished {
                    exit_code: 0,
                    wall_ms: 42,
                },
            ])
            .build();
        let ctx = with_sandbox(ctx, sb);

        let events = run_and_drain(json!({"command": "echo hello"}), ctx).await;

        assert_eq!(
            events.len(),
            4,
            "Started + 2 Output + Finished, got {events:?}"
        );
        assert!(matches!(&events[0], ToolEvent::Started { .. }));
        match &events[1] {
            ToolEvent::Output { chunk, stream, .. } => {
                assert_eq!(chunk, "hello");
                assert!(matches!(stream, OutputStream::Stdout));
            },
            other => panic!("expected Output stdout, got {other:?}"),
        }
        match &events[2] {
            ToolEvent::Output { chunk, stream, .. } => {
                assert_eq!(chunk, "warn");
                assert!(matches!(stream, OutputStream::Stderr));
            },
            other => panic!("expected Output stderr, got {other:?}"),
        }
        let result = final_result(&events);
        assert!(!result.is_error);
        assert_eq!(result.output["exit_code"], 0);
        assert_eq!(result.output["wall_ms"], 42);
    }

    #[tokio::test]
    async fn test_bash_nonzero_exit_is_error() {
        let (_tmp, ctx) = temp_ctx().await;
        let sb = MockSandbox::builder()
            .push_exec(vec![SandboxEvent::Finished {
                exit_code: 1,
                wall_ms: 5,
            }])
            .build();
        let ctx = with_sandbox(ctx, sb);

        let events = run_and_drain(json!({"command": "false"}), ctx).await;
        let result = final_result(&events);
        assert!(result.is_error, "non-zero exit must flip is_error");
        assert_eq!(result.output["exit_code"], 1);
    }

    #[tokio::test]
    async fn test_bash_run_in_background_not_implemented() {
        let (_tmp, ctx) = temp_ctx().await;
        // Include a sandbox so we prove NotYetImplemented fires BEFORE any
        // sandbox interaction.
        let sb = MockSandbox::builder().build();
        let mock_handle = sb.clone();
        let ctx = with_sandbox(ctx, sb);

        let events = run_and_drain(
            json!({"command": "sleep 1", "run_in_background": true}),
            ctx,
        )
        .await;
        let result = final_result(&events);
        assert!(result.is_error, "bg must error");
        let err_msg = result.output["error"].as_str().expect("error");
        assert!(
            err_msg.contains("run_in_background"),
            "detail must mention feature: {err_msg}"
        );
        assert!(
            err_msg.contains("v0.2.0") || err_msg.contains("ENG-BG-01"),
            "detail must mention milestone: {err_msg}"
        );
        assert_eq!(
            mock_handle.call_count(),
            0,
            "run_in_background MUST short-circuit before sandbox"
        );
    }

    #[tokio::test]
    async fn test_bash_cwd_traversal_rejected() {
        let (_tmp, ctx) = temp_ctx().await;
        let sb = MockSandbox::builder().build();
        let mock_handle = sb.clone();
        let ctx = with_sandbox(ctx, sb);

        let events = run_and_drain(json!({"command": "pwd", "cwd": "../etc"}), ctx).await;
        let result = final_result(&events);
        assert!(result.is_error, "traversal must error");
        let err_msg = result.output["error"].as_str().expect("error");
        assert!(err_msg.contains("path escape"), "got: {err_msg}");
        // Threat T-04-04-03: sandbox MUST NOT have been invoked.
        assert_eq!(
            mock_handle.call_count(),
            0,
            "path defense MUST run before sandbox"
        );
    }

    #[tokio::test]
    async fn test_bash_timeout_propagates_to_sandbox() {
        let (_tmp, ctx) = temp_ctx().await;
        let sb = MockSandbox::builder()
            .push_exec(vec![SandboxEvent::Finished {
                exit_code: 0,
                wall_ms: 1,
            }])
            .build();
        let mock_handle = sb.clone();
        let ctx = with_sandbox(ctx, sb);

        let _ = run_and_drain(json!({"command": "sleep 0", "timeout_ms": 50_000}), ctx).await;
        let limits = mock_handle.last_limits().expect("limits recorded");
        assert_eq!(limits.wall_timeout_ms, 50_000);
        assert_eq!(limits.memory_mb, 512, "default memory cap applied");
    }

    #[test]
    fn test_bash_documents_dispatcher_validation_invariant() {
        let schema_val = Bash.schema().input_schema;
        let compiled = jsonschema::options()
            .with_draft(Draft::Draft7)
            .build(&schema_val);
        assert!(compiled.is_ok(), "Bash schema must compile as draft-07");

        crate::schema::validate(crate::schema::schema_bash(), &json!({"command": "echo hi"}))
            .expect("valid Bash input");

        let err = crate::schema::validate(
            crate::schema::schema_bash(),
            &json!({"command": "echo", "timeout_ms": 600_000}),
        )
        .expect_err("timeout_ms > 300_000 must fail");
        assert!(matches!(
            err,
            HeliosError::Tool(ToolError::SchemaInvalid { .. })
        ));
    }

    // --- Test 8: ctx.cancel cancellation wired into biased select! -------

    /// Inline sandbox that returns an endless stream — never yields
    /// `Finished`. Lets the cancel test assert that `ctx.cancel` wins against
    /// a verbose sandbox stream via the biased `tokio::select!` in the
    /// adapter.
    struct EndlessSandbox;

    #[async_trait]
    impl Sandbox for EndlessSandbox {
        async fn exec(
            &self,
            _cmd: SandboxCommand,
            _limits: SandboxLimits,
        ) -> HeliosResult<BoxStream<'static, SandboxEvent>> {
            // An infinite succession of stdout lines. We pair
            // `stream::unfold` with a small async delay per item so the
            // tokio::select! in the Bash adapter gets real yield points to
            // observe ctx.cancel.cancelled(). Without a pacing delay the
            // stream would starve the cancel arm on a busy scheduler.
            let s = futures::stream::unfold((), |()| async {
                tokio::time::sleep(std::time::Duration::from_millis(1)).await;
                Some((
                    SandboxEvent::Line {
                        stream: OutputStream::Stdout,
                        text: "tick".into(),
                    },
                    (),
                ))
            });
            Ok(Box::pin(s))
        }
        async fn snapshot(&self) -> HeliosResult<helios_core::traits::SnapshotHandle> {
            unimplemented!()
        }
        async fn restore(&self, _h: &helios_core::traits::SnapshotHandle) -> HeliosResult<()> {
            unimplemented!()
        }
    }

    #[tokio::test]
    async fn test_bash_cancellation_via_ctx_cancel() {
        let (_tmp, mut ctx) = temp_ctx().await;
        ctx.sandbox = Some(Arc::new(EndlessSandbox) as Arc<dyn Sandbox>);
        let cancel = ctx.cancel.clone();

        let mut stream = Bash
            .run(json!({"command": "while true; do echo tick; done"}), ctx)
            .await
            .expect("run ok");

        // Drive the stream until we see a first Output event, then cancel.
        let started = stream.next().await.expect("Started");
        assert!(matches!(started, ToolEvent::Started { .. }));

        // Cancellation must terminate within 500 ms once triggered.
        let outcome = tokio::time::timeout(std::time::Duration::from_millis(500), async {
            // Collect one output, then cancel.
            let _first_output = stream.next().await.expect("first output or finish");
            cancel.cancel();
            // Drain until Finished.
            while let Some(ev) = stream.next().await {
                if matches!(ev, ToolEvent::Finished { .. }) {
                    return ev;
                }
            }
            panic!("stream ended without Finished");
        })
        .await
        .expect("must finish within 500ms of cancel");

        match outcome {
            ToolEvent::Finished { result, .. } => {
                assert!(result.is_error, "cancel must flip is_error");
                let err_msg = result.output["error"].as_str().expect("error");
                assert_eq!(err_msg, "cancelled");
            },
            other => panic!("expected Finished, got {other:?}"),
        }
    }

    #[test]
    fn test_bash_is_not_concurrency_safe_and_not_read_only() {
        assert!(!Bash.is_concurrency_safe(&serde_json::Value::Null));
        assert!(!Bash.is_read_only(&serde_json::Value::Null));
    }
}
