//! Integration test: full artifact lifecycle through the `ToolDispatcher`.
//!
//! Exercises the schema validation gate -> tool execution -> structured result
//! pipeline for all 5 artifact tools in sequence:
//! `create -> update -> get -> list -> diff`.
//!
//! Uses `ToolDispatcher::dispatch` (not direct `Tool::run`) so the R-03
//! `call_id` injection and the tool-body schema self-validation are both
//! exercised end-to-end.

use std::path::PathBuf;
use std::sync::Arc;

use futures::StreamExt;
use helios_core::id::{SessionId, ToolCallId};
use helios_core::permission::PermissionMode;
use helios_core::tool::{SessionSnapshot, ToolCall, ToolCtx, ToolEvent};
use helios_core::traits::{CancellationToken, Dispatcher};
use helios_tools::ToolDispatcher;
use helios_tools_artifact::{ArtifactPort, InMemoryArtifactStore, register_artifact_tools};
use serde_json::json;

/// Build a `ToolDispatcher` wired with all 5 artifact tools and a
/// `SessionSnapshot` scoped to the given session.
fn setup(session_id: SessionId) -> (ToolDispatcher, SessionSnapshot) {
    let store: Arc<dyn ArtifactPort> = Arc::new(InMemoryArtifactStore::new());
    let mut registry = helios_tools::ToolRegistry::new();
    register_artifact_tools(&mut registry, store);
    let dispatcher = ToolDispatcher::new(Arc::new(registry));
    let session = SessionSnapshot {
        id: session_id,
        cwd: PathBuf::from("/tmp/helios-integration-test"),
        permission_mode: PermissionMode::Default,
        depth: 0,
    };
    (dispatcher, session)
}

/// Dispatch a tool call and drain the stream, returning the final
/// `ToolResult` output as a `serde_json::Value`.
///
/// Panics if the stream does not contain exactly `Started` + `Finished`.
async fn dispatch_and_get_output(
    dispatcher: &ToolDispatcher,
    name: &str,
    input: serde_json::Value,
    session: &SessionSnapshot,
) -> (serde_json::Value, bool) {
    let call = ToolCall {
        id: ToolCallId::new(),
        name: name.to_string(),
        input,
    };
    let ctx = ToolCtx::for_test(session.clone(), CancellationToken::new());
    let stream = dispatcher
        .dispatch(call, ctx)
        .await
        .expect("dispatch must not return Err");
    let events: Vec<ToolEvent> = stream.collect().await;

    assert!(
        events.len() >= 2,
        "expected at least Started + Finished, got {} events",
        events.len()
    );
    assert!(
        matches!(&events[0], ToolEvent::Started { .. }),
        "first event must be Started, got {:?}",
        events[0]
    );

    match events.last() {
        Some(ToolEvent::Finished { result, .. }) => (result.output.clone(), result.is_error),
        other => panic!("last event must be Finished, got {other:?}"),
    }
}

