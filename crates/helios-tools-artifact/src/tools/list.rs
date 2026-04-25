//! `ArtifactList` tool implementation.
//!
//! Lists artifacts in a session with optional limit. Returns bounded
//! summaries (~4KB each) without full content. Concurrency-safe and
//! read-only per ATOOL-04.

use std::str::FromStr;
use std::sync::Arc;

use async_trait::async_trait;
use futures::stream::{self, BoxStream};
use helios_core::error::{HeliosError, HeliosResult, ToolError};
use helios_core::id::ToolCallId;
use helios_core::tool::{ToolCtx, ToolEvent, ToolResult, ToolSchema};
use helios_core::traits::Tool;
use serde_json::json;

use crate::port::ArtifactPort;
use crate::types::SessionId;

/// Default list limit when none is specified.
const DEFAULT_LIMIT: u32 = 20;

/// `ArtifactList` -- list artifacts in session/project with filters.
///
/// Returns summaries (bounded ~4KB). Does not return full content.
/// Concurrency-safe and read-only per ATOOL-04.
pub struct ArtifactList {
    /// Storage backend.
    port: Arc<dyn ArtifactPort>,
}

impl ArtifactList {
    /// Create a new `ArtifactList` tool backed by the given port.
    #[must_use]
    pub fn new(port: Arc<dyn ArtifactPort>) -> Self {
        Self { port }
    }
}

/// Build a synthetic `Started` -> `Finished(is_error=true)` stream for
/// dispatch-level errors (schema invalid, parse failures) that never
/// reached the port.
fn synthetic_error_stream(
    call_id: ToolCallId,
    error: &str,
    detail: &str,
) -> BoxStream<'static, ToolEvent> {
    let error = error.to_owned();
    let detail = detail.to_owned();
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
impl Tool for ArtifactList {
    #[allow(clippy::unnecessary_literal_bound)]
    fn name(&self) -> &str {
        "ArtifactList"
    }

