//! `Read` tool — memory-first file read with `cat -n` style output.
//!
//! Schema + semantics per Phase 4 CONTEXT §D-04:
//!
//! 1. Resolve input path via [`crate::path::resolve_under`] (5-stage defense).
//! 2. Memory-first: if `ctx.scratchpad` is `Some(port)`, consult
//!    `port.read(path)`. `Some(content)` — use it; `None` — fall through.
//! 3. Filesystem fallback: `tokio::fs::read_to_string(resolved)`.
//! 4. Render as `cat -n`: `"{num}\t{line}\n"` per line, 1-based line numbers,
//!    sliced by `offset..offset+limit` (1-based offset, default 1; limit
//!    default 2000, maximum `100_000` per schema).
//! 5. Cap each line at 2000 chars; append `...[truncated]` when truncated.
//!
//! Dispatcher validation: input is schema-validated before `Tool::run` fires
//! per CONTEXT §D-03. Direct `Tool::run` invocation (tests / custom
//! dispatchers) is the caller's responsibility to validate — the body
//! re-deserializes defensively and surfaces [`ToolError::SchemaInvalid`] on
//! shape mismatch.

use std::fmt::Write as _;

use async_trait::async_trait;
use futures::stream::{self, BoxStream};
use helios_core::error::{HeliosError, HeliosResult, ToolError};
use helios_core::id::ToolCallId;
use helios_core::tool::{ToolCtx, ToolEvent, ToolResult, ToolSchema};
use helios_core::traits::Tool;
use serde::Deserialize;

use crate::path::resolve_under;

/// Per-line character cap (CONTEXT §D-04 — claude-code parity).
const MAX_LINE_CHARS: usize = 2000;
/// Ellipsis marker appended when a line exceeds [`MAX_LINE_CHARS`].
const TRUNCATION_MARKER: &str = "...[truncated]";

#[derive(Deserialize)]
struct ReadInput {
    path: String,
    #[serde(default = "default_offset")]
    offset: u32,
    #[serde(default = "default_limit")]
    limit: u32,
}

fn default_offset() -> u32 {
    1
}
fn default_limit() -> u32 {
    2000
}

/// `Read` tool — memory-first file read with `cat -n` output. See module docs.
pub struct Read;

#[async_trait]
impl Tool for Read {
    // Trait signature binds lifetime to &self; returning &'static str would not
    // type-check against the trait.
    #[allow(clippy::unnecessary_literal_bound)]
    fn name(&self) -> &str {
        "Read"
    }

    fn schema(&self) -> ToolSchema {
        ToolSchema {
            name: "Read".into(),
            description:
                "Read a file's content. Memory-first via scratchpad; filesystem fallback. \
                 1-based line offset; default limit 2000 lines; 2000-char per-line cap."
                    .into(),
            input_schema: serde_json::from_str(crate::schema::SCHEMA_READ_SRC)
                .expect("SCHEMA_READ_SRC must be valid JSON"),
        }
    }

    /// R-04: `Read` is concurrency-safe — scratchpad reads are pure MVCC
    /// snapshots; filesystem reads do not mutate. Matches claude-code
    /// `FileReadTool.isConcurrencySafe -> true`.
    fn is_concurrency_safe(&self, _input: &serde_json::Value) -> bool {
        true
    }

    /// R-04: `Read` never mutates external state. Matches claude-code
    /// `FileReadTool.isReadOnly -> true`.
    fn is_read_only(&self, _input: &serde_json::Value) -> bool {
        true
    }

    async fn run(
        &self,
        input: serde_json::Value,
        ctx: ToolCtx,
    ) -> HeliosResult<BoxStream<'static, ToolEvent>> {
        // R-03: production dispatch guarantees ctx.call_id = Some(_). Direct
        // invocation (tests) falls back to a fresh id.
        let call_id = match ctx.call_id {
            Some(id) => id,
            None => ToolCallId::new(),
        };
        let started = ToolEvent::Started { call_id };

