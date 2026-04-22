//! `Edit` tool — delegates to `ScratchpadPort::edit` with a best-effort FS
//! patch-and-write mirror.
//!
//! Semantics per Phase 4 CONTEXT §domain item 4 + §D-11:
//!
//! 1. Resolve input path via [`crate::path::resolve_under`].
//! 2. Require `ctx.scratchpad` populated; delegate to
//!    `ScratchpadPort::edit(path, old_string, new_string, replace_all)`. Per
//!    R-01 the port handles both `replace_all` branches — the tool does NOT
//!    emulate. Port-level single-LSN atomicity is guaranteed (`LunarisPort`
//!    read-modify-writes because upstream `HeliosScratchpad::edit` ignores
//!    `_old`; `InMemoryPort` uses `str::replace` vs `str::replacen`). The port
//!    surfaces [`ToolError::EditOldStringNotFound`] when `old_string` is
//!    absent — it flows through unchanged as the tool's error.
//! 3. Best-effort filesystem mirror analogous to `Write`: if the target file
//!    exists, read it, apply the patch with the caller-selected `replace_all`
//!    semantics, write back. Failure logs `kind = "fs_mirror_failed"` at WARN
//!    and the tool still reports success (memory-first thesis).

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
struct EditInput {
    path: String,
    old_string: String,
    new_string: String,
    #[serde(default)]
    replace_all: bool,
}

/// `Edit` tool — delegates to `ScratchpadPort::edit`; FS mirror is best-effort.
pub struct Edit;

#[async_trait]
impl Tool for Edit {
    #[allow(clippy::unnecessary_literal_bound)]
    fn name(&self) -> &str {
        "Edit"
    }

    fn schema(&self) -> ToolSchema {
        ToolSchema {
            name: "Edit".into(),
            description:
                "Replace occurrence(s) of old_string with new_string in a file. Memory-first \
                 via ScratchpadPort::edit; FS patch-and-write is a best-effort mirror. \
                 Surfaces EditOldStringNotFound when old_string is absent."
                    .into(),
            input_schema: serde_json::from_str(crate::schema::SCHEMA_EDIT_SRC)
                .expect("SCHEMA_EDIT_SRC must be valid JSON"),
        }
    }

    /// R-04: `Edit` mutates scratchpad + filesystem — NOT concurrency-safe.
    fn is_concurrency_safe(&self, _input: &serde_json::Value) -> bool {
        false
    }

    /// R-04: `Edit` mutates state — `PermissionMode::Plan` rejects it.
    fn is_read_only(&self, _input: &serde_json::Value) -> bool {
        false
    }

