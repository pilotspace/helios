//! `ArtifactGet` tool implementation.
//!
//! Reads artifact content by ID at an optional HLC timestamp. Returns
//! full content (the model needs it to reason about the artifact).
//! Concurrency-safe and read-only per ATOOL-03.

use std::str::FromStr;
use std::sync::Arc;

use async_trait::async_trait;
use futures::stream::{self, BoxStream};
use helios_core::error::{HeliosError, HeliosResult, ToolError};
use helios_core::id::{HlcStamp, ToolCallId};
use helios_core::tool::{ToolCtx, ToolEvent, ToolResult, ToolSchema};
use helios_core::traits::Tool;
use serde_json::json;

use crate::port::ArtifactPort;
use crate::types::ArtifactId;

/// `ArtifactGet` -- read artifact content by ID at optional HLC timestamp.
///
/// Returns full content so the model can reason about the artifact.
/// Concurrency-safe and read-only per ATOOL-03.
pub struct ArtifactGet {
    /// Storage backend.
    port: Arc<dyn ArtifactPort>,
}

impl ArtifactGet {
    /// Create a new `ArtifactGet` tool backed by the given port.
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
impl Tool for ArtifactGet {
    #[allow(clippy::unnecessary_literal_bound)]
    fn name(&self) -> &str {
        "ArtifactGet"
    }

    fn schema(&self) -> ToolSchema {
        ToolSchema {
            name: "ArtifactGet".into(),
            description:
                "Read artifact content by ID at optional HLC timestamp. Returns full content \
                 (model needs it to reason about the artifact). maxResultSizeChars: unlimited."
                    .into(),
            input_schema: serde_json::from_str(crate::schema::SCHEMA_ARTIFACT_GET_SRC)
                .expect("SCHEMA_ARTIFACT_GET_SRC must be valid JSON"),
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
        if let Err(err) = crate::schema::validate(crate::schema::schema_artifact_get(), &input) {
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

        // Parse artifact_id.
        let Some(artifact_id_str) = input.get("artifact_id").and_then(serde_json::Value::as_str)
        else {
            return Ok(synthetic_error_stream(
                call_id,
                "parse_error",
                "missing or non-string artifact_id",
            ));
        };
        let artifact_id = match ArtifactId::from_str(artifact_id_str) {
            Ok(id) => id,
            Err(e) => {
                return Ok(synthetic_error_stream(
                    call_id,
                    "parse_error",
                    &format!("invalid artifact_id: {e}"),
                ));
            },
        };

        // Parse optional `at` HLC timestamp. Fields default to 0 if absent
        // (matches HlcStamp::ZERO semantics for missing sub-fields).
        let at: Option<HlcStamp> = if let Some(at_obj) = input.get("at") {
            let wall_ms = at_obj
                .get("wall_ms")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0);
            let counter = at_obj
                .get("counter")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0);
            let node_id = at_obj
                .get("node_id")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0);
            #[allow(clippy::cast_possible_truncation)]
            Some(HlcStamp::from_parts(
                wall_ms,
                counter as u32,
                node_id as u16,
            ))
        } else {
            None
        };