        let finished = match read_body(input, &ctx).await {
            Ok(output_text) => ToolEvent::Finished {
                call_id,
                result: ToolResult {
                    call_id,
                    is_error: false,
                    output: serde_json::json!({ "content": output_text }),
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

async fn read_body(input: serde_json::Value, ctx: &ToolCtx) -> HeliosResult<String> {
    let args: ReadInput = serde_json::from_value(input).map_err(|e| {
        HeliosError::Tool(ToolError::SchemaInvalid {
            detail: e.to_string(),
        })
    })?;
    let resolved = resolve_under(&ctx.cwd, &args.path).await?;

    // Memory-first; FS fallback
    let content: String = if let Some(sp) = &ctx.scratchpad {
        match sp.read(&args.path).await? {
            Some(c) => c,
            None => tokio::fs::read_to_string(&resolved)
                .await
                .map_err(|e| HeliosError::Tool(ToolError::IoError(e)))?,
        }
    } else {
        tokio::fs::read_to_string(&resolved)
            .await
            .map_err(|e| HeliosError::Tool(ToolError::IoError(e)))?
    };

    // cat -n formatting with offset/limit slicing + per-line char cap
    let lines: Vec<&str> = content.lines().collect();
    let start = (args.offset.saturating_sub(1)) as usize;
    let end = start.saturating_add(args.limit as usize).min(lines.len());
    let slice = if start >= lines.len() {
        &[][..]
    } else {
        &lines[start..end]
    };

    let mut out = String::new();
    for (i, line) in slice.iter().enumerate() {
        let num = start + i + 1;
        if line.chars().count() > MAX_LINE_CHARS {
            let prefix: String = line.chars().take(MAX_LINE_CHARS).collect();
            writeln!(out, "{num}\t{prefix}{TRUNCATION_MARKER}")
                .expect("write to String never fails");
        } else {
            writeln!(out, "{num}\t{line}").expect("write to String never fails");
        }
    }
    Ok(out)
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

    async fn run_and_finish(tool: &Read, input: serde_json::Value, ctx: ToolCtx) -> ToolResult {
        let mut stream = tool.run(input, ctx).await.expect("run ok");
        let mut events = Vec::new();
        while let Some(ev) = stream.next().await {
            events.push(ev);
        }
        assert!(
            matches!(events.first(), Some(ToolEvent::Started { .. })),
            "first event must be Started, got {:?}",
            events.first()
        );
        match events.last() {
            Some(ToolEvent::Finished { result, .. }) => result.clone(),
            other => panic!("last event must be Finished, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn test_read_memory_first_hit() {
        let (_tmp, ctx) = temp_ctx().await;
        let sp = MockScratchpadPort::builder()
            .push_read(Ok(Some("line1\nline2\nline3".into())))
            .build();
        let ctx = with_scratchpad(ctx, sp);

        let result = run_and_finish(&Read, json!({"path": "f.txt"}), ctx).await;
        assert!(!result.is_error, "expected success, got {result:?}");
        let content = result.output["content"].as_str().expect("content string");
        assert_eq!(content, "1\tline1\n2\tline2\n3\tline3\n");
    }

    #[tokio::test]
    async fn test_read_fallback_to_filesystem() {
        let (_tmp, ctx) = temp_ctx().await;
        tokio::fs::write(ctx.cwd.join("f.txt"), "alpha\nbeta\n")
            .await
            .expect("write file");
        let sp = MockScratchpadPort::builder().push_read(Ok(None)).build();
        let ctx = with_scratchpad(ctx, sp);

        let result = run_and_finish(&Read, json!({"path": "f.txt"}), ctx).await;
        assert!(!result.is_error, "expected success, got {result:?}");
        let content = result.output["content"].as_str().expect("content string");
        assert_eq!(content, "1\talpha\n2\tbeta\n");
    }

    #[tokio::test]
    async fn test_read_offset_and_limit() {
        let (_tmp, ctx) = temp_ctx().await;
        let body: String = (1..=10)
            .map(|i| format!("line{i}"))
            .collect::<Vec<_>>()
            .join("\n");
        tokio::fs::write(ctx.cwd.join("f.txt"), &body)
            .await
            .expect("write file");
        // No scratchpad so read goes directly to FS — covers the None-scratchpad branch too.
        let result = run_and_finish(
            &Read,
            json!({"path": "f.txt", "offset": 3, "limit": 2}),
            ctx,
        )
        .await;
        assert!(!result.is_error, "expected success, got {result:?}");
        let content = result.output["content"].as_str().expect("content string");
        // Offset=3 (1-based) means start at line3, limit=2 → line3 + line4.
        assert_eq!(content, "3\tline3\n4\tline4\n");
    }

    #[tokio::test]
    async fn test_read_line_truncation_2000_chars() {
        let (_tmp, ctx) = temp_ctx().await;
        let long: String = "x".repeat(3000);
        let sp = MockScratchpadPort::builder()
            .push_read(Ok(Some(long.clone())))
            .build();
        let ctx = with_scratchpad(ctx, sp);

        let result = run_and_finish(&Read, json!({"path": "big.txt"}), ctx).await;
        assert!(!result.is_error);
        let content = result.output["content"].as_str().expect("content string");
        // Line number prefix `1\t` + 2000 chars + `...[truncated]\n`.
        assert!(content.starts_with("1\t"), "must start with line prefix");
        assert!(
            content.contains(TRUNCATION_MARKER),
            "must contain truncation marker, got first 80 chars: {}",
            &content[..content.len().min(80)]
        );
        // Count actual x's in the output — should be exactly 2000.
        let x_count = content.chars().filter(|c| *c == 'x').count();
        assert_eq!(x_count, MAX_LINE_CHARS, "must cap at {MAX_LINE_CHARS}");
    }

    #[tokio::test]
    async fn test_read_rejects_traversal() {
        let (_tmp, ctx) = temp_ctx().await;
        // No scratchpad needed — resolve_under rejects before any I/O.
        let result = run_and_finish(&Read, json!({"path": "../etc/passwd"}), ctx).await;
        assert!(result.is_error, "traversal must error, got {result:?}");
        let err_msg = result.output["error"].as_str().expect("error string");
        assert!(
            err_msg.contains("path escape"),
            "must mention path escape, got: {err_msg}"
        );
    }

    #[test]
    fn test_read_documents_dispatcher_validation_invariant() {
        // Schema compiles as draft-07.
        let schema_val = Read.schema().input_schema;
        let compiled = jsonschema::options()
            .with_draft(Draft::Draft7)
            .build(&schema_val);
        assert!(compiled.is_ok(), "Read schema must compile as draft-07");

        // Valid input passes centralized validate.
        let ok_input = json!({"path": "src/main.rs"});
        crate::schema::validate(crate::schema::schema_read(), &ok_input)
            .expect("valid input must pass");

        // Invalid input (missing required `path`) surfaces SchemaInvalid.
        let bad_input = json!({});
        let err = crate::schema::validate(crate::schema::schema_read(), &bad_input)
            .expect_err("missing path must fail");
        assert!(
            matches!(err, HeliosError::Tool(ToolError::SchemaInvalid { .. })),
            "expected SchemaInvalid, got {err:?}"
        );
    }

    #[test]
    fn test_read_is_concurrency_safe_and_read_only() {
        // R-04: Read parity with claude-code FileReadTool — both true.
        assert!(Read.is_concurrency_safe(&serde_json::Value::Null));
        assert!(Read.is_read_only(&serde_json::Value::Null));
    }

    #[tokio::test]
    async fn test_read_body_bubbles_memory_error_not_panic() {
        // Defense-in-depth: if scratchpad read errors, the body returns a
        // Finished with is_error=true — never panic, never return Err from
        // Tool::run (stream lifecycle must always emit Started+Finished).
        let (_tmp, ctx) = temp_ctx().await;
        let sp = MockScratchpadPort::builder()
            .push_read(Err(HeliosError::Tool(ToolError::MemoryError(
                "backend down".into(),
            ))))
            .build();
        let ctx = with_scratchpad(ctx, sp);
        let result = run_and_finish(&Read, json!({"path": "f.txt"}), ctx).await;
        assert!(result.is_error);
        assert!(
            result.output["error"]
                .as_str()
                .expect("error")
                .contains("backend down")
        );
    }

    #[tokio::test]
    async fn test_read_lifecycle_emits_started_then_finished() {
        let (_tmp, ctx) = temp_ctx().await;
        tokio::fs::write(ctx.cwd.join("f.txt"), "a\n")
            .await
            .unwrap();
        let _ = Lsn::default(); // import anchor so we don't warn unused.
        let mut stream = Read
            .run(json!({"path": "f.txt"}), ctx)
            .await
            .expect("run ok");
        let mut events = vec![];
        while let Some(ev) = stream.next().await {
            events.push(ev);
        }
        assert_eq!(events.len(), 2, "exactly Started + Finished");
        assert!(matches!(events[0], ToolEvent::Started { .. }));
        assert!(matches!(events[1], ToolEvent::Finished { .. }));
    }
}
