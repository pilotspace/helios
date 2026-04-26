//! Skeleton helios-memory MCP server.
//!
//! Verbs (`search`, `timeline`, `recall`) are deferred to v1.1 (MCP-07).
//! The server registers under the `mcp__helios_memory__*` namespace
//! and returns an empty tools list until MCP-07 ships.
//!
//! # Why a skeleton?
//!
//! The three namespaces (`helios-artifact`, `helios-session`, `helios-memory`)
//! must exist in the tool registry from day one so:
//! 1. The UI can display "Built-in Servers" with the correct `Connected` state.
//! 2. [`McpManager::get_tools`] deny-prefix routing can reject by prefix.
//!
//! MCP-07 will replace this skeleton with real memory verbs (Lunaris-backed
//! hybrid RRF recall) without changing the registration machinery.

use rmcp::{ServerHandler, model::{Implementation, ServerCapabilities, ServerInfo}};

/// Skeleton in-process MCP server for memory/recall operations.
///
/// Returns an empty tool list and `method_not_found` for all tool calls.
/// Real verbs are deferred to MCP-07 (v1.1).
///
/// Construct via [`HeliosMemoryServer::new`] and pass to
/// [`rmcp::serve_server`] inside a `tokio::spawn`.
pub struct HeliosMemoryServer;

impl HeliosMemoryServer {
    /// Create a new memory skeleton server.
    #[must_use]
    pub fn new() -> Self {
        Self
    }
}

impl Default for HeliosMemoryServer {
    fn default() -> Self {
        Self::new()
    }
}

impl ServerHandler for HeliosMemoryServer {
    fn get_info(&self) -> ServerInfo {
        ServerInfo::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new(
                "helios-memory",
                env!("CARGO_PKG_VERSION"),
            ))
    }

    // list_tools() default returns ListToolsResult::default() (empty tools vec).
    // call_tool()  default returns McpError::method_not_found.
    // Both satisfy the MCP-04 "empty list, method_not_found" contract.
}

#[cfg(test)]
mod tests {
    use rmcp::{RoleClient, ServiceExt, transport::Transport};
    use serde_json::json;

    use super::HeliosMemoryServer;
    use crate::inprocess::InProcessTransportPair;

    // ── Transport helpers ────────────────────────────────────────────────────

    /// Spin up a memory skeleton server.
    ///
    /// Returns `(ClientTransport, JoinHandle)`. The caller MUST send the
    /// `initialize` request and receive the response before calling
    /// `.await` on the `JoinHandle` to get the `RunningService`.
    fn spawn_server() -> (
        crate::inprocess::ClientTransport,
        tokio::task::JoinHandle<
            rmcp::service::RunningService<rmcp::RoleServer, HeliosMemoryServer>,
        >,
    ) {
        let (client_t, server_t) = InProcessTransportPair::with_default_buffer().split();
        let server = HeliosMemoryServer::new();
        let handle = tokio::spawn(async move {
            ServiceExt::<rmcp::RoleServer>::serve(server, server_t)
                .await
                .expect("server init failed")
        });
        (client_t, handle)
    }

    /// Drive the MCP `initialize` + `notifications/initialized` handshake.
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

    // ── Test 1: list_tools() returns empty tool list ─────────────────────────

    #[tokio::test]
    async fn list_tools_returns_empty() {
        let (mut client, srv_handle) = spawn_server();
        init_client(&mut client).await;
        let _running = srv_handle.await.unwrap();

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
        let tools = json_val["result"]["tools"]
            .as_array()
            .expect("tools should be an array");

        assert!(
            tools.is_empty(),
            "helios-memory must return empty tool list in v1; got {:?}",
            tools
        );
    }

    // ── Test 2: call_tool() returns error for any tool name ─────────────────

    #[tokio::test]
    async fn call_tool_returns_error() {
        let (mut client, srv_handle) = spawn_server();
        init_client(&mut client).await;
        let _running = srv_handle.await.unwrap();

        let call_req: rmcp::model::ClientJsonRpcMessage = serde_json::from_value(json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": { "name": "nonexistent_tool", "arguments": {} }
        }))
        .unwrap();
        <_ as Transport<RoleClient>>::send(&mut client, call_req)
            .await
            .unwrap();

        let resp = <_ as Transport<RoleClient>>::receive(&mut client)
            .await
            .unwrap();
        let json_val = serde_json::to_value(&resp).unwrap();

        // MCP error response has an "error" key (not "result").
        assert!(
            json_val.get("error").is_some(),
            "call_tool on skeleton server must return an MCP error; got: {}",
            json_val
        );
    }
}
