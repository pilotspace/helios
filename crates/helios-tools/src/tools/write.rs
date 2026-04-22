//! `Write` tool — memory-first authoritative with filesystem best-effort mirror.
//!
//! Semantics per Phase 4 CONTEXT §D-05:
//!
//! 1. Resolve input path via [`crate::path::resolve_under`].
//! 2. **Authoritative memory write**: `ctx.scratchpad.write(path, content)`
//!    MUST succeed. If the scratchpad is absent, return
//!    [`ToolError::MemoryError`]; if the port errors, bubble it up. Scratchpad
//!    is source of truth (Phase 7 `helios eval replay` reads from Lunaris,
//!    never FS).
//! 3. **Best-effort filesystem mirror**: `tokio::fs::write` + `sync_all`. On
//!    failure, emit structured `tracing::warn!(kind = "fs_mirror_failed",
//!    path, error)` and return success — sandboxed read-only workspaces must
//!    not break the memory-first contract.
//! 4. `ToolResult.output` carries `{lsn, bytes_written, fs_persisted}` so
//!    downstream (Verifier, Phase 7 eval) can disambiguate.

use async_trait::async_trait;
use futures::stream::{self, BoxStream};
use helios_core::error::{HeliosError, HeliosResult, ToolError};
use helios_core::id::ToolCallId;
use helios_core::memory::Lsn;
use helios_core::tool::{ToolCtx, ToolEvent, ToolResult, ToolSchema};
use helios_core::traits::Tool;
use serde::Deserialize;

use crate::path::resolve_under;

#[derive(Deserialize)]
struct WriteInput {
    path: String,
    content: String,
}

/// `Write` tool — memory-first authoritative; FS mirror is best-effort.
/// See module docs.
pub struct Write;

#[async_trait]
impl Tool for Write {
    #[allow(clippy::unnecessary_literal_bound)]
    fn name(&self) -> &str {
        "Write"
    }

    fn schema(&self) -> ToolSchema {
        ToolSchema {
            name: "Write".into(),
            description: "Write content to a file. Memory-first via scratchpad (authoritative); \
                 filesystem mirror is best-effort and logs WARN on failure."
                .into(),
            input_schema: serde_json::from_str(crate::schema::SCHEMA_WRITE_SRC)
                .expect("SCHEMA_WRITE_SRC must be valid JSON"),
        }
    }

    /// R-04: `Write` mutates scratchpad + filesystem — NOT concurrency-safe.
    /// Two parallel writes to the same path race at the scratchpad LSN boundary.
    fn is_concurrency_safe(&self, _input: &serde_json::Value) -> bool {
        false
    }

    /// R-04: `Write` mutates state — `PermissionMode::Plan` rejects it.
    fn is_read_only(&self, _input: &serde_json::Value) -> bool {
        false
    }

    async fn run(
        &self,
        input: serde_json::Value,
        ctx: ToolCtx,
    ) -> HeliosResult<BoxStream<'static, ToolEvent>> {
        // R-03: production dispatch sets ctx.call_id; test paths fall back.
        let call_id = match ctx.call_id {
            Some(id) => id,
            None => ToolCallId::new(),
        };
        let started = ToolEvent::Started { call_id };
        let finished = match write_body(input, &ctx).await {
            Ok((lsn, bytes, fs_ok)) => ToolEvent::Finished {
                call_id,
                result: ToolResult {
                    call_id,
                    is_error: false,
                    output: serde_json::json!({
                        "lsn": lsn,
                        "bytes_written": bytes,
                        "fs_persisted": fs_ok,
                    }),
                },
            },
            Err(e) => ToolEvent::Finished {
                call_id,
                result: ToolResult {
                    call_id,
                    is_error: true,
                    output: serde_json::json!({ "error": e.to_string() }),
                },
            },
        };
        Ok(Box::pin(stream::iter(vec![started, finished])))
    }
}

