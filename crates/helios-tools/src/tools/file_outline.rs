//! `FileOutline` tool — produce a symbol outline for a source file.
//!
//! Schema: `{path}` — a single path string, relative to `ctx.cwd`.
//!
//! Behavior:
//! 1. Resolve the path via [`crate::path::resolve_under`].
//! 2. Memory-first: if `ctx.scratchpad` is `Some(port)`, attempt
//!    `port.read(path)`. On hit use that content; on miss fall through to FS.
//! 3. Read file content from the filesystem if scratchpad miss or absent.
//! 4. Call [`ParserRegistry::outline_async`] (CPU-bound, spawned via
//!    `spawn_blocking`) to produce the [`Outline`].
//! 5. Serialize the outline as `{language, symbols: [...]}` into
//!    `ToolResult.output`.
//!
//! The `ParserRegistry` is constructed once per process via a
//! `OnceLock<Arc<ParserRegistry>>` static, matching the `OnceLock<Validator>`
//! pattern used by `crate::schema`.

use std::sync::{Arc, OnceLock};

use async_trait::async_trait;
use futures::stream::{self, BoxStream};
use helios_core::error::{HeliosError, HeliosResult, ToolError};
use helios_core::tool::{ToolCtx, ToolEvent, ToolResult, ToolSchema};
use helios_core::traits::Tool;
use helios_treesitter::ParserRegistry;
use serde::Deserialize;

use crate::path::resolve_under;

// ---------------------------------------------------------------------------
// Static registry
// ---------------------------------------------------------------------------

static REGISTRY: OnceLock<Arc<ParserRegistry>> = OnceLock::new();

/// Return the process-global [`ParserRegistry`], constructing it on first call.
fn registry() -> Arc<ParserRegistry> {
    Arc::clone(REGISTRY.get_or_init(|| Arc::new(ParserRegistry::new())))
}

// ---------------------------------------------------------------------------
// Input shape
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct FileOutlineInput {
    path: String,
}

// ---------------------------------------------------------------------------
// Tool
// ---------------------------------------------------------------------------

/// `FileOutline` tool — returns the symbol outline for a source file.
///
/// Input: `{"path": "<relative-or-absolute>"}`.
/// Output: `{"language": "...", "symbols": [...]}`.
pub struct FileOutline;

#[async_trait]
impl Tool for FileOutline {
    #[allow(clippy::unnecessary_literal_bound)]
    fn name(&self) -> &str {
        "FileOutline"
    }

    fn schema(&self) -> ToolSchema {
        ToolSchema {
            name: "FileOutline".into(),
            description: "Return the symbol outline (functions, classes, methods, …) for a \
                          source file. Language is auto-detected by extension. Memory-first \
                          via scratchpad; filesystem fallback."
                .into(),
            input_schema: serde_json::from_str(crate::schema::SCHEMA_FILE_OUTLINE_SRC)
                .expect("SCHEMA_FILE_OUTLINE_SRC must be valid JSON"),
        }
    }

    fn is_concurrency_safe(&self, _input: &serde_json::Value) -> bool {
        true
    }

    fn is_read_only(&self, _input: &serde_json::Value) -> bool {
        true
    }

    async fn run(
        &self,
        input: serde_json::Value,
        ctx: ToolCtx,
    ) -> HeliosResult<BoxStream<'static, ToolEvent>> {
        let call_id = ctx.call_id.unwrap_or_default();
        let started = ToolEvent::Started { call_id };

