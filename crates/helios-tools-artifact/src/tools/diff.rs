//! `ArtifactDiff` tool — computes structured diff hunks between two artifact versions.
//!
//! Read-only and concurrency-safe. Delegates to [`crate::diff::diff_lines`] for
//! the actual line-level diff computation. Produces a structured JSON response
//! with hunks and stats suitable for per-hunk accept/reject UI in Phase 8.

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
        assert_eq!(
            output["from_version"].as_str().unwrap(),
            v1_id.to_string()
        );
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
        assert!(has_delete, "expected delete hunk for 'world', got: {hunks:?}");
        assert!(has_insert, "expected insert hunk for 'rust', got: {hunks:?}");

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
