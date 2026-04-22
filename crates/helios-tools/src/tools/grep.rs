//! `Grep` tool — memory-first (scratchpad hybrid recall) + ripgrep subprocess
//! for filesystem-scope search.
//!
//! Semantics per Phase 4 CONTEXT §D-06:
//!
//! - `path == None` → memory-first via `ctx.scratchpad.grep(pattern, k=20)`.
//! - `path == Some(_)` → `rg --json` subprocess. Absent `rg` binary surfaces
//!   [`ToolError::RipgrepNotFound`] with remediation hint.
//! - Three output modes — `"files"` (default, dedup+sort distinct paths),
//!   `"content"` (per-hit `{path, line, excerpt}`), `"count"` (`{total_hits}`).
//!
//! Dispatcher validation: input is schema-validated before `Tool::run` fires
//! per CONTEXT §D-03. Direct `Tool::run` invocation re-deserializes
//! defensively and surfaces [`ToolError::SchemaInvalid`] on shape mismatch.

use async_trait::async_trait;
use futures::stream::{self, BoxStream};
use helios_core::error::{HeliosError, HeliosResult, ToolError};
use helios_core::id::ToolCallId;
use helios_core::memory::ScratchpadHit;
use helios_core::tool::{ToolCtx, ToolEvent, ToolResult, ToolSchema};
use helios_core::traits::Tool;
use serde::Deserialize;
use serde_json::json;

use crate::path::resolve_under;

/// Default `k` passed to `ScratchpadPort::grep` when `path == None`. Matches
/// `lunaris::recipes::HeliosScratchpad` default top-k.
const DEFAULT_K: usize = 20;

#[derive(Deserialize)]
struct GrepInput {
    pattern: String,
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    glob: Option<String>,
    #[serde(default = "default_output_mode")]
    output_mode: String,
    #[serde(default, rename = "-A")]
    after: Option<u32>,
    #[serde(default, rename = "-B")]
    before: Option<u32>,
    #[serde(default, rename = "-C")]
    context_lines: Option<u32>,
    #[serde(default, rename = "-i")]
    case_insensitive: Option<bool>,
    #[serde(default = "default_line_numbers", rename = "-n")]
    line_numbers: bool,
}

fn default_output_mode() -> String {
    "files".to_string()
}
fn default_line_numbers() -> bool {
    true
}

/// `Grep` tool — memory-first scratchpad hybrid recall / `rg --json`
/// subprocess. See module docs.
pub struct Grep;

#[async_trait]
impl Tool for Grep {
    // Trait signature binds lifetime to &self; returning &'static str would not
    // type-check.
    #[allow(clippy::unnecessary_literal_bound)]
    fn name(&self) -> &str {
        "Grep"
    }

    fn schema(&self) -> ToolSchema {
        ToolSchema {
            name: "Grep".into(),
            description: "Search for a regex pattern. Memory-first via scratchpad hybrid recall \
                          when `path` is omitted; ripgrep subprocess when `path` is provided. \
                          Output modes: files (default, dedup+sort), content (per-hit), count."
                .into(),
            input_schema: serde_json::from_str(crate::schema::SCHEMA_GREP_SRC)
                .expect("SCHEMA_GREP_SRC must be valid JSON"),
        }
    }

    /// R-04: `Grep` is concurrency-safe — parallel greps over distinct
    /// patterns/paths do not race. Matches claude-code `GrepTool`.
    fn is_concurrency_safe(&self, _input: &serde_json::Value) -> bool {
        true
    }

    /// R-04: `Grep` is read-only — neither scratchpad nor FS state mutates.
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

        let finished = match grep_body(input, &ctx).await {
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
                    output: json!({ "error": e.to_string() }),
                },
            },
        };
        Ok(Box::pin(stream::iter(vec![started, finished])))
    }
}

async fn grep_body(input: serde_json::Value, ctx: &ToolCtx) -> HeliosResult<serde_json::Value> {
    let args: GrepInput = serde_json::from_value(input).map_err(|e| {
        HeliosError::Tool(ToolError::SchemaInvalid {
            detail: e.to_string(),
        })
    })?;

    // Path defense runs FIRST when a path is provided — threat T-04-04-03.
    let resolved_path = match &args.path {
        Some(p) => Some(resolve_under(&ctx.cwd, p).await?),
        None => None,
    };

    match resolved_path {
        None => grep_memory_first(&args, ctx).await,
        Some(resolved) => grep_ripgrep(&args, &resolved).await,
    }
}