    fn schema(&self) -> ToolSchema {
        ToolSchema {
            name: "ArtifactList".into(),
            description: "List artifacts in session/project with filters. Returns summaries \
                 (bounded ~4KB). Does not return full content."
                .into(),
            input_schema: serde_json::from_str(crate::schema::SCHEMA_ARTIFACT_LIST_SRC)
                .expect("SCHEMA_ARTIFACT_LIST_SRC must be valid JSON"),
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
        // R-03: production dispatch sets ctx.call_id = Some(_). Fallback for tests.
        let call_id = match ctx.call_id {
            Some(id) => id,
            None => ToolCallId::new(),
        };

        // Schema validation -- artifact tools self-validate because the
        // dispatcher only validates builtin tool names.
        if let Err(err) = crate::schema::validate(crate::schema::schema_artifact_list(), &input) {
            let detail = match err {
                HeliosError::Tool(ToolError::SchemaInvalid { detail }) => detail,
                other => other.to_string(),
            };
            return Ok(synthetic_error_stream(call_id, "schema_invalid", &detail));
        }

        // Check cancellation before port call.
        if ctx.cancel.is_cancelled() {
            return Ok(synthetic_error_stream(
                call_id,
                "cancelled",
                "tool execution cancelled before port call",
            ));
        }

        // Parse optional session_id. If absent, scope to current session
        // (T-06-03 threat mitigation: session-scoped access by default).
        let session_id =
            if let Some(sid_str) = input.get("session_id").and_then(serde_json::Value::as_str) {
                match SessionId::from_str(sid_str) {
                    Ok(id) => id,
                    Err(e) => {
                        return Ok(synthetic_error_stream(
                            call_id,
                            "parse_error",
                            &format!("invalid session_id: {e}"),
                        ));
                    },
                }
            } else {
                ctx.session.id
            };

        // Parse optional limit (default 20, capped at 100 by schema).
        let limit = input
            .get("limit")
            .and_then(serde_json::Value::as_u64)
            .map_or(DEFAULT_LIMIT, |v| {
                #[allow(clippy::cast_possible_truncation)]
                let clamped = v.min(100) as u32;
                clamped
            });

        // Call port.
        let port = Arc::clone(&self.port);
        match port.list(session_id, Some(limit)).await {
            Ok(summaries) => {
                let artifacts: Vec<serde_json::Value> = summaries
                    .iter()
                    .map(|s| {
                        json!({
                            "id": s.id.to_string(),
                            "title": s.title,
                            "kind": s.kind,
                            "version_count": s.version_count,
                            "latest_version_id": s.latest_version_id.to_string(),
                            "created_at": {
                                "wall_ms": s.created_at.wall_ms,
                                "counter": s.created_at.counter,
                                "node_id": s.created_at.node_id,
                            },
                            "updated_at": {
                                "wall_ms": s.updated_at.wall_ms,
                                "counter": s.updated_at.counter,
                                "node_id": s.updated_at.node_id,
                            },
                        })
                    })
                    .collect();

                let result_json = json!({
                    "artifacts": artifacts,
                    "count": artifacts.len(),
                });

                let events = vec![
                    ToolEvent::Started { call_id },
                    ToolEvent::Finished {
                        call_id,
                        result: ToolResult {
                            call_id,
                            is_error: false,
                            output: result_json,
                        },
                    },
                ];
                Ok(Box::pin(stream::iter(events)))
            },
            Err(e) => {
                let detail = e.to_string();
                Ok(synthetic_error_stream(call_id, "list_error", &detail))
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::InMemoryArtifactStore;
    use crate::types::ArtifactKind;
    use futures::StreamExt;
    use helios_core::permission::PermissionMode;
    use helios_core::tool::SessionSnapshot;
    use helios_core::traits::CancellationToken;
    use std::path::PathBuf;

    fn test_ctx_with_session(session_id: SessionId) -> ToolCtx {
        let session = SessionSnapshot {
            id: session_id,
            cwd: PathBuf::from("/tmp/helios-test"),
            permission_mode: PermissionMode::Default,
            depth: 0,
        };
        let mut ctx = ToolCtx::for_test(session, CancellationToken::new());
        ctx.call_id = Some(ToolCallId::new());
        ctx
    }

    #[test]
    fn test_list_name_and_flags() {
        let store = Arc::new(InMemoryArtifactStore::new());
        let tool = ArtifactList::new(store);
        assert_eq!(tool.name(), "ArtifactList");
        let dummy = json!({});
        assert!(tool.is_concurrency_safe(&dummy));
        assert!(tool.is_read_only(&dummy));
    }

    #[tokio::test]
    async fn test_list_empty_session() {
        let store = Arc::new(InMemoryArtifactStore::new());
        let session_id = SessionId::new();
        let tool = ArtifactList::new(store);
        let input = json!({});
        let ctx = test_ctx_with_session(session_id);

        let stream = tool.run(input, ctx).await.expect("run");
        let events: Vec<ToolEvent> = stream.collect().await;

        assert_eq!(events.len(), 2, "expected Started + Finished");
        match &events[1] {
            ToolEvent::Finished { result, .. } => {
                assert!(!result.is_error, "should not be error");
                let artifacts = result.output["artifacts"]
                    .as_array()
                    .expect("artifacts array");
                assert!(artifacts.is_empty());
                assert_eq!(result.output["count"], 0);
            },
            other => panic!("expected Finished, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn test_list_with_artifacts_returns_summaries() {
        let store = Arc::new(InMemoryArtifactStore::new());
        let session_id = SessionId::new();

        // Create 3 artifacts in this session.
        for i in 0..3 {
            store
                .create(
                    session_id,
                    ArtifactKind::Code,
                    format!("file-{i}.rs"),
                    format!("content {i}"),
                )
                .await
                .expect("create");
        }

        let tool = ArtifactList::new(store);
        // Pass session_id explicitly to test that path.
        let input = json!({ "session_id": session_id.to_string() });
        let ctx = test_ctx_with_session(session_id);

        let stream = tool.run(input, ctx).await.expect("run");
        let events: Vec<ToolEvent> = stream.collect().await;

        match &events[1] {
            ToolEvent::Finished { result, .. } => {
                assert!(!result.is_error, "should not be error");
                let artifacts = result.output["artifacts"]
                    .as_array()
                    .expect("artifacts array");
                assert_eq!(artifacts.len(), 3);
                assert_eq!(result.output["count"], 3);

                // Verify summaries contain expected fields but NOT content.
                let first = &artifacts[0];
                assert!(first.get("id").is_some(), "missing id");
                assert!(first.get("title").is_some(), "missing title");
                assert!(first.get("kind").is_some(), "missing kind");
                assert!(
                    first.get("version_count").is_some(),
                    "missing version_count"
                );
                assert!(
                    first.get("latest_version_id").is_some(),
                    "missing latest_version_id"
                );
                assert!(first.get("created_at").is_some(), "missing created_at");
                assert!(first.get("updated_at").is_some(), "missing updated_at");
                assert!(
                    first.get("content").is_none(),
                    "summaries must NOT include content"
                );
            },
            other => panic!("expected Finished, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn test_list_respects_limit() {
        let store = Arc::new(InMemoryArtifactStore::new());
        let session_id = SessionId::new();

        // Create 5 artifacts.
        for i in 0..5 {
            store
                .create(
                    session_id,
                    ArtifactKind::Markdown,
                    format!("doc-{i}.md"),
                    format!("# Doc {i}"),
                )
                .await
                .expect("create");
        }

        let tool = ArtifactList::new(store);
        let input = json!({ "limit": 2 });
        let ctx = test_ctx_with_session(session_id);

        let stream = tool.run(input, ctx).await.expect("run");
        let events: Vec<ToolEvent> = stream.collect().await;

        match &events[1] {
            ToolEvent::Finished { result, .. } => {
                assert!(!result.is_error);
                let artifacts = result.output["artifacts"]
                    .as_array()
                    .expect("artifacts array");
                assert_eq!(artifacts.len(), 2, "limit=2 should return at most 2");
                assert_eq!(result.output["count"], 2);
            },
            other => panic!("expected Finished, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn test_list_invalid_input_returns_schema_invalid_error() {
        let store = Arc::new(InMemoryArtifactStore::new());
        let tool = ArtifactList::new(store);
        // `limit` must be integer per schema, passing string triggers validation.
        let input = json!({ "limit": "abc" });
        let ctx = test_ctx_with_session(SessionId::new());

        let stream = tool.run(input, ctx).await.expect("run");
        let events: Vec<ToolEvent> = stream.collect().await;

        match &events[1] {
            ToolEvent::Finished { result, .. } => {
                assert!(result.is_error, "should be error for invalid input");
                assert_eq!(result.output["error"], "schema_invalid");
            },
            other => panic!("expected Finished, got {other:?}"),
        }
    }
}
