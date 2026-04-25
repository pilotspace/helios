//! `ArtifactDiff` tool — computes structured diff hunks between two artifact versions.
//!
//! Read-only and concurrency-safe. Delegates to [`crate::diff::diff_lines`] for
//! the actual line-level diff computation. Produces a structured JSON response
//! with hunks and stats suitable for per-hunk accept/reject UI in Phase 8.
//!
//! # Schema validation
//!
//! The artifact dispatcher does not pre-validate artifact tool inputs. The tool
//! self-validates using [`crate::schema::schema_artifact_diff`] and returns
//! `{"error": "schema_invalid", "detail": ...}` on failure via the
//! [`synthetic_error_stream`] helper.

use std::str::FromStr;
use std::sync::Arc;

use async_trait::async_trait;
use futures::stream::{self, BoxStream};
use helios_core::error::HeliosResult;
use helios_core::id::ToolCallId;
use helios_core::tool::{ToolCtx, ToolEvent, ToolResult, ToolSchema};
use helios_core::traits::Tool;
use serde_json::json;

use crate::port::ArtifactPort;
use crate::types::{ArtifactId, DiffOp, VersionId};

/// `ArtifactDiff` — compute structured diff hunks between two artifact versions.
///
/// Holds an `Arc<dyn ArtifactPort>` for fetching version content. The diff
/// computation itself is pure (no I/O beyond the two `get_version_content`
/// calls), so the tool is both read-only and concurrency-safe.
pub struct ArtifactDiff {
    /// Storage port for artifact version content retrieval.
    port: Arc<dyn ArtifactPort>,
}

impl ArtifactDiff {
    /// Create a new `ArtifactDiff` tool backed by the given port.
    #[must_use]
    pub fn new(port: Arc<dyn ArtifactPort>) -> Self {
        Self { port }
    }
}

/// Build an error stream with `Started` + `Finished(is_error=true)` lifecycle.
///
/// Used for schema validation failures where we need to return a well-formed
/// stream rather than an `Err` from `Tool::run`. Produces the canonical
/// `{"error": "<error>", "detail": "<detail>"}` shape expected by the agent
/// loop's error handling.
fn synthetic_error_stream(
    call_id: ToolCallId,
    error: &str,
    detail: &str,
) -> BoxStream<'static, ToolEvent> {
    let started = ToolEvent::Started { call_id };
    let finished = ToolEvent::Finished {
        call_id,
        result: ToolResult {
            call_id,
            is_error: true,
            output: json!({ "error": error, "detail": detail }),
        },
    };
    Box::pin(stream::iter(vec![started, finished]))
}

#[async_trait]
impl Tool for ArtifactDiff {
    #[allow(clippy::unnecessary_literal_bound)]
    fn name(&self) -> &str {
        "ArtifactDiff"
    }