        let finished = match file_outline_body(input, &ctx).await {
            Ok(output) => ToolEvent::Finished {
                call_id,
                result: ToolResult {
                    call_id,
                    is_error: false,
                    output,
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

async fn file_outline_body(
    input: serde_json::Value,
    ctx: &ToolCtx,
) -> HeliosResult<serde_json::Value> {
    let args: FileOutlineInput = serde_json::from_value(input).map_err(|e| {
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

    // CPU-bound parse via spawn_blocking
    let path_buf = resolved;
    let outline = registry()
        .outline_async(path_buf, content)
        .await
        .map_err(|e| HeliosError::Tool(ToolError::MemoryError(e.to_string())))?;

    Ok(serde_json::json!({
        "language": outline.language.as_str(),
        "symbols": outline.symbols,
    }))
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use futures::StreamExt;
    use helios_core::id::SessionId;
    use helios_core::permission::PermissionMode;
    use helios_core::testing::MockScratchpadPort;
    use helios_core::tool::{SessionSnapshot, ToolEvent};
    use helios_core::traits::{CancellationToken, ScratchpadPort};
    use serde_json::json;
    use tempfile::TempDir;

    async fn temp_ctx() -> (TempDir, ToolCtx) {
        let tmp = TempDir::new().expect("tempdir");
        let cwd = tokio::fs::canonicalize(tmp.path())
            .await
            .expect("canonicalize tempdir");
        let session = SessionSnapshot {
            id: SessionId::new(),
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

    async fn run_and_finish(
        tool: &FileOutline,
        input: serde_json::Value,
        ctx: ToolCtx,
    ) -> ToolResult {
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
    async fn test_file_outline_rust_from_filesystem() {
        let (tmp, ctx) = temp_ctx().await;
        let src = "fn alpha() {}\nfn beta() {}\n";
        tokio::fs::write(tmp.path().join("lib.rs"), src)
            .await
            .expect("write file");

        let result = run_and_finish(&FileOutline, json!({"path": "lib.rs"}), ctx).await;
        assert!(!result.is_error, "expected success, got {result:?}");
        let lang = result.output["language"].as_str().expect("language key");
        assert_eq!(lang, "rust");
        let symbols = result.output["symbols"].as_array().expect("symbols array");
        assert!(!symbols.is_empty(), "must find at least one symbol");
    }

    #[tokio::test]
    async fn test_file_outline_memory_first_hit() {
        let (_tmp, ctx) = temp_ctx().await;
        let src = "fn from_memory() {}\n";
        let sp = MockScratchpadPort::builder()
            .push_read(Ok(Some(src.into())))
            .build();
        let ctx = with_scratchpad(ctx, sp);

        // Path "mem.rs" doesn't exist on disk — must come from scratchpad.
        let result = run_and_finish(&FileOutline, json!({"path": "mem.rs"}), ctx).await;
        assert!(!result.is_error, "expected success, got {result:?}");
        let lang = result.output["language"].as_str().expect("language key");
        assert_eq!(lang, "rust");
        let symbols = result.output["symbols"].as_array().expect("symbols array");
        assert!(!symbols.is_empty(), "must outline from scratchpad content");
    }

    #[tokio::test]
    async fn test_file_outline_plaintext_fallback_unknown_ext() {
        let (tmp, ctx) = temp_ctx().await;
        tokio::fs::write(tmp.path().join("data.xyz_unknown"), "some text\n")
            .await
            .expect("write file");

        let result = run_and_finish(&FileOutline, json!({"path": "data.xyz_unknown"}), ctx).await;
        assert!(!result.is_error, "expected success, got {result:?}");
        let lang = result.output["language"].as_str().expect("language key");
        assert_eq!(lang, "plaintext");
    }

    #[tokio::test]
    async fn test_file_outline_rejects_path_traversal() {
        let (_tmp, ctx) = temp_ctx().await;
        let result = run_and_finish(&FileOutline, json!({"path": "../etc/passwd"}), ctx).await;
        assert!(result.is_error, "traversal must error");
        let err = result.output["error"].as_str().expect("error string");
        assert!(
            err.contains("path escape"),
            "must mention path escape: {err}"
        );
    }

    #[tokio::test]
    async fn test_file_outline_lifecycle_started_then_finished() {
        let (tmp, ctx) = temp_ctx().await;
        tokio::fs::write(tmp.path().join("x.rs"), "fn x() {}\n")
            .await
            .expect("write");
        let mut stream = FileOutline
            .run(json!({"path": "x.rs"}), ctx)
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
