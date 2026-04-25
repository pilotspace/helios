//! `ArtifactCreate` tool implementation.
//!
//! Creates a new artifact with an initial version. Returns
//! `{artifact_id, version_id, renderer}` without echoing content (keeps
//! model context lean per ATOOL-01).
//!
//! Schema validation runs in the `run()` body (not the dispatcher) because
//! the dispatcher's `validate_input` only routes builtins by name.

use std::sync::Arc;

use async_trait::async_trait;
use futures::stream::{self, BoxStream};
use helios_core::error::{HeliosError, HeliosResult, ToolError};
use helios_core::tool::{ToolCtx, ToolEvent, ToolResult, ToolSchema};
use helios_core::traits::Tool;
use serde_json::json;

use crate::port::ArtifactPort;
use crate::schema::{SCHEMA_ARTIFACT_CREATE_SRC, schema_artifact_create, validate_artifact};
use crate::types::ArtifactKind;

/// `ArtifactCreate` tool -- creates a new artifact with content.
///
/// Not concurrency-safe (`is_concurrency_safe = false`) and not read-only.
/// The dispatcher prevents parallel dispatch for this tool.
pub struct ArtifactCreate {
    port: Arc<dyn ArtifactPort>,
}

impl ArtifactCreate {
    /// Construct a new `ArtifactCreate` tool backed by the given port.
    #[must_use]
    pub fn new(port: Arc<dyn ArtifactPort>) -> Self {
        Self { port }
    }
}

#[async_trait]
impl Tool for ArtifactCreate {
    #[allow(clippy::unnecessary_literal_bound)]
    fn name(&self) -> &str {
        "ArtifactCreate"
    }

    fn schema(&self) -> ToolSchema {
        ToolSchema {
            name: "ArtifactCreate".into(),
            description: "Create a new artifact with content. Returns artifact_id, version_id, \
                          and renderer type. Content is NOT echoed back to keep model context lean."
                .into(),
            input_schema: serde_json::from_str(SCHEMA_ARTIFACT_CREATE_SRC)
                .expect("SCHEMA_ARTIFACT_CREATE_SRC must be valid JSON"),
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
        if let Err(err) = validate_artifact(schema_artifact_create(), &input) {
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

        // Parse input fields.
        let kind: ArtifactKind = serde_json::from_value(input["kind"].clone()).map_err(|e| {
            HeliosError::Tool(ToolError::SchemaInvalid {
                detail: format!("invalid kind: {e}"),
            })
        })?;
        let title = input["title"]
            .as_str()
            .ok_or_else(|| {
                HeliosError::Tool(ToolError::SchemaInvalid {
                    detail: "title must be a string".into(),
                })
            })?
            .to_owned();
        let content = input["content"]
            .as_str()
            .ok_or_else(|| {
                HeliosError::Tool(ToolError::SchemaInvalid {
                    detail: "content must be a string".into(),
                })
            })?
            .to_owned();

        let session_id = ctx.session.id;

        // Delegate to the storage port.
        match self.port.create(session_id, kind, title, content).await {
            Ok((artifact_id, version_id)) => {
                let output = json!({
                    "artifact_id": artifact_id.to_string(),
                    "version_id": version_id.to_string(),
                    "renderer": kind.renderer_name(),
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

    use super::ArtifactCreate;
    use crate::store::InMemoryArtifactStore;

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
    fn test_create_name_and_flags() {
        let store = Arc::new(InMemoryArtifactStore::new());
        let tool = ArtifactCreate::new(store);
        assert_eq!(tool.name(), "ArtifactCreate");
        assert!(!tool.is_concurrency_safe(&json!({})));
        assert!(!tool.is_read_only(&json!({})));

        // Schema should parse
        let schema = tool.schema();
        assert_eq!(schema.name, "ArtifactCreate");
        assert!(!schema.description.is_empty());
    }

    #[tokio::test]
    async fn test_create_valid_input_returns_artifact_ids() {
        let store = Arc::new(InMemoryArtifactStore::new());
        let tool = ArtifactCreate::new(store);
        let ctx = test_ctx();

        let input = json!({
            "kind": "code",
            "title": "main.rs",
            "content": "fn main() {}"
        });

        let stream = tool.run(input, ctx).await.expect("run should succeed");
        let events: Vec<ToolEvent> = stream.collect().await;

        assert_eq!(events.len(), 2, "expected Started + Finished");
        assert!(matches!(&events[0], ToolEvent::Started { .. }));

        if let ToolEvent::Finished { result, .. } = &events[1] {
            assert!(!result.is_error, "should not be error: {:?}", result.output);
            let output = &result.output;
            // Must have artifact_id, version_id, renderer
            let art_id = output["artifact_id"].as_str().expect("artifact_id");
            let ver_id = output["version_id"].as_str().expect("version_id");
            let renderer = output["renderer"].as_str().expect("renderer");
            assert!(art_id.starts_with("art_"), "bad prefix: {art_id}");
            assert!(ver_id.starts_with("ver_"), "bad prefix: {ver_id}");
            assert_eq!(renderer, "code");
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
    async fn test_create_invalid_input_returns_schema_invalid_error() {
        let store = Arc::new(InMemoryArtifactStore::new());
        let tool = ArtifactCreate::new(store);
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

    #[tokio::test]
    async fn test_create_cancellation() {
        let store = Arc::new(InMemoryArtifactStore::new());
        let tool = ArtifactCreate::new(store);

        let session = SessionSnapshot {
            id: SessionId::new(),
            cwd: PathBuf::from("/tmp/helios-test"),
            permission_mode: PermissionMode::Default,
            depth: 0,
        };
        let cancel = CancellationToken::new();
        cancel.cancel(); // Pre-cancel
        let mut ctx = ToolCtx::for_test(session, cancel);
        ctx.call_id = Some(ToolCallId::new());

        let input = json!({
            "kind": "code",
            "title": "main.rs",
            "content": "fn main() {}"
        });

        let result = tool.run(input, ctx).await;
        match result {
            Err(err) => {
                assert!(
                    err.to_string().contains("cancelled") || err.to_string().contains("Cancelled"),
                    "unexpected error: {err}"
                );
            },
            Ok(_) => panic!("expected cancellation error, got Ok stream"),
        }
    }
}