    fn schema(&self) -> ToolSchema {
        ToolSchema {
            name: "ArtifactDiff".into(),
            description:
                "Compute diff between two versions of an artifact. Returns structured hunks \
                 for per-hunk accept/reject."
                    .into(),
            input_schema: serde_json::from_str(crate::schema::SCHEMA_ARTIFACT_DIFF_SRC)
                .expect("SCHEMA_ARTIFACT_DIFF_SRC must be valid JSON"),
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
        // R-03: production dispatch sets ctx.call_id; tests may not.
        let call_id = match ctx.call_id {
            Some(id) => id,
            None => ToolCallId::new(),
        };

        // Self-validate input against the ArtifactDiff JSON Schema.
        if let Err(e) = crate::schema::validate(crate::schema::schema_artifact_diff(), &input) {
            let detail = e.to_string();
            return Ok(synthetic_error_stream(call_id, "schema_invalid", &detail));
        }

        // Check cancellation before I/O.
        if ctx.cancel.is_cancelled() {
            return Ok(synthetic_error_stream(
                call_id,
                "cancelled",
                "tool cancelled before execution",
            ));
        }

        let started = ToolEvent::Started { call_id };
        let finished = match diff_body(&self.port, &input, call_id).await {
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

/// Execute the diff body: parse IDs, fetch content, compute hunks + stats.
///
/// Extracted from `Tool::run` to keep the method under clippy's line limit.
async fn diff_body(
    port: &Arc<dyn ArtifactPort>,
    input: &serde_json::Value,
    call_id: ToolCallId,
) -> Result<serde_json::Value, DiffBodyError> {
    let artifact_id_str = input["artifact_id"].as_str().unwrap_or_default();
    let from_version_str = input["from_version"].as_str().unwrap_or_default();
    let to_version_str = input["to_version"].as_str().unwrap_or_default();

    let artifact_id = ArtifactId::from_str(artifact_id_str)
        .map_err(|e| DiffBodyError::Parse(format!("invalid artifact_id: {e}")))?;
    let from_version = VersionId::from_str(from_version_str)
        .map_err(|e| DiffBodyError::Parse(format!("invalid from_version: {e}")))?;
    let to_version = VersionId::from_str(to_version_str)
        .map_err(|e| DiffBodyError::Parse(format!("invalid to_version: {e}")))?;

    // Suppress the unused-variable lint — call_id is threaded for future
    // progress-event usage.
    let _ = call_id;

    // Fetch both version contents from the port.
    let old_content = port
        .get_version_content(artifact_id, from_version)
        .await
        .map_err(|e| DiffBodyError::Port(e.to_string()))?;
    let new_content = port
        .get_version_content(artifact_id, to_version)
        .await
        .map_err(|e| DiffBodyError::Port(e.to_string()))?;

    // Compute line-level diff.
    let hunks = crate::diff::diff_lines(&old_content, &new_content);

    // Compute stats from hunks.
    let mut additions: u64 = 0;
    let mut deletions: u64 = 0;
    let mut unchanged: u64 = 0;

    for hunk in &hunks {
        match hunk.op {
            DiffOp::Insert => additions += u64::from(hunk.new_count),
            DiffOp::Delete => deletions += u64::from(hunk.old_count),
            DiffOp::Equal => unchanged += u64::from(hunk.old_count),
        }
    }

    // Serialize hunks to JSON.
    let hunks_json: Vec<serde_json::Value> = hunks
        .iter()
        .map(|h| {
            json!({
                "op": match h.op {
                    DiffOp::Insert => "insert",
                    DiffOp::Delete => "delete",
                    DiffOp::Equal => "equal",
                },
                "old_start": h.old_start,
                "old_count": h.old_count,
                "new_start": h.new_start,
                "new_count": h.new_count,
                "content": h.content,
            })
        })
        .collect();

    Ok(json!({
        "artifact_id": artifact_id.to_string(),
        "from_version": from_version.to_string(),
        "to_version": to_version.to_string(),
        "hunks": hunks_json,
        "stats": {
            "additions": additions,
            "deletions": deletions,
            "unchanged": unchanged,
        },
    }))
}

/// Internal error type for [`diff_body`]. Stringified into the `ToolResult`
/// output by `Tool::run`.
#[derive(Debug)]
enum DiffBodyError {
    /// ID parsing failure (`artifact_id`, `from_version`, `to_version`).
    Parse(String),
    /// Port call failure (`get_version_content`).
    Port(String),
}

impl std::fmt::Display for DiffBodyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Parse(msg) | Self::Port(msg) => f.write_str(msg),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use futures::StreamExt;
    use helios_core::id::SessionId;
    use helios_core::permission::PermissionMode;
    use helios_core::tool::{SessionSnapshot, ToolCtx, ToolEvent, ToolResult};
    use helios_core::traits::{CancellationToken, Tool};
    use serde_json::json;

    use crate::port::ArtifactPort;
    use crate::store::InMemoryArtifactStore;
    use crate::types::ArtifactKind;

    use super::ArtifactDiff;

    fn test_ctx() -> ToolCtx {
        let session = SessionSnapshot {
            id: SessionId::new(),
            cwd: std::path::PathBuf::from("/tmp"),
            permission_mode: PermissionMode::Default,
            depth: 0,
        };
        ToolCtx::for_test(session, CancellationToken::new())
    }

    async fn drain(tool: &ArtifactDiff, input: serde_json::Value, ctx: ToolCtx) -> ToolResult {
        let mut stream = tool.run(input, ctx).await.expect("run should not Err");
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

    #[test]
    fn test_diff_name_and_flags() {
        let port: Arc<dyn ArtifactPort> = Arc::new(InMemoryArtifactStore::new());
        let tool = ArtifactDiff::new(port);

        assert_eq!(tool.name(), "ArtifactDiff");
        assert!(tool.is_concurrency_safe(&serde_json::Value::Null));
        assert!(tool.is_read_only(&serde_json::Value::Null));
    }

    #[tokio::test]
    async fn test_diff_two_versions_returns_structured_hunks() {
        let port: Arc<dyn ArtifactPort> = Arc::new(InMemoryArtifactStore::new());
        let session_id = SessionId::new();

        let (art_id, v1_id) = port
            .create(
                session_id,
                ArtifactKind::Code,
                "test".into(),
                "hello\nworld\n".into(),
            )
            .await
            .expect("create");

        let (v2_id, _) = port
            .update(art_id, "hello\nrust\n".into(), Some("changed".into()))
            .await
            .expect("update");

        let tool = ArtifactDiff::new(port);
        let ctx = test_ctx();
        let result = drain(
            &tool,
            json!({
                "artifact_id": art_id.to_string(),
                "from_version": v1_id.to_string(),
                "to_version": v2_id.to_string(),
            }),
            ctx,
        )
        .await;

        assert!(!result.is_error, "expected success, got {result:?}");

        let output = &result.output;
        assert_eq!(output["artifact_id"].as_str().unwrap(), art_id.to_string());
        assert_eq!(output["from_version"].as_str().unwrap(), v1_id.to_string());
        assert_eq!(output["to_version"].as_str().unwrap(), v2_id.to_string());

        let hunks = output["hunks"].as_array().expect("hunks must be array");
        assert!(!hunks.is_empty(), "expected at least one hunk");

        // Should have a delete hunk for "world" and insert hunk for "rust"
        let has_delete = hunks
            .iter()
            .any(|h| h["op"] == "delete" && h["content"].as_str().unwrap_or("").contains("world"));
        let has_insert = hunks
            .iter()
            .any(|h| h["op"] == "insert" && h["content"].as_str().unwrap_or("").contains("rust"));
        assert!(
            has_delete,
            "expected delete hunk for 'world', got: {hunks:?}"
        );
        assert!(
            has_insert,
            "expected insert hunk for 'rust', got: {hunks:?}"
        );

        // Stats
        let stats = &output["stats"];
        assert!(
            stats["additions"].as_u64().unwrap_or(0) > 0,
            "expected additions > 0"
        );
        assert!(
            stats["deletions"].as_u64().unwrap_or(0) > 0,
            "expected deletions > 0"
        );
    }

    #[tokio::test]
    async fn test_diff_identical_versions_returns_empty_hunks() {
        let port: Arc<dyn ArtifactPort> = Arc::new(InMemoryArtifactStore::new());
        let session_id = SessionId::new();

        let (art_id, v1_id) = port
            .create(
                session_id,
                ArtifactKind::Code,
                "test".into(),
                "same content\n".into(),
            )
            .await
            .expect("create");

        // Diff v1 against itself — same content, empty hunks.
        let tool = ArtifactDiff::new(port);
        let ctx = test_ctx();
        let result = drain(
            &tool,
            json!({
                "artifact_id": art_id.to_string(),
                "from_version": v1_id.to_string(),
                "to_version": v1_id.to_string(),
            }),
            ctx,
        )
        .await;

        assert!(!result.is_error, "expected success, got {result:?}");

        let hunks = result.output["hunks"]
            .as_array()
            .expect("hunks must be array");
        assert!(
            hunks.is_empty(),
            "identical content should produce empty hunks, got: {hunks:?}"
        );

        let stats = &result.output["stats"];
        assert_eq!(stats["additions"].as_u64().unwrap_or(0), 0);
        assert_eq!(stats["deletions"].as_u64().unwrap_or(0), 0);
        assert_eq!(stats["unchanged"].as_u64().unwrap_or(0), 0);
    }

    #[tokio::test]
    async fn test_diff_nonexistent_artifact_returns_error() {
        let port: Arc<dyn ArtifactPort> = Arc::new(InMemoryArtifactStore::new());
        let tool = ArtifactDiff::new(port);
        let ctx = test_ctx();

        let fake_art = crate::types::ArtifactId::new();
        let fake_ver = crate::types::VersionId::new();

        let result = drain(
            &tool,
            json!({
                "artifact_id": fake_art.to_string(),
                "from_version": fake_ver.to_string(),
                "to_version": fake_ver.to_string(),
            }),
            ctx,
        )
        .await;

        assert!(result.is_error, "expected error for nonexistent artifact");
    }

    #[tokio::test]
    async fn test_diff_invalid_input_returns_schema_invalid_error() {
        let port: Arc<dyn ArtifactPort> = Arc::new(InMemoryArtifactStore::new());
        let tool = ArtifactDiff::new(port);
        let ctx = test_ctx();

        // Empty object — missing all required fields.
        let result = drain(&tool, json!({}), ctx).await;

        assert!(result.is_error, "expected schema_invalid error");
        assert_eq!(
            result.output["error"].as_str().unwrap(),
            "schema_invalid",
            "error field should be 'schema_invalid', got: {:?}",
            result.output
        );
        assert!(
            result.output["detail"].as_str().is_some(),
            "detail field should exist"
        );
    }
}
