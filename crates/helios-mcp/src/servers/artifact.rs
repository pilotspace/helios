//! In-process MCP server for artifact CRUD operations.
//!
//! Wraps [`ArtifactServerBridge`] and exposes 5 MCP verbs namespaced as
//! `mcp__helios_artifact__<verb>`:
//!
//! | MCP tool name                             | Bridge method           |
//! |-------------------------------------------|-------------------------|
//! | `mcp__helios_artifact__artifact_list`     | `list()`                |
//! | `mcp__helios_artifact__artifact_get`      | `get()`                 |
//! | `mcp__helios_artifact__artifact_create`   | `create()` (+ approval) |
//! | `mcp__helios_artifact__artifact_update`   | `update()` (+ approval) |
//! | `mcp__helios_artifact__artifact_history`  | `history()`             |
//!
//! # Dependency isolation
//!
//! `helios-mcp` cannot depend on `helios-tools-artifact` directly because
//! `helios-tools-artifact → helios-tools → helios-mcp` forms a cycle.
//! Instead, this module defines [`ArtifactServerBridge`] — a thin
//! `Value`-in / `Value`-out trait. Plan 05 provides the adapter that
//! wraps `ArtifactPort` and implements `ArtifactServerBridge`.
//!
//! # Approval gate
//!
//! `artifact_create` and `artifact_update` require approval before executing.
//! Inject an [`ApprovalGate`] implementation; in production (Plan 05) wire
//! this to `AppState::approval_router`. Use [`AutoApproveGate`] /
//! [`AutoRejectGate`] in tests.

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rmcp::{
    ServerHandler,
    model::{
        CallToolRequestParams, CallToolResult, Content, ListToolsResult, PaginatedRequestParams,
        ServerInfo, Tool,
    },
    service::RequestContext,
};
use serde::Deserialize;
use serde_json::{Value, json};
use tracing::warn;

// ── Tool name constants ──────────────────────────────────────────────────────

/// Namespaced tool name for `artifact_list`.
pub const TOOL_ARTIFACT_LIST: &str = "mcp__helios_artifact__artifact_list";
/// Namespaced tool name for `artifact_get`.
pub const TOOL_ARTIFACT_GET: &str = "mcp__helios_artifact__artifact_get";
/// Namespaced tool name for `artifact_create`.
pub const TOOL_ARTIFACT_CREATE: &str = "mcp__helios_artifact__artifact_create";
/// Namespaced tool name for `artifact_update`.
pub const TOOL_ARTIFACT_UPDATE: &str = "mcp__helios_artifact__artifact_update";
/// Namespaced tool name for `artifact_history`.
pub const TOOL_ARTIFACT_HISTORY: &str = "mcp__helios_artifact__artifact_history";

// ── Bridge trait ──────────────────────────────────────────────────────────────

/// Value-in / Value-out bridge over `ArtifactPort`.
///
/// Uses `serde_json::Value` to avoid a cyclic dependency between
/// `helios-mcp` and `helios-tools-artifact`. All ID arguments are
/// their string representations (e.g. `"art_<uuid>"`). Return values
/// are serialised `Value::Object` / `Value::Array` on success, or
/// `Err(String)` on failure.
///
/// Plan 05 ships the production adapter (`ArtifactPortBridge`) that
/// wraps a real `ArtifactPort` and implements this trait.
#[async_trait]
pub trait ArtifactServerBridge: Send + Sync + 'static {
    /// List artifact summaries for a session.
    ///
    /// `session_id` is the string form (`sess_<uuid>`).
    /// `limit` caps the result count; `None` = no cap.
    async fn list(&self, session_id: &str, limit: Option<u32>) -> Result<Value, String>;

    /// Get the full artifact (all metadata + latest content).
    ///
    /// `artifact_id` is the string form (`art_<uuid>`).
    async fn get(&self, artifact_id: &str) -> Result<Value, String>;

    /// Create a new artifact and return `{"artifact_id": "...", "version_id": "..."}`.
    ///
    /// `kind` must be one of: `code`, `markdown`, `html`, `react`, `svg`,
    /// `mermaid`, `python`, `json`, `csv`.
    async fn create(
        &self,
        session_id: &str,
        kind: &str,
        title: &str,
        content: &str,
    ) -> Result<Value, String>;

    /// Append a new version to an existing artifact.
    ///
    /// Returns `{"version_id": "...", "version_number": N}`.
    async fn update(
        &self,
        artifact_id: &str,
        content: &str,
        description: Option<&str>,
    ) -> Result<Value, String>;

    /// Return the full version history array for an artifact.
    async fn history(&self, artifact_id: &str) -> Result<Value, String>;
}