    async fn run(
        &self,
        input: serde_json::Value,
        ctx: ToolCtx,
    ) -> HeliosResult<BoxStream<'static, ToolEvent>> {
        let call_id = match ctx.call_id {
            Some(id) => id,
            None => ToolCallId::new(),
        };
        let started = ToolEvent::Started { call_id };
        let finished = match edit_body(input, &ctx).await {
            Ok(lsn) => ToolEvent::Finished {
                call_id,
                result: ToolResult {
                    call_id,
                    is_error: false,
                    output: serde_json::json!({ "lsn": lsn }),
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

async fn edit_body(input: serde_json::Value, ctx: &ToolCtx) -> HeliosResult<Lsn> {
    let args: EditInput = serde_json::from_value(input).map_err(|e| {
        HeliosError::Tool(ToolError::SchemaInvalid {
            detail: e.to_string(),
        })
    })?;
    // Path defense BEFORE scratchpad/FS touch (threat T-04-03-01).
    let resolved = resolve_under(&ctx.cwd, &args.path).await?;
    let sp = ctx.scratchpad.as_ref().ok_or_else(|| {
        HeliosError::Tool(ToolError::MemoryError(
            "Edit requires ctx.scratchpad to be populated".into(),
        ))
    })?;

    // R-01: direct port delegation — port guarantees single-LSN atomicity
    // and surfaces EditOldStringNotFound when old_string is absent. Tool
    // layer does NOT emulate.
    let lsn = sp
        .edit(
            &args.path,
            &args.old_string,
            &args.new_string,
            args.replace_all,
        )
        .await?;

    // Best-effort FS mirror (analogous to Write's mirror semantics).
    if tokio::fs::try_exists(&resolved).await.unwrap_or(false) {
        match tokio::fs::read_to_string(&resolved).await {
            Ok(current) => {
                let patched = if args.replace_all {
                    current.replace(&args.old_string, &args.new_string)
                } else {
                    current.replacen(&args.old_string, &args.new_string, 1)
                };
                if let Err(e) = tokio::fs::write(&resolved, patched).await {
                    tracing::warn!(
                        target: "helios-tools",
                        kind = "fs_mirror_failed",
                        path = %resolved.display(),
                        error = %e,
                        "Edit filesystem mirror write failed"
                    );
                }
            },
            Err(e) => {
                tracing::warn!(
                    target: "helios-tools",
                    kind = "fs_mirror_failed",
                    path = %resolved.display(),
                    error = %e,
                    "Edit filesystem mirror read failed"
                );
            },
        }
    }

    Ok(lsn)
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use futures::StreamExt;
    use helios_core::memory::{Lsn, ScratchpadHit};
    use helios_core::permission::PermissionMode;
    use helios_core::testing::MockScratchpadPort;
    use helios_core::tool::{SessionSnapshot, ToolEvent};
    use helios_core::traits::{CancellationToken, ScratchpadPort};
    use jsonschema::Draft;
    use serde_json::json;
    use std::sync::Arc;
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

    fn with_scratchpad_mock(mut ctx: ToolCtx, sp: MockScratchpadPort) -> ToolCtx {
        ctx.scratchpad = Some(Arc::new(sp) as Arc<dyn ScratchpadPort>);
        ctx
    }

    async fn run_and_finish(tool: &Edit, input: serde_json::Value, ctx: ToolCtx) -> ToolResult {
        let mut stream = tool.run(input, ctx).await.expect("run ok");
        let mut events = Vec::new();
        while let Some(ev) = stream.next().await {
            events.push(ev);
        }
        assert!(matches!(events.first(), Some(ToolEvent::Started { .. })));
        match events.last() {
            Some(ToolEvent::Finished { result, .. }) => result.clone(),
            other => panic!("last event must be Finished, got {other:?}"),
        }
    }

    fn sample_lsn() -> Lsn {
        Lsn {
            wall_ms: 2_000,
            counter: 5,
        }
    }

    #[tokio::test]
    async fn test_edit_memory_first_hit() {
        let (_tmp, ctx) = temp_ctx().await;
        let sp = MockScratchpadPort::builder()
            .push_edit(Ok(sample_lsn()))
            .build();
        let ctx = with_scratchpad_mock(ctx, sp);

        let result = run_and_finish(
            &Edit,
            json!({"path": "f.txt", "old_string": "a", "new_string": "b"}),
            ctx,
        )
        .await;
        assert!(!result.is_error, "got {result:?}");
        assert_eq!(result.output["lsn"]["wall_ms"], 2_000);
        assert_eq!(result.output["lsn"]["counter"], 5);
    }

    /// Inline `ScratchpadPort` that returns `EditOldStringNotFound` directly —
    /// the canonical `MockScratchpadPort` collapses all `EditErr` into
    /// `MemoryError`, so we need a purpose-built adapter to exercise the
    /// canonical error path faithfully.
    struct EditNotFoundScratchpad;

    #[async_trait]
    impl ScratchpadPort for EditNotFoundScratchpad {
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
            Err(HeliosError::Tool(ToolError::EditOldStringNotFound))
        }
        async fn grep(&self, _pattern: &str, _k: usize) -> HeliosResult<Vec<ScratchpadHit>> {
            Ok(vec![])
        }
        async fn ls(&self, _prefix: Option<&str>) -> HeliosResult<Vec<String>> {
            Ok(vec![])
        }
    }

    #[tokio::test]
    async fn test_edit_old_string_not_found_bubbles() {
        let (_tmp, mut ctx) = temp_ctx().await;
        ctx.scratchpad = Some(Arc::new(EditNotFoundScratchpad) as Arc<dyn ScratchpadPort>);

        let result = run_and_finish(
            &Edit,
            json!({"path": "f.txt", "old_string": "missing", "new_string": "present"}),
            ctx,
        )
        .await;
        assert!(result.is_error, "expected error, got {result:?}");
        let err_msg = result.output["error"].as_str().expect("err");
        assert!(
            err_msg.contains("edit old_string not found"),
            "must surface EditOldStringNotFound, got: {err_msg}"
        );
    }

    #[tokio::test]
    async fn test_edit_fs_fallback() {
        let (_tmp, ctx) = temp_ctx().await;
        tokio::fs::write(ctx.cwd.join("f.txt"), "hello world\n")
            .await
            .expect("write file");
        let sp = MockScratchpadPort::builder()
            .push_edit(Ok(sample_lsn()))
            .build();
        let ctx = with_scratchpad_mock(ctx.clone(), sp);
        let cwd = ctx.cwd.clone();

        let result = run_and_finish(
            &Edit,
            json!({"path": "f.txt", "old_string": "world", "new_string": "planet"}),
            ctx,
        )
        .await;
        assert!(!result.is_error, "got {result:?}");
        // Best-effort mirror patched the file on disk too.
        let on_disk = tokio::fs::read_to_string(cwd.join("f.txt"))
            .await
            .expect("file exists");
        assert_eq!(on_disk, "hello planet\n");
    }

    #[tokio::test]
    async fn test_edit_replace_all_forwarded_to_port() {
        let (_tmp, ctx) = temp_ctx().await;
        let sp = MockScratchpadPort::builder()
            .push_edit(Ok(sample_lsn()))
            .build();
        let handle = sp.clone();
        let ctx = with_scratchpad_mock(ctx, sp);

        let result = run_and_finish(
            &Edit,
            json!({"path": "f.txt", "old_string": "x", "new_string": "y", "replace_all": true}),
            ctx,
        )
        .await;
        assert!(!result.is_error, "got {result:?}");
        let (path, old, new, replace_all) = handle.last_edit_args().expect("edit was called");
        assert_eq!(path, "f.txt");
        assert_eq!(old, "x");
        assert_eq!(new, "y");
        assert!(replace_all, "port must observe replace_all=true");
    }

    #[tokio::test]
    async fn test_edit_replace_all_false_default() {
        let (_tmp, ctx) = temp_ctx().await;
        let sp = MockScratchpadPort::builder()
            .push_edit(Ok(sample_lsn()))
            .build();
        let handle = sp.clone();
        let ctx = with_scratchpad_mock(ctx, sp);

        // Omit replace_all entirely — the default must be false.
        let result = run_and_finish(
            &Edit,
            json!({"path": "f.txt", "old_string": "x", "new_string": "y"}),
            ctx,
        )
        .await;
        assert!(!result.is_error, "got {result:?}");
        let (_, _, _, replace_all) = handle.last_edit_args().expect("edit was called");
        assert!(!replace_all, "default must be replace_all=false");
    }

    #[tokio::test]
    async fn test_edit_traversal_rejected() {
        let (_tmp, ctx) = temp_ctx().await;
        let sp = MockScratchpadPort::builder().build();
        let handle = sp.clone();
        let ctx = with_scratchpad_mock(ctx, sp);

        let result = run_and_finish(
            &Edit,
            json!({"path": "../x", "old_string": "a", "new_string": "b"}),
            ctx,
        )
        .await;
        assert!(result.is_error, "traversal must error");
        let err_msg = result.output["error"].as_str().expect("err");
        assert!(err_msg.contains("path escape"), "got: {err_msg}");
        // Threat T-04-03-01: scratchpad.edit MUST NOT have been called.
        assert_eq!(
            handle.call_count(),
            0,
            "path defense MUST run before scratchpad"
        );
    }

    #[test]
    fn test_edit_documents_dispatcher_validation_invariant() {
        let schema_val = Edit.schema().input_schema;
        let compiled = jsonschema::options()
            .with_draft(Draft::Draft7)
            .build(&schema_val);
        assert!(compiled.is_ok(), "Edit schema must compile as draft-07");

        crate::schema::validate(
            crate::schema::schema_edit(),
            &json!({"path": "x", "old_string": "a", "new_string": "b"}),
        )
        .expect("valid input");

        let err = crate::schema::validate(
            crate::schema::schema_edit(),
            &json!({"path": "x", "old_string": "a"}),
        )
        .expect_err("missing new_string must fail");
        assert!(matches!(
            err,
            HeliosError::Tool(ToolError::SchemaInvalid { .. })
        ));
    }

    #[test]
    fn test_edit_is_not_concurrency_safe_and_not_read_only() {
        assert!(!Edit.is_concurrency_safe(&serde_json::Value::Null));
        assert!(!Edit.is_read_only(&serde_json::Value::Null));
    }
}
