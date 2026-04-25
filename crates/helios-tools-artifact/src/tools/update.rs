//! `ArtifactUpdate` tool implementation.
//!
//! Creates a new MVCC version for an existing artifact. Returns
//! `{version_id, version_number}` without echoing content (keeps model
//! context lean per ATOOL-02).
//!
//! Schema validation runs in the `run()` body (not the dispatcher) because
//! the dispatcher's `validate_input` only routes builtins by name.

use std::str::FromStr;
use std::sync::Arc;

use async_trait::async_trait;
use futures::stream::{self, BoxStream};
use helios_core::error::{HeliosError, HeliosResult, ToolError};
use helios_core::tool::{ToolCtx, ToolEvent, ToolResult, ToolSchema};
use helios_core::traits::Tool;
use serde_json::json;

use crate::port::ArtifactPort;
use crate::schema::{SCHEMA_ARTIFACT_UPDATE_SRC, schema_artifact_update, validate_artifact};
use crate::types::ArtifactId;

/// `ArtifactUpdate` tool -- creates a new MVCC version for an existing artifact.
///
/// Not concurrency-safe (`is_concurrency_safe = false`) and not read-only.
/// The dispatcher prevents parallel dispatch for this tool.
pub struct ArtifactUpdate {
    port: Arc<dyn ArtifactPort>,
}

impl ArtifactUpdate {
    /// Construct a new `ArtifactUpdate` tool backed by the given port.
    #[must_use]
    pub fn new(port: Arc<dyn ArtifactPort>) -> Self {
        Self { port }
    }
}

#[async_trait]
impl Tool for ArtifactUpdate {
    #[allow(clippy::unnecessary_literal_bound)]
    fn name(&self) -> &str {
        "ArtifactUpdate"
    }

    fn schema(&self) -> ToolSchema {
        ToolSchema {
            name: "ArtifactUpdate".into(),
            description: "Update an existing artifact by creating a new MVCC version. Returns \
                          version_id and version_number. Content is NOT echoed back to keep \
                          model context lean."
                .into(),
            input_schema: serde_json::from_str(SCHEMA_ARTIFACT_UPDATE_SRC)
                .expect("SCHEMA_ARTIFACT_UPDATE_SRC must be valid JSON"),
        }
    }

    fn is_concurrency_safe(&self, _input: &serde_json::Value) -> bool {
        false
    }

    fn is_read_only(&self, _input: &serde_json::Value) -> bool {
        false
    }

    async fn run(
        &self,
        input: serde_json::Value,
        ctx: ToolCtx,
    ) -> HeliosResult<BoxStream<'static, ToolEvent>> {
        // R-03: production dispatch guarantees ctx.call_id = Some(_).
        let call_id = ctx
            .call_id
            .expect("dispatcher must set ctx.call_id before run (R-03)");

        // Schema validation (CRITICAL): self-validate because the dispatcher
        // only validates builtins by name.
        if let Err(err) = validate_artifact(schema_artifact_update(), &input) {
            let detail = match err {
                HeliosError::Tool(ToolError::SchemaInvalid { detail }) => detail,
                other => other.to_string(),
            };
            return Ok(super::synthetic_error_stream(
                call_id,
                "schema_invalid",
                &detail,
            ));
        }

        // Check cancellation before port call.
        if ctx.cancel.is_cancelled() {
            return Err(HeliosError::Tool(ToolError::Cancelled));
        }

        // Parse artifact_id with prefix validation (T-06-05: "art_" prefix).
        let artifact_id_str = input["artifact_id"].as_str().ok_or_else(|| {
            HeliosError::Tool(ToolError::SchemaInvalid {
                detail: "artifact_id must be a string".into(),
            })
        })?;
        let artifact_id = ArtifactId::from_str(artifact_id_str).map_err(|e| {
            HeliosError::Tool(ToolError::SchemaInvalid {
                detail: format!("invalid artifact_id: {e}"),
            })
        })?;

        let content = input["content"]
            .as_str()
            .ok_or_else(|| {
                HeliosError::Tool(ToolError::SchemaInvalid {
                    detail: "content must be a string".into(),
                })
            })?
            .to_owned();

        let description = input
            .get("description")
            .and_then(|v| v.as_str())
            .map(String::from);