// ── Approval gate trait ──────────────────────────────────────────────────────

/// Describes what action is being requested for approval.
#[derive(Debug, Clone)]
pub struct ApprovalAction {
    /// The MCP tool that triggered the approval request.
    pub tool_name: &'static str,
    /// JSON representation of the arguments being passed to the tool.
    pub args: Value,
}

/// Approval gate for write operations (DEFAULT tier per AGT-11).
///
/// `artifact_create` and `artifact_update` call [`ApprovalGate::request`]
/// before executing. Return `true` to approve, `false` to reject.
///
/// Production implementation (Plan 05) wraps `AppState::approval_router`.
/// Test implementations: [`AutoApproveGate`] and [`AutoRejectGate`].
#[async_trait]
pub trait ApprovalGate: Send + Sync + 'static {
    /// Request approval for `action`. Returns `true` if approved, `false` if rejected.
    async fn request(&self, action: ApprovalAction) -> bool;
}

/// Test gate that auto-approves every request.
pub struct AutoApproveGate;

#[async_trait]
impl ApprovalGate for AutoApproveGate {
    async fn request(&self, _action: ApprovalAction) -> bool {
        true
    }
}

/// Test gate that auto-rejects every request.
pub struct AutoRejectGate;

#[async_trait]
impl ApprovalGate for AutoRejectGate {
    async fn request(&self, _action: ApprovalAction) -> bool {
        false
    }
}

// ── Server struct ─────────────────────────────────────────────────────────────

/// In-process MCP server exposing 5 artifact verbs over rmcp's `ServerHandler`.
///
/// Construct via [`HeliosArtifactServer::new`], then call `.serve(transport)`
/// (from [`rmcp::ServiceExt`]) inside a `tokio::spawn` to start the handler loop.
///
/// The approval gate is injected at construction time; use [`AutoApproveGate`]
/// in tests and the production router in production (Plan 05).
pub struct HeliosArtifactServer {
    bridge: Arc<dyn ArtifactServerBridge>,
    approval: Arc<dyn ApprovalGate>,
}

impl HeliosArtifactServer {
    /// Construct a new server wrapping `bridge` with the given `approval` gate.
    pub fn new(bridge: Arc<dyn ArtifactServerBridge>, approval: Arc<dyn ApprovalGate>) -> Self {
        Self { bridge, approval }
    }
}

// ── Typed arg structs ─────────────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
struct ArtifactListArgs {
    session_id: String,
    #[serde(default)]
    limit: Option<u32>,
}

#[derive(Debug, Deserialize)]
struct ArtifactGetArgs {
    artifact_id: String,
}

#[derive(Debug, Deserialize)]
struct ArtifactCreateArgs {
    session_id: String,
    kind: String,
    title: String,
    content: String,
}