// --- Memory-first branch ---------------------------------------------------

async fn grep_memory_first(args: &GrepInput, ctx: &ToolCtx) -> HeliosResult<serde_json::Value> {
    let sp = ctx.scratchpad.as_ref().ok_or_else(|| {
        HeliosError::Tool(ToolError::MemoryError(
            "Grep without `path` requires ctx.scratchpad to be populated".into(),
        ))
    })?;
    let hits = sp.grep(&args.pattern, DEFAULT_K).await?;
    Ok(format_hits(&args.output_mode, &hits))
}

fn format_hits(output_mode: &str, hits: &[ScratchpadHit]) -> serde_json::Value {
    match output_mode {
        "content" => {
            let items: Vec<serde_json::Value> = hits
                .iter()
                .map(|h| {
                    json!({
                        "path": h.path,
                        "line": h.line,
                        "excerpt": h.excerpt,
                    })
                })
                .collect();
            json!({ "content": items })
        },
        "count" => json!({ "total_hits": hits.len() }),
        // "files" (default) — dedup + sort distinct paths.
        _ => {
            let mut files: Vec<String> = hits.iter().map(|h| h.path.clone()).collect();
            files.sort();
            files.dedup();
            json!({ "files": files })
        },
    }
}

// --- Ripgrep subprocess branch --------------------------------------------