        // Delegate to the storage port.
        match self.port.update(artifact_id, content, description).await {
            Ok((version_id, version_number)) => {
                let output = json!({
                    "version_id": version_id.to_string(),
                    "version_number": version_number,
                });
                let events = vec![
                    ToolEvent::Started { call_id },
                    ToolEvent::Finished {
                        call_id,
                        result: ToolResult {
                            call_id,
                            is_error: false,
                            output,
                        },
                    },
                ];
                Ok(Box::pin(stream::iter(events)))
            },
            Err(e) => {
                let events = vec![
                    ToolEvent::Started { call_id },
                    ToolEvent::Finished {
                        call_id,
                        result: ToolResult {
                            call_id,
                            is_error: true,
                            output: json!({ "error": "port_error", "detail": e.to_string() }),
                        },
                    },
                ];
                Ok(Box::pin(stream::iter(events)))
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;

    use futures::StreamExt;
    use helios_core::id::{SessionId, ToolCallId};
    use helios_core::permission::PermissionMode;
    use helios_core::tool::{SessionSnapshot, ToolCtx, ToolEvent};
    use helios_core::traits::{CancellationToken, Tool};
    use serde_json::json;

    use super::ArtifactUpdate;
    use crate::port::ArtifactPort;
    use crate::store::InMemoryArtifactStore;
    use crate::types::ArtifactKind;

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
    fn test_update_name_and_flags() {
        let store = Arc::new(InMemoryArtifactStore::new());
        let tool = ArtifactUpdate::new(store);
        assert_eq!(tool.name(), "ArtifactUpdate");
        assert!(!tool.is_concurrency_safe(&json!({})));
        assert!(!tool.is_read_only(&json!({})));

        let schema = tool.schema();
        assert_eq!(schema.name, "ArtifactUpdate");
        assert!(!schema.description.is_empty());
    }

    #[tokio::test]
    async fn test_update_valid_input_creates_new_version() {
        let store = Arc::new(InMemoryArtifactStore::new());
        let ctx = test_ctx();
        let session_id = ctx.session.id;

        // First create an artifact via the port directly.
        let (art_id, _v1_id) = store
            .create(
                session_id,
                ArtifactKind::Code,
                "main.rs".into(),
                "v1".into(),
            )
            .await
            .expect("create should succeed");

        let tool = ArtifactUpdate::new(store.clone());

        let input = json!({
            "artifact_id": art_id.to_string(),
            "content": "fn main() { println!(\"v2\"); }",
            "description": "added println"
        });

        let stream = tool.run(input, ctx).await.expect("run should succeed");
        let events: Vec<ToolEvent> = stream.collect().await;

        assert_eq!(events.len(), 2, "expected Started + Finished");
        assert!(matches!(&events[0], ToolEvent::Started { .. }));

        if let ToolEvent::Finished { result, .. } = &events[1] {
            assert!(!result.is_error, "should not be error: {:?}", result.output);
            let output = &result.output;
            let ver_id = output["version_id"].as_str().expect("version_id");
            let ver_num = output["version_number"].as_u64().expect("version_number");
            assert!(ver_id.starts_with("ver_"), "bad prefix: {ver_id}");
            assert_eq!(ver_num, 2, "second version should be number 2");
            // Must NOT contain content
            assert!(
                output.get("content").is_none(),
                "content must not be in output"
            );
        } else {
            panic!("expected Finished event");
        }
    }

    #[tokio::test]
    async fn test_update_nonexistent_artifact_returns_error() {
        let store = Arc::new(InMemoryArtifactStore::new());
        let tool = ArtifactUpdate::new(store);
        let ctx = test_ctx();

        // Use a valid-format but nonexistent artifact_id.
        let fake_id = crate::types::ArtifactId::new();
        let input = json!({
            "artifact_id": fake_id.to_string(),
            "content": "some content"
        });

        let stream = tool
            .run(input, ctx)
            .await
            .expect("run should return stream");
        let events: Vec<ToolEvent> = stream.collect().await;

        assert_eq!(events.len(), 2, "expected Started + Finished");
        if let ToolEvent::Finished { result, .. } = &events[1] {
            assert!(result.is_error, "nonexistent artifact should be error");
            assert_eq!(result.output["error"], "port_error");
            let detail = result.output["detail"].as_str().expect("detail");
            assert!(
                detail.contains("not found"),
                "expected 'not found' in detail: {detail}"
            );
        } else {
            panic!("expected Finished event");
        }
    }

    #[tokio::test]
    async fn test_update_invalid_input_returns_schema_invalid_error() {
        let store = Arc::new(InMemoryArtifactStore::new());
        let tool = ArtifactUpdate::new(store);
        let ctx = test_ctx();

        // Missing all required fields
        let input = json!({});

        let stream = tool
            .run(input, ctx)
            .await
            .expect("run should return stream");
        let events: Vec<ToolEvent> = stream.collect().await;

        assert_eq!(events.len(), 2, "expected Started + Finished");
        assert!(matches!(&events[0], ToolEvent::Started { .. }));

        if let ToolEvent::Finished { result, .. } = &events[1] {
            assert!(result.is_error, "invalid input should be error");
            assert_eq!(result.output["error"], "schema_invalid");
            assert!(
                result.output["detail"].as_str().is_some(),
                "detail must be present"
            );
        } else {
            panic!("expected Finished event");
        }
    }
}