        // Call port.
        let port = Arc::clone(&self.port);
        match port.get(artifact_id, at).await {
            Ok(version) => {
                let result_json = json!({
                    "artifact_id": artifact_id.to_string(),
                    "version_id": version.version_id.to_string(),
                    "version_number": version.version_number,
                    "kind": version.kind,
                    "title": version.title,
                    "content": version.content,
                    "created_by": version.created_by,
                    "created_at": {
                        "wall_ms": version.created_at.wall_ms,
                        "counter": version.created_at.counter,
                        "node_id": version.created_at.node_id,
                    },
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
                Ok(synthetic_error_stream(call_id, "not_found", &detail))
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::InMemoryArtifactStore;
    use crate::types::{ArtifactKind, SessionId};
    use futures::StreamExt;
    use helios_core::permission::PermissionMode;
    use helios_core::tool::SessionSnapshot;
    use helios_core::traits::CancellationToken;
    use std::path::PathBuf;

    fn test_ctx() -> ToolCtx {
        let session = SessionSnapshot {
            id: SessionId::new(),
            cwd: PathBuf::from("/tmp/helios-test"),
            permission_mode: PermissionMode::Default,
            depth: 0,
        };
        let mut ctx = ToolCtx::for_test(session, CancellationToken::new());
        ctx.call_id = Some(ToolCallId::new());
        ctx
    }

    #[test]
    fn test_get_name_and_flags() {
        let store = Arc::new(InMemoryArtifactStore::new());
        let tool = ArtifactGet::new(store);
        assert_eq!(tool.name(), "ArtifactGet");
        let dummy = json!({});
        assert!(tool.is_concurrency_safe(&dummy));
        assert!(tool.is_read_only(&dummy));
    }

    #[tokio::test]
    async fn test_get_latest_returns_full_content() {
        let store = Arc::new(InMemoryArtifactStore::new());
        let session_id = SessionId::new();
        let (art_id, _) = store
            .create(
                session_id,
                ArtifactKind::Code,
                "main.rs".into(),
                "fn main() {}".into(),
            )
            .await
            .expect("create");

        let tool = ArtifactGet::new(store);
        let input = json!({ "artifact_id": art_id.to_string() });
        let ctx = test_ctx();

        let stream = tool.run(input, ctx).await.expect("run");
        let events: Vec<ToolEvent> = stream.collect().await;

        assert_eq!(events.len(), 2, "expected Started + Finished");
        match &events[1] {
            ToolEvent::Finished { result, .. } => {
                assert!(!result.is_error, "should not be error");
                assert_eq!(result.output["content"], "fn main() {}");
                assert_eq!(result.output["title"], "main.rs");
                assert_eq!(result.output["kind"], "code");
                assert_eq!(result.output["version_number"], 1);
                assert!(
                    result.output["artifact_id"]
                        .as_str()
                        .expect("str")
                        .starts_with("art_")
                );
                assert!(
                    result.output["version_id"]
                        .as_str()
                        .expect("str")
                        .starts_with("ver_")
                );
            },
            other => panic!("expected Finished, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn test_get_at_hlc_returns_versioned_content() {
        let store = Arc::new(InMemoryArtifactStore::new());
        let session_id = SessionId::new();
        let (art_id, _) = store
            .create(
                session_id,
                ArtifactKind::Code,
                "main.rs".into(),
                "v1 content".into(),
            )
            .await
            .expect("create");

        // Capture v1's HLC
        let v1 = store.get(art_id, None).await.expect("get v1");
        let v1_hlc = v1.created_at;

        // Create v2
        store
            .update(art_id, "v2 content".into(), None)
            .await
            .expect("update");

        let tool = ArtifactGet::new(store);
        let input = json!({
            "artifact_id": art_id.to_string(),
            "at": {
                "wall_ms": v1_hlc.wall_ms,
                "counter": v1_hlc.counter,
                "node_id": v1_hlc.node_id,
            }
        });
        let ctx = test_ctx();

        let stream = tool.run(input, ctx).await.expect("run");
        let events: Vec<ToolEvent> = stream.collect().await;

        match &events[1] {
            ToolEvent::Finished { result, .. } => {
                assert!(!result.is_error, "should not be error");
                assert_eq!(result.output["content"], "v1 content");
                assert_eq!(result.output["version_number"], 1);
            },
            other => panic!("expected Finished, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn test_get_nonexistent_returns_error() {
        let store = Arc::new(InMemoryArtifactStore::new());
        let tool = ArtifactGet::new(store);
        let fake_id = ArtifactId::new();
        let input = json!({ "artifact_id": fake_id.to_string() });
        let ctx = test_ctx();

        let stream = tool.run(input, ctx).await.expect("run");
        let events: Vec<ToolEvent> = stream.collect().await;

        match &events[1] {
            ToolEvent::Finished { result, .. } => {
                assert!(result.is_error, "should be error for nonexistent artifact");
                assert_eq!(result.output["error"], "not_found");
            },
            other => panic!("expected Finished, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn test_get_invalid_input_returns_schema_invalid_error() {
        let store = Arc::new(InMemoryArtifactStore::new());
        let tool = ArtifactGet::new(store);
        // Missing required artifact_id field
        let input = json!({});
        let ctx = test_ctx();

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