#[tokio::test]
async fn test_artifact_lifecycle_create_update_get_list_diff() {
    let session_id = SessionId::new();
    let (dispatcher, session) = setup(session_id);

    // ---------------------------------------------------------------
    // 1. CREATE
    // ---------------------------------------------------------------
    let (create_out, create_err) = dispatch_and_get_output(
        &dispatcher,
        "ArtifactCreate",
        json!({
            "kind": "code",
            "title": "main.rs",
            "content": "fn main() {}"
        }),
        &session,
    )
    .await;

    assert!(!create_err, "create should succeed: {create_out:?}");
    let artifact_id = create_out["artifact_id"]
        .as_str()
        .expect("artifact_id must be present");
    let v1_id = create_out["version_id"]
        .as_str()
        .expect("version_id must be present");
    assert_eq!(create_out["renderer"], "code");
    assert!(
        artifact_id.starts_with("art_"),
        "artifact_id must start with art_: {artifact_id}"
    );
    assert!(
        v1_id.starts_with("ver_"),
        "version_id must start with ver_: {v1_id}"
    );

    // ---------------------------------------------------------------
    // 2. UPDATE
    // ---------------------------------------------------------------
    let (update_out, update_err) = dispatch_and_get_output(
        &dispatcher,
        "ArtifactUpdate",
        json!({
            "artifact_id": artifact_id,
            "content": "fn main() { println!(\"hello\"); }",
            "description": "added println"
        }),
        &session,
    )
    .await;

    assert!(!update_err, "update should succeed: {update_out:?}");
    let v2_id = update_out["version_id"]
        .as_str()
        .expect("version_id must be present");
    assert_ne!(v2_id, v1_id, "v2 must be a different version from v1");
    assert_eq!(
        update_out["version_number"], 2,
        "second version must be number 2"
    );

    // ---------------------------------------------------------------
    // 3. GET (latest)
    // ---------------------------------------------------------------
    let (get_out, get_err) = dispatch_and_get_output(
        &dispatcher,
        "ArtifactGet",
        json!({ "artifact_id": artifact_id }),
        &session,
    )
    .await;

    assert!(!get_err, "get should succeed: {get_out:?}");
    assert_eq!(
        get_out["content"], "fn main() { println!(\"hello\"); }",
        "get must return updated content"
    );
    assert_eq!(get_out["version_number"], 2, "latest version is 2");
    assert_eq!(get_out["title"], "main.rs");
    assert_eq!(get_out["kind"], "code");

    // ---------------------------------------------------------------
    // 4. LIST
    // ---------------------------------------------------------------
    let (list_out, list_err) = dispatch_and_get_output(
        &dispatcher,
        "ArtifactList",
        json!({}), // defaults to current session
        &session,
    )
    .await;

    assert!(!list_err, "list should succeed: {list_out:?}");
    assert_eq!(list_out["count"], 1, "one artifact created");
    let artifacts = list_out["artifacts"]
        .as_array()
        .expect("artifacts must be array");
    assert_eq!(artifacts.len(), 1);
    assert_eq!(artifacts[0]["title"], "main.rs");
    assert_eq!(
        artifacts[0]["version_count"], 2,
        "artifact must have 2 versions"
    );

    // ---------------------------------------------------------------
    // 5. DIFF (v1 -> v2)
    // ---------------------------------------------------------------
    let (diff_out, diff_err) = dispatch_and_get_output(
        &dispatcher,
        "ArtifactDiff",
        json!({
            "artifact_id": artifact_id,
            "from_version": v1_id,
            "to_version": v2_id
        }),
        &session,
    )
    .await;

    assert!(!diff_err, "diff should succeed: {diff_out:?}");
    let hunks = diff_out["hunks"].as_array().expect("hunks must be array");
    assert!(
        !hunks.is_empty(),
        "hunks must be non-empty for different content"
    );

    // Must contain at least one delete and one insert hunk.
    let has_delete = hunks.iter().any(|h| h["op"] == "delete");
    let has_insert = hunks.iter().any(|h| h["op"] == "insert");
    assert!(has_delete, "expected at least one delete hunk: {hunks:?}");
    assert!(has_insert, "expected at least one insert hunk: {hunks:?}");

    let stats = &diff_out["stats"];
    assert!(
        stats["additions"].as_u64().unwrap_or(0) >= 1,
        "expected additions >= 1, got {stats:?}"
    );
    assert!(
        stats["deletions"].as_u64().unwrap_or(0) >= 1,
        "expected deletions >= 1, got {stats:?}"
    );
}

#[tokio::test]
async fn test_schema_validation_rejects_invalid_create_input() {
    let session_id = SessionId::new();
    let (dispatcher, session) = setup(session_id);

    // Empty object -- missing all required fields (kind, title, content).
    let (output, is_error) =
        dispatch_and_get_output(&dispatcher, "ArtifactCreate", json!({}), &session).await;

    assert!(is_error, "invalid input should be error: {output:?}");
    assert_eq!(
        output["error"], "schema_invalid",
        "error type should be schema_invalid: {output:?}"
    );
    assert!(
        output["detail"].as_str().is_some(),
        "detail must be present: {output:?}"
    );
}

#[tokio::test]
async fn test_get_nonexistent_artifact_returns_error() {
    let session_id = SessionId::new();
    let (dispatcher, session) = setup(session_id);

    // Valid-format but nonexistent artifact_id.
    let (output, is_error) = dispatch_and_get_output(
        &dispatcher,
        "ArtifactGet",
        json!({ "artifact_id": "art_00000000-0000-0000-0000-000000000000" }),
        &session,
    )
    .await;

    assert!(
        is_error,
        "nonexistent artifact should return error: {output:?}"
    );
}