async fn write_body(input: serde_json::Value, ctx: &ToolCtx) -> HeliosResult<(Lsn, usize, bool)> {
    let args: WriteInput = serde_json::from_value(input).map_err(|e| {
        HeliosError::Tool(ToolError::SchemaInvalid {
            detail: e.to_string(),
        })
    })?;
    // Path defense runs BEFORE any scratchpad/FS touch (threat T-04-03-01).
    let resolved = resolve_under(&ctx.cwd, &args.path).await?;
    let sp = ctx.scratchpad.as_ref().ok_or_else(|| {
        HeliosError::Tool(ToolError::MemoryError(
            "Write requires ctx.scratchpad to be populated".into(),
        ))
    })?;

    // Authoritative: memory write MUST succeed.
    let lsn = sp.write(&args.path, &args.content).await?;
    let bytes = args.content.len();

    // Best-effort filesystem mirror.
    let fs_persisted = match tokio::fs::write(&resolved, args.content.as_bytes()).await {
        Ok(()) => {
            // sync_all for durability per CONTEXT D-05; failure here is still a
            // successful write from the model's perspective — we already hit
            // disk, just without the fsync barrier.
            if let Ok(f) = tokio::fs::OpenOptions::new()
                .write(true)
                .open(&resolved)
                .await
            {
                let _ = f.sync_all().await;
            }
            true
        },
        Err(e) => {
            tracing::warn!(
                target: "helios-tools",
                kind = "fs_mirror_failed",
                path = %resolved.display(),
                error = %e,
                "Write filesystem mirror failed; scratchpad write succeeded"
            );
            false
        },
    };

    Ok((lsn, bytes, fs_persisted))
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::StreamExt;
    use helios_core::memory::Lsn;
    use helios_core::permission::PermissionMode;
    use helios_core::testing::MockScratchpadPort;
    use helios_core::tool::{SessionSnapshot, ToolEvent};
    use helios_core::traits::{CancellationToken, ScratchpadPort};
    use jsonschema::Draft;
    use serde_json::json;
    use std::sync::Arc;
    use tempfile::TempDir;
    use tracing_test::traced_test;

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

    fn with_scratchpad(mut ctx: ToolCtx, sp: MockScratchpadPort) -> ToolCtx {
        ctx.scratchpad = Some(Arc::new(sp) as Arc<dyn ScratchpadPort>);
        ctx
    }

    async fn run_and_finish(tool: &Write, input: serde_json::Value, ctx: ToolCtx) -> ToolResult {
        let mut stream = tool.run(input, ctx).await.expect("run ok");
        let mut events = Vec::new();
        while let Some(ev) = stream.next().await {
            events.push(ev);
        }
        assert!(
            matches!(events.first(), Some(ToolEvent::Started { .. })),
            "first event must be Started"
        );
        match events.last() {
            Some(ToolEvent::Finished { result, .. }) => result.clone(),
            other => panic!("last event must be Finished, got {other:?}"),
        }
    }

    fn sample_lsn() -> Lsn {
        Lsn {
            wall_ms: 1_000,
            counter: 1,
        }
    }

    #[tokio::test]
    async fn test_write_scratchpad_required_without_handle_errors() {
        let (_tmp, ctx) = temp_ctx().await;
        // No scratchpad — MUST error with MemoryError.
        let result = run_and_finish(&Write, json!({"path": "f.txt", "content": "hi"}), ctx).await;
        assert!(result.is_error, "expected error, got {result:?}");
        let err_msg = result.output["error"].as_str().expect("error string");
        assert!(
            err_msg.contains("memory error") || err_msg.contains("scratchpad"),
            "must mention scratchpad/memory, got: {err_msg}"
        );
    }

    #[tokio::test]
    async fn test_write_memory_success_fs_success() {
        let (_tmp, ctx) = temp_ctx().await;
        let sp = MockScratchpadPort::builder()
            .push_write(Ok(sample_lsn()))
            .build();
        let ctx_with_sp = with_scratchpad(ctx.clone(), sp);

        let result = run_and_finish(
            &Write,
            json!({"path": "f.txt", "content": "hello world"}),
            ctx_with_sp,
        )
        .await;
        assert!(!result.is_error, "expected success, got {result:?}");
        assert_eq!(result.output["bytes_written"], 11);
        assert_eq!(result.output["fs_persisted"], true);
        assert_eq!(result.output["lsn"]["wall_ms"], 1_000);
        // File exists on disk.
        let on_disk = tokio::fs::read_to_string(ctx.cwd.join("f.txt"))
            .await
            .expect("file exists");
        assert_eq!(on_disk, "hello world");
    }

    #[cfg(unix)]
    #[tokio::test]
    #[traced_test]
    async fn test_write_memory_success_fs_failure_still_success() {
        use std::os::unix::fs::PermissionsExt;

        let (_tmp, ctx) = temp_ctx().await;
        // Make the cwd read-only so tokio::fs::write fails.
        let mut perms = tokio::fs::metadata(&ctx.cwd)
            .await
            .expect("metadata")
            .permissions();
        perms.set_mode(0o555);
        tokio::fs::set_permissions(&ctx.cwd, perms.clone())
            .await
            .expect("chmod ro");

        let sp = MockScratchpadPort::builder()
            .push_write(Ok(sample_lsn()))
            .build();
        let ctx_with_sp = with_scratchpad(ctx.clone(), sp);

        let result = run_and_finish(
            &Write,
            json!({"path": "f.txt", "content": "payload"}),
            ctx_with_sp,
        )
        .await;

        // Restore perms so tempdir cleanup succeeds.
        let mut back = tokio::fs::metadata(&ctx.cwd)
            .await
            .expect("metadata")
            .permissions();
        back.set_mode(0o755);
        let _ = tokio::fs::set_permissions(&ctx.cwd, back).await;

        // Memory write authoritative → tool succeeds overall; fs_persisted=false.
        assert!(!result.is_error, "expected overall success, got {result:?}");
        assert_eq!(result.output["fs_persisted"], false);
        assert_eq!(result.output["bytes_written"], 7);
        // Structured WARN emitted with kind=fs_mirror_failed.
        assert!(
            logs_contain("fs_mirror_failed"),
            "expected fs_mirror_failed tracing event"
        );
    }

    #[tokio::test]
    async fn test_write_memory_failure_bubbles() {
        let (_tmp, ctx) = temp_ctx().await;
        let sp = MockScratchpadPort::builder()
            .push_write(Err(HeliosError::Tool(ToolError::MemoryError(
                "lunaris offline".into(),
            ))))
            .build();
        let mock_handle = sp.clone();
        let ctx_with_sp = with_scratchpad(ctx, sp);

        let result = run_and_finish(
            &Write,
            json!({"path": "f.txt", "content": "x"}),
            ctx_with_sp,
        )
        .await;
        assert!(result.is_error, "memory error must bubble, got {result:?}");
        let err_msg = result.output["error"].as_str().expect("err");
        assert!(err_msg.contains("lunaris offline"), "got: {err_msg}");
        // Scratchpad was invoked exactly once.
        assert_eq!(mock_handle.call_count(), 1, "scratchpad.write invoked");
    }

    #[tokio::test]
    async fn test_write_traversal_rejected() {
        let (_tmp, ctx) = temp_ctx().await;
        let sp = MockScratchpadPort::builder().build();
        let mock_handle = sp.clone();
        let ctx_with_sp = with_scratchpad(ctx, sp);
        let result = run_and_finish(
            &Write,
            json!({"path": "../outside.txt", "content": "oops"}),
            ctx_with_sp,
        )
        .await;
        assert!(result.is_error, "traversal must error");
        let err_msg = result.output["error"].as_str().expect("err");
        assert!(err_msg.contains("path escape"), "got: {err_msg}");
        // Threat T-04-03-01: scratchpad.write MUST NOT have been called.
        assert_eq!(
            mock_handle.call_count(),
            0,
            "path defense MUST run before scratchpad"
        );
    }

    #[test]
    fn test_write_documents_dispatcher_validation_invariant() {
        let schema_val = Write.schema().input_schema;
        let compiled = jsonschema::options()
            .with_draft(Draft::Draft7)
            .build(&schema_val);
        assert!(compiled.is_ok(), "Write schema must compile as draft-07");

        crate::schema::validate(
            crate::schema::schema_write(),
            &json!({"path": "x", "content": "y"}),
        )
        .expect("valid input");

        let err = crate::schema::validate(crate::schema::schema_write(), &json!({"path": "x"}))
            .expect_err("missing content must fail");
        assert!(matches!(
            err,
            HeliosError::Tool(ToolError::SchemaInvalid { .. })
        ));
    }

    #[test]
    fn test_write_is_not_concurrency_safe_and_not_read_only() {
        assert!(!Write.is_concurrency_safe(&serde_json::Value::Null));
        assert!(!Write.is_read_only(&serde_json::Value::Null));
    }
}