/// Minimal subset of the `rg --json` stream we care about — `match` messages.
/// Ripgrep emits one JSON object per line. We deserialize only the variants
/// we need and ignore the rest (`begin`, `end`, `summary`, `context`). The
/// untagged enum's fall-through `Other` arm swallows unknown variants.
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum RipgrepJsonMessage {
    Match {
        data: RipgrepMatchData,
    },
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
struct RipgrepMatchData {
    path: RipgrepText,
    line_number: Option<u32>,
    lines: RipgrepText,
}

#[derive(Deserialize)]
struct RipgrepText {
    #[serde(default)]
    text: Option<String>,
}

async fn grep_ripgrep(
    args: &GrepInput,
    resolved_path: &std::path::Path,
) -> HeliosResult<serde_json::Value> {
    grep_ripgrep_with_bin(args, resolved_path, "rg").await
}

/// Test-seam variant of [`grep_ripgrep`] — accepts the `rg` binary name so
/// unit tests can inject a non-existent name to exercise the
/// `RipgrepNotFound` branch without touching `PATH` (which is process-wide
/// and breaks under `#![forbid(unsafe_code)]` on modern Rust editions).
async fn grep_ripgrep_with_bin(
    args: &GrepInput,
    resolved_path: &std::path::Path,
    bin: &str,
) -> HeliosResult<serde_json::Value> {
    use tokio::io::AsyncBufReadExt as _;
    use tokio::process::Command;

    // Detect rg binary; fail fast with remediation hint (threat T-04-04-05).
    if which::which(bin).is_err() {
        return Err(HeliosError::Tool(ToolError::RipgrepNotFound));
    }

    let mut cmd = Command::new(bin);
    cmd.arg("--json");
    if args.line_numbers {
        cmd.arg("-n");
    }
    if args.case_insensitive.unwrap_or(false) {
        cmd.arg("-i");
    }
    if let Some(g) = &args.glob {
        cmd.arg("--glob").arg(g);
    }
    if let Some(n) = args.after {
        cmd.arg("-A").arg(n.to_string());
    }
    if let Some(n) = args.before {
        cmd.arg("-B").arg(n.to_string());
    }
    if let Some(n) = args.context_lines {
        cmd.arg("-C").arg(n.to_string());
    }
    cmd.arg(&args.pattern);
    cmd.arg(resolved_path);

    cmd.stdout(std::process::Stdio::piped());
    cmd.stderr(std::process::Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| HeliosError::Tool(ToolError::IoError(e)))?;

    let stdout = child.stdout.take().ok_or_else(|| {
        HeliosError::Memory(helios_core::error::MemoryError("rg stdout absent".into()))
    })?;

    let reader = tokio::io::BufReader::new(stdout);
    let mut lines = reader.lines();

    let mut hits: Vec<ScratchpadHit> = Vec::new();
    while let Some(line) = lines
        .next_line()
        .await
        .map_err(|e| HeliosError::Tool(ToolError::IoError(e)))?
    {
        match serde_json::from_str::<RipgrepJsonMessage>(&line) {
            Ok(RipgrepJsonMessage::Match { data }) => {
                hits.push(ScratchpadHit {
                    path: data.path.text.unwrap_or_default(),
                    score: 1.0,
                    line: data.line_number,
                    excerpt: data.lines.text.unwrap_or_default().trim_end().to_string(),
                });
            },
            // Non-match messages (`begin`, `end`, `summary`, `context`) are
            // intentionally ignored — we only model match records.
            Ok(RipgrepJsonMessage::Other) | Err(_) => {},
        }
    }

    let status = child
        .wait()
        .await
        .map_err(|e| HeliosError::Tool(ToolError::IoError(e)))?;

    // Per CONTEXT §D-06: exit 0 (matches) and exit 1 (no matches) are both
    // success; anything else with stderr is an IoError.
    let code = status.code().unwrap_or(-1);
    if code != 0 && code != 1 {
        // Best-effort stderr capture for diagnostics.
        let mut stderr_buf = String::new();
        if let Some(mut se) = child.stderr.take() {
            use tokio::io::AsyncReadExt as _;
            let _ = se.read_to_string(&mut stderr_buf).await;
        }
        return Err(HeliosError::Tool(ToolError::IoError(
            std::io::Error::other(format!("rg exited with code {code}: {stderr_buf}")),
        )));
    }

    Ok(format_hits(&args.output_mode, &hits))
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::StreamExt;
    use helios_core::permission::PermissionMode;
    use helios_core::testing::MockScratchpadPort;
    use helios_core::tool::SessionSnapshot;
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

    async fn run_and_finish(input: serde_json::Value, ctx: ToolCtx) -> ToolResult {
        let mut stream = Grep.run(input, ctx).await.expect("run ok");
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

    fn hit(path: &str, line: Option<u32>, excerpt: &str) -> ScratchpadHit {
        ScratchpadHit {
            path: path.into(),
            score: 1.0,
            line,
            excerpt: excerpt.into(),
        }
    }

    #[tokio::test]
    async fn test_grep_memory_first_path_none_files_mode() {
        let (_tmp, ctx) = temp_ctx().await;
        let sp = MockScratchpadPort::builder()
            .push_grep(Ok(vec![
                hit("a", Some(10), "TODO alpha"),
                hit("a", Some(20), "TODO second"),
                hit("b", Some(5), "TODO beta"),
            ]))
            .build();
        let ctx = with_scratchpad(ctx, sp);

        let result = run_and_finish(json!({"pattern": "TODO"}), ctx).await;
        assert!(!result.is_error, "got {result:?}");
        let files = result.output["files"].as_array().expect("files array");
        let files: Vec<&str> = files.iter().map(|v| v.as_str().unwrap()).collect();
        assert_eq!(files, vec!["a", "b"], "dedup + sort");
    }

    #[tokio::test]
    async fn test_grep_memory_first_content_mode() {
        let (_tmp, ctx) = temp_ctx().await;
        let sp = MockScratchpadPort::builder()
            .push_grep(Ok(vec![
                hit("a", Some(10), "TODO alpha"),
                hit("b", Some(5), "TODO beta"),
            ]))
            .build();
        let ctx = with_scratchpad(ctx, sp);

        let result =
            run_and_finish(json!({"pattern": "TODO", "output_mode": "content"}), ctx).await;
        assert!(!result.is_error, "got {result:?}");
        let content = result.output["content"].as_array().expect("content array");
        assert_eq!(content.len(), 2);
        assert_eq!(content[0]["path"], "a");
        assert_eq!(content[0]["line"], 10);
        assert_eq!(content[0]["excerpt"], "TODO alpha");
        assert_eq!(content[1]["path"], "b");
    }

    #[tokio::test]
    async fn test_grep_memory_first_count_mode() {
        let (_tmp, ctx) = temp_ctx().await;
        let sp = MockScratchpadPort::builder()
            .push_grep(Ok(vec![
                hit("a", None, "x"),
                hit("b", None, "x"),
                hit("c", None, "x"),
                hit("d", None, "x"),
                hit("e", None, "x"),
            ]))
            .build();
        let ctx = with_scratchpad(ctx, sp);

        let result = run_and_finish(json!({"pattern": "x", "output_mode": "count"}), ctx).await;
        assert!(!result.is_error);
        assert_eq!(result.output["total_hits"], 5);
    }

    #[tokio::test]
    async fn test_grep_path_some_ripgrep_subprocess() {
        // Only run when the HELIOS_RIPGREP_INTEGRATION flag is set AND rg is
        // installed. Otherwise skip with a WARN so the happy path is
        // exercised in CI where rg is available, without false-failing on
        // dev boxes without ripgrep.
        if std::env::var("HELIOS_RIPGREP_INTEGRATION").ok().as_deref() != Some("1") {
            eprintln!("skip: set HELIOS_RIPGREP_INTEGRATION=1 to run this test");
            return;
        }
        if which::which("rg").is_err() {
            eprintln!("skip: rg not on PATH");
            return;
        }
        let (_tmp, ctx) = temp_ctx().await;
        tokio::fs::write(ctx.cwd.join("a.txt"), "TODO one\nother\n")
            .await
            .expect("write a");
        tokio::fs::write(ctx.cwd.join("b.txt"), "TODO two\n")
            .await
            .expect("write b");

        let result = run_and_finish(
            json!({"pattern": "TODO", "path": ".", "output_mode": "count"}),
            ctx,
        )
        .await;
        assert!(!result.is_error, "got {result:?}");
        let n = result.output["total_hits"].as_u64().expect("count");
        assert!(n >= 2, "expected >=2 hits, got {n}");
    }

    #[tokio::test]
    async fn test_grep_ripgrep_not_found_errors() {
        // Directly exercise the helper with a binary name that cannot
        // possibly exist on PATH. This avoids env mutation (blocked by
        // #![forbid(unsafe_code)] in modern Rust editions) and proves the
        // RipgrepNotFound branch surfaces when `which` fails.
        let tmp = TempDir::new().expect("tempdir");
        let resolved = tmp.path().to_path_buf();
        let bogus = "helios-test-nonexistent-rg-binary-zzzzzzz";
        // Sanity: `which` must not resolve our bogus name; if it does, the
        // host has something absurd going on — skip rather than false-pass.
        if which::which(bogus).is_ok() {
            eprintln!("skip: bogus binary name unexpectedly resolved on PATH");
            return;
        }
        let err = grep_ripgrep_with_bin(
            &GrepInput {
                pattern: "x".into(),
                path: Some(".".into()),
                glob: None,
                output_mode: "files".into(),
                after: None,
                before: None,
                context_lines: None,
                case_insensitive: None,
                line_numbers: true,
            },
            &resolved,
            bogus,
        )
        .await;
        match err {
            Err(HeliosError::Tool(ToolError::RipgrepNotFound)) => {},
            other => panic!("expected RipgrepNotFound, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn test_grep_path_traversal_rejected() {
        let (_tmp, ctx) = temp_ctx().await;
        // No scratchpad — resolve_under must reject before any I/O.
        let result = run_and_finish(json!({"pattern": "x", "path": "../etc"}), ctx).await;
        assert!(result.is_error, "traversal must error, got {result:?}");
        let err_msg = result.output["error"].as_str().expect("error string");
        assert!(
            err_msg.contains("path escape"),
            "must mention path escape, got: {err_msg}"
        );
    }

    #[test]
    fn test_grep_documents_dispatcher_validation_invariant() {
        // Schema compiles as draft-07.
        let schema_val = Grep.schema().input_schema;
        let compiled = jsonschema::options()
            .with_draft(Draft::Draft7)
            .build(&schema_val);
        assert!(compiled.is_ok(), "Grep schema must compile as draft-07");

        // Valid input passes centralized validate.
        crate::schema::validate(crate::schema::schema_grep(), &json!({"pattern": "TODO"}))
            .expect("valid input must pass");

        // Invalid input (bogus output_mode + empty pattern) surfaces SchemaInvalid.
        let bad = json!({"pattern": "", "output_mode": "weird"});
        let err = crate::schema::validate(crate::schema::schema_grep(), &bad)
            .expect_err("bad output_mode must fail");
        assert!(
            matches!(err, HeliosError::Tool(ToolError::SchemaInvalid { .. })),
            "expected SchemaInvalid, got {err:?}"
        );
    }

    #[test]
    fn test_grep_is_concurrency_safe_and_read_only() {
        // R-04: Grep parity with claude-code GrepTool — both true.
        assert!(Grep.is_concurrency_safe(&serde_json::Value::Null));
        assert!(Grep.is_read_only(&serde_json::Value::Null));
    }
}