#[derive(Debug, Deserialize)]
struct ArtifactUpdateArgs {
    artifact_id: String,
    content: String,
    #[serde(default)]
    description: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ArtifactHistoryArgs {
    artifact_id: String,
}

// ── Helpers ───────────────────────────────────────────────────────────────────

/// Parse JSON args from the MCP call request.
///
/// Returns an error `CallToolResult` on missing or malformed args.
fn parse_args<T: for<'de> Deserialize<'de>>(
    params: &CallToolRequestParams,
) -> Result<T, CallToolResult> {
    let obj = params.arguments.clone().unwrap_or_default();
    let val = serde_json::Value::Object(obj.into_iter().collect());
    serde_json::from_value::<T>(val).map_err(|e| {
        CallToolResult::error(vec![Content::text(format!("Invalid arguments: {e}"))])
    })
}

/// Convert a bridge `Result<Value, String>` into a `CallToolResult`.
fn bridge_to_tool_result(result: Result<Value, String>) -> CallToolResult {
    match result {
        Ok(v) => match serde_json::to_string(&v) {
            Ok(json) => CallToolResult::success(vec![Content::text(json)]),
            Err(e) => CallToolResult::error(vec![Content::text(format!("Serialize error: {e}"))]),
        },
        Err(e) => CallToolResult::error(vec![Content::text(format!("Bridge error: {e}"))]),
    }
}

// ── Tool schema helpers ───────────────────────────────────────────────────────

fn make_schema(properties: Value, required: Vec<&str>) -> Arc<rmcp::model::JsonObject> {
    let schema = json!({
        "type": "object",
        "properties": properties,
        "required": required,
    });
    let obj = match schema {
        Value::Object(m) => m.into_iter().collect(),
        _ => serde_json::Map::new(),
    };
    Arc::new(obj)
}

fn tool_artifact_list() -> Tool {
    let schema = make_schema(
        json!({
            "session_id": { "type": "string", "description": "Session identifier (sess_<uuid>)" },
            "limit": { "type": "integer", "description": "Max results (optional)" }
        }),
        vec!["session_id"],
    );
    Tool::new(
        Cow::Borrowed(TOOL_ARTIFACT_LIST),
        "List artifact summaries for a session.",
        schema,
    )
}

fn tool_artifact_get() -> Tool {
    let schema = make_schema(
        json!({
            "artifact_id": { "type": "string", "description": "Artifact identifier (art_<uuid>)" }
        }),
        vec!["artifact_id"],
    );
    Tool::new(
        Cow::Borrowed(TOOL_ARTIFACT_GET),
        "Get the full artifact (latest version and all metadata).",
        schema,
    )
}

fn tool_artifact_create() -> Tool {
    let schema = make_schema(
        json!({
            "session_id": { "type": "string", "description": "Session identifier (sess_<uuid>)" },
            "kind": { "type": "string", "description": "Artifact kind (code, markdown, html, react, svg, mermaid, python, json, csv)" },
            "title": { "type": "string", "description": "Human-readable title" },
            "content": { "type": "string", "description": "Initial artifact content" }
        }),
        vec!["session_id", "kind", "title", "content"],
    );
    Tool::new(
        Cow::Borrowed(TOOL_ARTIFACT_CREATE),
        "Create a new artifact. Requires approval (DEFAULT tier).",
        schema,
    )
}

fn tool_artifact_update() -> Tool {
    let schema = make_schema(
        json!({
            "artifact_id": { "type": "string", "description": "Artifact identifier (art_<uuid>)" },
            "content": { "type": "string", "description": "New artifact content" },
            "description": { "type": "string", "description": "Optional change description" }
        }),
        vec!["artifact_id", "content"],
    );
    Tool::new(
        Cow::Borrowed(TOOL_ARTIFACT_UPDATE),
        "Append a new version to an existing artifact. Requires approval (DEFAULT tier).",
        schema,
    )
}

fn tool_artifact_history() -> Tool {
    let schema = make_schema(
        json!({
            "artifact_id": { "type": "string", "description": "Artifact identifier (art_<uuid>)" }
        }),
        vec!["artifact_id"],
    );
    Tool::new(
        Cow::Borrowed(TOOL_ARTIFACT_HISTORY),
        "Get the full version history of an artifact.",
        schema,
    )
}

// ── ServerHandler impl ────────────────────────────────────────────────────────

impl ServerHandler for HeliosArtifactServer {
    fn get_info(&self) -> ServerInfo {
        use rmcp::model::ServerCapabilities;
        ServerInfo::new(ServerCapabilities::builder().enable_tools().build())
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _ctx: RequestContext<rmcp::RoleServer>,
    ) -> Result<ListToolsResult, rmcp::ErrorData> {
        Ok(ListToolsResult::with_all_items(vec![
            tool_artifact_list(),
            tool_artifact_get(),
            tool_artifact_create(),
            tool_artifact_update(),
            tool_artifact_history(),
        ]))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _ctx: RequestContext<rmcp::RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        match request.name.as_ref() {
                TOOL_ARTIFACT_LIST => {
                    let args: ArtifactListArgs = match parse_args(&request) {
                        Ok(a) => a,
                        Err(e) => return Ok(e),
                    };
                    Ok(bridge_to_tool_result(
                        self.bridge.list(&args.session_id, args.limit).await,
                    ))
                }

                TOOL_ARTIFACT_GET => {
                    let args: ArtifactGetArgs = match parse_args(&request) {
                        Ok(a) => a,
                        Err(e) => return Ok(e),
                    };
                    Ok(bridge_to_tool_result(self.bridge.get(&args.artifact_id).await))
                }

                TOOL_ARTIFACT_CREATE => {
                    let args: ArtifactCreateArgs = match parse_args(&request) {
                        Ok(a) => a,
                        Err(e) => return Ok(e),
                    };

                    let approved = self
                        .approval
                        .request(ApprovalAction {
                            tool_name: TOOL_ARTIFACT_CREATE,
                            args: serde_json::to_value(&request.arguments).unwrap_or(Value::Null),
                        })
                        .await;

                    if !approved {
                        return Ok(CallToolResult::error(vec![Content::text(
                            "User rejected artifact creation",
                        )]));
                    }

                    Ok(bridge_to_tool_result(
                        self.bridge
                            .create(&args.session_id, &args.kind, &args.title, &args.content)
                            .await,
                    ))
                }

                TOOL_ARTIFACT_UPDATE => {
                    let args: ArtifactUpdateArgs = match parse_args(&request) {
                        Ok(a) => a,
                        Err(e) => return Ok(e),
                    };

                    let approved = self
                        .approval
                        .request(ApprovalAction {
                            tool_name: TOOL_ARTIFACT_UPDATE,
                            args: serde_json::to_value(&request.arguments).unwrap_or(Value::Null),
                        })
                        .await;

                    if !approved {
                        return Ok(CallToolResult::error(vec![Content::text(
                            "User rejected artifact update",
                        )]));
                    }

                    Ok(bridge_to_tool_result(
                        self.bridge
                            .update(
                                &args.artifact_id,
                                &args.content,
                                args.description.as_deref(),
                            )
                            .await,
                    ))
                }

                TOOL_ARTIFACT_HISTORY => {
                    let args: ArtifactHistoryArgs = match parse_args(&request) {
                        Ok(a) => a,
                        Err(e) => return Ok(e),
                    };
                    Ok(bridge_to_tool_result(
                        self.bridge.history(&args.artifact_id).await,
                    ))
                }

                other => {
                    warn!("Unknown artifact tool: {other}");
                    Ok(CallToolResult::error(vec![Content::text(format!(
                        "Unknown tool: {other}"
                    ))]))
                }
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use rmcp::{RoleClient, ServiceExt, transport::Transport};
    use serde_json::json;

    use crate::inprocess::InProcessTransportPair;

    use super::*;

    // ── MockArtifactBridge ───────────────────────────────────────────────────

    /// Records calls made to each method for assertion in tests.
    #[derive(Default)]
    struct MockArtifactBridge {
        list_calls: Mutex<Vec<(String, Option<u32>)>>,
        get_calls: Mutex<Vec<String>>,
        create_calls: Mutex<Vec<(String, String, String, String)>>,
        update_calls: Mutex<Vec<(String, String, Option<String>)>>,
        history_calls: Mutex<Vec<String>>,
    }

    impl MockArtifactBridge {
        fn new() -> Arc<Self> {
            Arc::new(Self::default())
        }
    }

    #[async_trait::async_trait]
    impl ArtifactServerBridge for MockArtifactBridge {
        async fn list(&self, session_id: &str, limit: Option<u32>) -> Result<Value, String> {
            self.list_calls
                .lock()
                .unwrap()
                .push((session_id.to_owned(), limit));
            Ok(json!([]))
        }

        async fn get(&self, artifact_id: &str) -> Result<Value, String> {
            self.get_calls.lock().unwrap().push(artifact_id.to_owned());
            Ok(json!({
                "id": artifact_id,
                "title": "Test",
                "kind": "markdown",
                "versions": [{"version_number": 1, "content": "# Hello"}]
            }))
        }

        async fn create(
            &self,
            session_id: &str,
            kind: &str,
            title: &str,
            content: &str,
        ) -> Result<Value, String> {
            self.create_calls.lock().unwrap().push((
                session_id.to_owned(),
                kind.to_owned(),
                title.to_owned(),
                content.to_owned(),
            ));
            Ok(json!({
                "artifact_id": "art_00000000000000000000000000000000",
                "version_id": "ver_00000000000000000000000000000000"
            }))
        }

        async fn update(
            &self,
            artifact_id: &str,
            content: &str,
            description: Option<&str>,
        ) -> Result<Value, String> {
            self.update_calls.lock().unwrap().push((
                artifact_id.to_owned(),
                content.to_owned(),
                description.map(|s| s.to_owned()),
            ));
            Ok(json!({
                "version_id": "ver_00000000000000000000000000000001",
                "version_number": 2
            }))
        }

        async fn history(&self, artifact_id: &str) -> Result<Value, String> {
            self.history_calls
                .lock()
                .unwrap()
                .push(artifact_id.to_owned());
            Ok(json!([
                {"version_number": 1, "content": "# Hello"},
                {"version_number": 2, "content": "# Updated"}
            ]))
        }
    }

    // ── Transport helpers ────────────────────────────────────────────────────

    /// Spin up a server with the given bridge and approval gate.
    ///
    /// Returns `(ClientTransport, JoinHandle<RunningService>)`.
    ///
    /// The caller MUST `.await` the `JoinHandle` after completing the MCP
    /// `initialize` handshake (via `init_client`) to obtain the `RunningService`
    /// and keep it alive for the duration of the test. Dropping `RunningService`
    /// cancels the server's background loop.
    ///
    /// The two-step design avoids a deadlock: `server.serve(transport)` blocks
    /// waiting for the `initialize` request, so it must run concurrently with
    /// the client sending that request.
    fn spawn_server(
        bridge: Arc<dyn ArtifactServerBridge>,
        approval: Arc<dyn ApprovalGate>,
    ) -> (
        crate::inprocess::ClientTransport,
        tokio::task::JoinHandle<
            rmcp::service::RunningService<rmcp::RoleServer, HeliosArtifactServer>,
        >,
    ) {
        let pair = InProcessTransportPair::with_default_buffer();
        let (client_transport, server_transport) = pair.split();
        let server = HeliosArtifactServer::new(bridge, approval);
        let handle = tokio::spawn(async move {
            server
                .serve(server_transport)
                .await
                .expect("server init failed")
        });
        (client_transport, handle)
    }

    /// Send the MCP `initialize` + `notifications/initialized` handshake.
    async fn init_client(client: &mut impl Transport<RoleClient>) {
        let init_req: rmcp::model::ClientJsonRpcMessage = serde_json::from_str(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize",
                "params":{"protocolVersion":"2025-11-25","capabilities":{},
                          "clientInfo":{"name":"test","version":"0.0.1"}}}"#,
        )
        .unwrap();
        <_ as Transport<RoleClient>>::send(client, init_req)
            .await
            .unwrap();
        let _ = <_ as Transport<RoleClient>>::receive(client)
            .await
            .unwrap();

        let notif: rmcp::model::ClientJsonRpcMessage = serde_json::from_str(
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        )
        .unwrap();
        <_ as Transport<RoleClient>>::send(client, notif)
            .await
            .unwrap();
    }

    /// Drive a single `tools/call` request and return the raw JSON response.
    async fn drive_call(
        client: &mut impl Transport<RoleClient>,
        id: u64,
        name: &str,
        args: serde_json::Value,
    ) -> serde_json::Value {
        let req: rmcp::model::ClientJsonRpcMessage = serde_json::from_value(json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "tools/call",
            "params": { "name": name, "arguments": args }
        }))
        .unwrap();
        <_ as Transport<RoleClient>>::send(client, req).await.unwrap();
        let resp = <_ as Transport<RoleClient>>::receive(client)
            .await
            .unwrap();
        serde_json::to_value(resp).unwrap()
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Test 1: list_tools returns 5 tools with correct namespaced names
    // ─────────────────────────────────────────────────────────────────────────
    #[tokio::test]
    async fn test_list_tools_returns_5_namespaced_tools() {
        let bridge = MockArtifactBridge::new();
        let (mut client, srv_handle) = spawn_server(bridge, Arc::new(AutoApproveGate));
        init_client(&mut client).await;
        let _running = srv_handle.await.unwrap();

        // Send tools/list
        let list_req: rmcp::model::ClientJsonRpcMessage = serde_json::from_str(
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
        )
        .unwrap();
        <_ as Transport<RoleClient>>::send(&mut client, list_req)
            .await
            .unwrap();

        let resp = <_ as Transport<RoleClient>>::receive(&mut client)
            .await
            .unwrap();
        let json_val = serde_json::to_value(&resp).unwrap();
        let tools = json_val["result"]["tools"].as_array().unwrap();

        assert_eq!(tools.len(), 5, "expected 5 tools");

        let names: Vec<&str> = tools
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();

        assert!(names.contains(&TOOL_ARTIFACT_LIST), "missing artifact_list");
        assert!(names.contains(&TOOL_ARTIFACT_GET), "missing artifact_get");
        assert!(
            names.contains(&TOOL_ARTIFACT_CREATE),
            "missing artifact_create"
        );
        assert!(
            names.contains(&TOOL_ARTIFACT_UPDATE),
            "missing artifact_update"
        );
        assert!(
            names.contains(&TOOL_ARTIFACT_HISTORY),
            "missing artifact_history"
        );
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Test 2: artifact_list calls bridge.list() and returns JSON
    // ─────────────────────────────────────────────────────────────────────────
    #[tokio::test]
    async fn test_artifact_list_calls_bridge() {
        let bridge = MockArtifactBridge::new();
        let bridge_ref = Arc::clone(&bridge);
        let (mut client, srv_handle) = spawn_server(bridge, Arc::new(AutoApproveGate));
        init_client(&mut client).await;
        let _running = srv_handle.await.unwrap();

        let session_id = "sess_00000000000000000000000000";
        let resp = drive_call(
            &mut client,
            2,
            TOOL_ARTIFACT_LIST,
            json!({ "session_id": session_id }),
        )
        .await;

        assert_eq!(
            bridge_ref.list_calls.lock().unwrap().len(),
            1,
            "list should have been called once"
        );
        assert!(resp["result"]["content"][0]["text"].is_string());
        assert_eq!(resp["result"]["isError"], json!(false));
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Test 3: artifact_get calls bridge.get() with correct artifact_id
    // ─────────────────────────────────────────────────────────────────────────
    #[tokio::test]
    async fn test_artifact_get_calls_bridge_with_id() {
        let bridge = MockArtifactBridge::new();
        let bridge_ref = Arc::clone(&bridge);
        let artifact_id = "art_00000000000000000000000000000042";

        let (mut client, srv_handle) = spawn_server(bridge, Arc::new(AutoApproveGate));
        init_client(&mut client).await;
        let _running = srv_handle.await.unwrap();

        let resp = drive_call(
            &mut client,
            2,
            TOOL_ARTIFACT_GET,
            json!({ "artifact_id": artifact_id }),
        )
        .await;

        let called = bridge_ref.get_calls.lock().unwrap().clone();
        assert_eq!(called.len(), 1, "get should have been called once");
        assert_eq!(called[0], artifact_id, "artifact_id should match");
        assert_eq!(resp["result"]["isError"], json!(false));
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Test 4: artifact_create — auto-approve → calls bridge.create()
    // ─────────────────────────────────────────────────────────────────────────
    #[tokio::test]
    async fn test_artifact_create_approve_calls_bridge() {
        let bridge = MockArtifactBridge::new();
        let bridge_ref = Arc::clone(&bridge);
        let session_id = "sess_00000000000000000000000000";

        let (mut client, srv_handle) = spawn_server(bridge, Arc::new(AutoApproveGate));
        init_client(&mut client).await;
        let _running = srv_handle.await.unwrap();

        let resp = drive_call(
            &mut client,
            2,
            TOOL_ARTIFACT_CREATE,
            json!({
                "session_id": session_id,
                "kind": "markdown",
                "title": "My Doc",
                "content": "# Hello"
            }),
        )
        .await;

        let called = bridge_ref.create_calls.lock().unwrap().clone();
        assert_eq!(called.len(), 1, "create should have been called once");
        assert_eq!(called[0].1, "markdown");
        assert_eq!(resp["result"]["isError"], json!(false));
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Test 5: artifact_create — auto-reject → returns error, no bridge call
    // ─────────────────────────────────────────────────────────────────────────
    #[tokio::test]
    async fn test_artifact_create_reject_returns_error() {
        let bridge = MockArtifactBridge::new();
        let bridge_ref = Arc::clone(&bridge);
        let session_id = "sess_00000000000000000000000000";

        let (mut client, srv_handle) = spawn_server(bridge, Arc::new(AutoRejectGate));
        init_client(&mut client).await;
        let _running = srv_handle.await.unwrap();

        let resp = drive_call(
            &mut client,
            2,
            TOOL_ARTIFACT_CREATE,
            json!({
                "session_id": session_id,
                "kind": "markdown",
                "title": "My Doc",
                "content": "# Hello"
            }),
        )
        .await;

        // Bridge should NOT have been called
        let called = bridge_ref.create_calls.lock().unwrap().len();
        assert_eq!(called, 0, "create should NOT have been called on rejection");

        // Result is an error
        assert_eq!(resp["result"]["isError"], json!(true));
        let text = resp["result"]["content"][0]["text"].as_str().unwrap();
        assert!(
            text.contains("rejected"),
            "error message should mention rejection, got: {text}"
        );
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Test 6: artifact_update — auto-approve → calls bridge.update()
    // ─────────────────────────────────────────────────────────────────────────
    #[tokio::test]
    async fn test_artifact_update_approve_calls_bridge() {
        let bridge = MockArtifactBridge::new();
        let bridge_ref = Arc::clone(&bridge);
        let artifact_id = "art_00000000000000000000000000000042";

        let (mut client, srv_handle) = spawn_server(bridge, Arc::new(AutoApproveGate));
        init_client(&mut client).await;
        let _running = srv_handle.await.unwrap();

        let resp = drive_call(
            &mut client,
            2,
            TOOL_ARTIFACT_UPDATE,
            json!({
                "artifact_id": artifact_id,
                "content": "# Updated",
                "description": "fix typo"
            }),
        )
        .await;

        let called = bridge_ref.update_calls.lock().unwrap().clone();
        assert_eq!(called.len(), 1, "update should have been called once");
        assert_eq!(called[0].0, artifact_id);
        assert_eq!(resp["result"]["isError"], json!(false));
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Test 7: artifact_update — auto-reject → returns error, no bridge call
    // ─────────────────────────────────────────────────────────────────────────
    #[tokio::test]
    async fn test_artifact_update_reject_returns_error() {
        let bridge = MockArtifactBridge::new();
        let bridge_ref = Arc::clone(&bridge);
        let artifact_id = "art_00000000000000000000000000000042";

        let (mut client, srv_handle) = spawn_server(bridge, Arc::new(AutoRejectGate));
        init_client(&mut client).await;
        let _running = srv_handle.await.unwrap();

        let resp = drive_call(
            &mut client,
            2,
            TOOL_ARTIFACT_UPDATE,
            json!({
                "artifact_id": artifact_id,
                "content": "# Updated"
            }),
        )
        .await;

        let called = bridge_ref.update_calls.lock().unwrap().len();
        assert_eq!(called, 0, "update should NOT have been called on rejection");

        assert_eq!(resp["result"]["isError"], json!(true));
        let text = resp["result"]["content"][0]["text"].as_str().unwrap();
        assert!(
            text.contains("rejected"),
            "error message should mention rejection, got: {text}"
        );
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Test 8: artifact_history returns version array
    // ─────────────────────────────────────────────────────────────────────────
    #[tokio::test]
    async fn test_artifact_history_returns_versions() {
        let bridge = MockArtifactBridge::new();
        let bridge_ref = Arc::clone(&bridge);
        let artifact_id = "art_00000000000000000000000000000042";

        let (mut client, srv_handle) = spawn_server(bridge, Arc::new(AutoApproveGate));
        init_client(&mut client).await;
        let _running = srv_handle.await.unwrap();

        let resp = drive_call(
            &mut client,
            2,
            TOOL_ARTIFACT_HISTORY,
            json!({ "artifact_id": artifact_id }),
        )
        .await;

        let called = bridge_ref.history_calls.lock().unwrap().clone();
        assert_eq!(called.len(), 1, "history should have been called once");
        assert_eq!(resp["result"]["isError"], json!(false));

        // Parse the returned content and verify it's a JSON array
        let text = resp["result"]["content"][0]["text"].as_str().unwrap();
        let parsed: serde_json::Value = serde_json::from_str(text).unwrap();
        assert!(
            parsed.is_array(),
            "history should return an array, got: {parsed}"
        );
        assert_eq!(
            parsed.as_array().unwrap().len(),
            2,
            "mock returns 2 versions"
        );
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Test 9: unknown tool name returns error
    // ─────────────────────────────────────────────────────────────────────────
    #[tokio::test]
    async fn test_unknown_tool_returns_error() {
        let bridge = MockArtifactBridge::new();
        let (mut client, srv_handle) = spawn_server(bridge, Arc::new(AutoApproveGate));
        init_client(&mut client).await;
        let _running = srv_handle.await.unwrap();

        let resp = drive_call(
            &mut client,
            2,
            "mcp__helios_artifact__nonexistent",
            json!({}),
        )
        .await;

        assert_eq!(resp["result"]["isError"], json!(true));
        let text = resp["result"]["content"][0]["text"].as_str().unwrap();
        assert!(
            text.contains("Unknown tool"),
            "error should mention Unknown tool, got: {text}"
        );
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Test 10: bridge error propagates as tool error
    // ─────────────────────────────────────────────────────────────────────────
    #[tokio::test]
    async fn test_bridge_error_propagates_as_tool_error() {
        struct FailingBridge;
        #[async_trait::async_trait]
        impl ArtifactServerBridge for FailingBridge {
            async fn list(&self, _: &str, _: Option<u32>) -> Result<Value, String> {
                Err("database unavailable".to_owned())
            }
            async fn get(&self, _: &str) -> Result<Value, String> {
                Err("not found".to_owned())
            }
            async fn create(
                &self,
                _: &str,
                _: &str,
                _: &str,
                _: &str,
            ) -> Result<Value, String> {
                Err("storage full".to_owned())
            }
            async fn update(&self, _: &str, _: &str, _: Option<&str>) -> Result<Value, String> {
                Err("conflict".to_owned())
            }
            async fn history(&self, _: &str) -> Result<Value, String> {
                Err("timeout".to_owned())
            }
        }

        let (mut client, srv_handle) = spawn_server(Arc::new(FailingBridge), Arc::new(AutoApproveGate));
        init_client(&mut client).await;
        let _running = srv_handle.await.unwrap();

        let resp = drive_call(
            &mut client,
            2,
            TOOL_ARTIFACT_LIST,
            json!({ "session_id": "sess_00000000000000000000000000" }),
        )
        .await;

        assert_eq!(resp["result"]["isError"], json!(true));
        let text = resp["result"]["content"][0]["text"].as_str().unwrap();
        assert!(
            text.contains("database unavailable"),
            "error should propagate bridge error message, got: {text}"
        );
    }
}
