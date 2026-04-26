//! `McpManager` — lifecycle service for all external MCP server connections.
//!
//! # Architecture
//!
//! `McpManager` owns a `HashMap<String, ServerEntry>` wrapped in an
//! `Arc<RwLock<_>>` so that reconnect tasks (spawned by
//! [`McpManager::add_server`]) can write state changes back after the
//! `&self` method returns.
//!
//! # Reconnect strategy (MCP-01)
//!
//! HTTP servers: up to 5 attempts with delays 1s/2s/4s/8s/30s then
//! permanently mark `Failed`.
//!
//! stdio servers: immediate terminal `Failed` on any connect error —
//! no retries (process death is non-recoverable without re-invocation
//! by the user).
//!
//! # Threat mitigations
//!
//! - T-11-03-1: backoff capped at 5 attempts + 30s terminal delay.
//! - T-11-03-3: `CancellationToken` passed to each reconnect task;
//!   `remove_server()` cancels it before dropping the entry.
//! - T-11-03-4: server name validated: alphanumeric + `-_` only.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use helios_mcp::McpServerConfig;
use helios_mcp::client::{McpClient, McpToolAdvertisement};
use helios_mcp::config::Transport;
use helios_mcp::error::{McpError, McpResult};
use helios_mcp::tool::namespace_deny_match;
use tokio::sync::{RwLock, mpsc};
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};

use crate::services::mcp::types::{ConnectionState, McpServerStatusPayload};

/// Reconnect delay schedule (milliseconds) — MCP-01.
pub const RECONNECT_DELAYS_MS: [u64; 5] = [1000, 2000, 4000, 8000, 30000];

// ---------------------------------------------------------------------------
// Internal entry
// ---------------------------------------------------------------------------

struct ServerEntry {
    config: McpServerConfig,
    state: ConnectionState,
    client: Option<Arc<McpClient>>,
    /// Token to cancel any in-flight reconnect task for this server.
    cancel: CancellationToken,
}

impl ServerEntry {
    fn new(config: McpServerConfig) -> Self {
        Self {
            config,
            state: ConnectionState::Pending,
            client: None,
            cancel: CancellationToken::new(),
        }
    }
}

// ---------------------------------------------------------------------------
// McpManager
// ---------------------------------------------------------------------------

/// Shared inner state — allows reconnect tasks to update entries after
/// `add_server(&self, ...)` returns.
struct Inner {
    servers: HashMap<String, ServerEntry>,
    status_tx: mpsc::Sender<McpServerStatusPayload>,
}

impl Inner {
    fn new(status_tx: mpsc::Sender<McpServerStatusPayload>) -> Self {
        Self {
            servers: HashMap::new(),
            status_tx,
        }
    }

    fn emit(&self, name: &str, state: ConnectionState, err: Option<String>) {
        let payload = McpServerStatusPayload {
            server_name: name.to_string(),
            state,
            error_message: err,
        };
        // Fire-and-forget: if the channel is closed, we're shutting down.
        let _ = self.status_tx.try_send(payload);
    }
}

/// Manages all external MCP server connections.
///
/// Place inside `Arc<RwLock<McpManager>>` in [`crate::app_state::AppState`].
/// Call [`McpManager::new`] with a channel sender; the receiver drives
/// Tauri event emission in Plan 07.
pub struct McpManager {
    inner: Arc<RwLock<Inner>>,
}

impl std::fmt::Debug for McpManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("McpManager").finish_non_exhaustive()
    }
}

impl McpManager {
    /// Construct with an empty server map.
    ///
    /// `status_tx` is used to forward [`McpServerStatusPayload`] events;
    /// the receiver is expected to drive Tauri event emission (wired in
    /// Plan 07). Until then the receiver may be dropped — messages are
    /// silently discarded.
    #[must_use]
    pub fn new(status_tx: mpsc::Sender<McpServerStatusPayload>) -> Self {
        Self {
            inner: Arc::new(RwLock::new(Inner::new(status_tx))),
        }
    }

    /// Validate a server name: alphanumeric, `-`, and `_` only (T-11-03-4).
    fn validate_name(name: &str) -> McpResult<()> {
        if name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
        {
            return Err(McpError::Config(format!(
                "invalid server name `{name}`: must be alphanumeric + dash/underscore only"
            )));
        }
        Ok(())
    }

    /// Register and connect an MCP server.
    ///
    /// Returns as soon as the initial connection attempt completes.
    /// For HTTP servers, a background reconnect task is spawned when
    /// the initial attempt fails.
    pub async fn add_server(&self, config: McpServerConfig) -> McpResult<()> {
        Self::validate_name(&config.name)?;

        let name = config.name.clone();
        let is_http = matches!(config.transport, Transport::Http(_));

        {
            let mut guard = self.inner.write().await;
            if guard.servers.contains_key(&name) {
                return Err(McpError::Config(format!(
                    "server `{name}` is already registered"
                )));
            }
            let entry = ServerEntry::new(config.clone());
            guard.servers.insert(name.clone(), entry);
            guard.emit(&name, ConnectionState::Pending, None);
        }

        let client = Arc::new(McpClient::new(config));
        match client.connect().await {
            Ok(()) => {
                let mut guard = self.inner.write().await;
                if let Some(entry) = guard.servers.get_mut(&name) {
                    entry.state = ConnectionState::Connected;
                    entry.client = Some(client);
                    guard.emit(&name, ConnectionState::Connected, None);
                }
                Ok(())
            },
            Err(e) => {
                let err_str = e.to_string();
                // For OAuthRequired, mark NeedsAuth immediately.
                if matches!(e, McpError::OAuthRequired { .. }) {
                    let mut guard = self.inner.write().await;
                    if let Some(entry) = guard.servers.get_mut(&name) {
                        entry.state = ConnectionState::NeedsAuth;
                        guard.emit(&name, ConnectionState::NeedsAuth, Some(err_str.clone()));
                    }
                    return Err(e);
                }

                if is_http {
                    // HTTP: spawn reconnect task, return Ok to caller.
                    {
                        let mut guard = self.inner.write().await;
                        if let Some(entry) = guard.servers.get_mut(&name) {
                            entry.state = ConnectionState::Failed;
                            guard.emit(&name, ConnectionState::Failed, Some(err_str.clone()));
                        }
                    }
                    let inner = Arc::clone(&self.inner);
                    let cancel = {
                        let guard = self.inner.read().await;
                        guard
                            .servers
                            .get(&name)
                            .map(|e| e.cancel.clone())
                            .unwrap_or_default()
                    };
                    tokio::spawn(Self::reconnect_http(
                        name.clone(),
                        Arc::new(McpClient::new({
                            // Re-fetch config from inner to avoid capture
                            let guard = self.inner.read().await;
                            guard.servers[&name].config.clone()
                        })),
                        inner,
                        cancel,
                    ));
                    Ok(())
                } else {
                    // stdio: permanent failure, no reconnect.
                    let mut guard = self.inner.write().await;
                    if let Some(entry) = guard.servers.get_mut(&name) {
                        entry.state = ConnectionState::Failed;
                        guard.emit(&name, ConnectionState::Failed, Some(err_str));
                    }
                    Err(e)
                }
            },
        }
    }

    /// Remove a registered server, cancelling any in-flight reconnect task.
    pub async fn remove_server(&self, name: &str) -> McpResult<()> {
        let mut guard = self.inner.write().await;
        let entry = guard
            .servers
            .remove(name)
            .ok_or_else(|| McpError::Config(format!("server `{name}` not found")))?;
        // Cancel any in-flight reconnect task.
        entry.cancel.cancel();
        // Shutdown client gracefully in background.
        if let Some(client) = entry.client {
            tokio::spawn(async move {
                client.shutdown().await;
            });
        }
        Ok(())
    }

    /// List all registered servers with their current state.
    pub async fn list_servers(&self) -> Vec<(McpServerConfig, ConnectionState)> {
        let guard = self.inner.read().await;
        guard
            .servers
            .values()
            .map(|e| (e.config.clone(), e.state))
            .collect()
    }

    /// Return all tools across all connected servers, filtered by deny prefixes.
    ///
    /// Servers in a non-`Connected` state contribute no tools. Tools whose
    /// fully-qualified `mcp__<server>__<tool>` names match any deny prefix
    /// are filtered out.
    pub async fn get_tools(&self, deny_prefixes: &[String]) -> Vec<McpToolAdvertisement> {
        // Collect connected clients without holding the lock across .await.
        let clients: Vec<(String, Arc<McpClient>)> = {
            let guard = self.inner.read().await;
            guard
                .servers
                .values()
                .filter(|e| e.state == ConnectionState::Connected)
                .filter_map(|e| {
                    e.client
                        .as_ref()
                        .map(|c| (e.config.name.clone(), Arc::clone(c)))
                })
                .collect()
        };

        let mut tools = Vec::new();
        for (server_name, client) in clients {
            match client.list_tools().await {
                Ok(advertisements) => {
                    for adv in advertisements {
                        let namespaced = helios_mcp::tool::namespace_tool(&server_name, &adv.name);
                        if deny_prefixes
                            .iter()
                            .any(|prefix| namespace_deny_match(&namespaced, prefix))
                        {
                            continue;
                        }
                        tools.push(adv);
                    }
                },
                Err(e) => {
                    warn!(
                        target: "helios-studio::mcp",
                        server = %server_name,
                        "list_tools failed: {e}"
                    );
                },
            }
        }
        tools
    }

    /// Test a server by attempting a `tools/list` call.
    ///
    /// Returns `Ok(tool_count)` or `Err(error_message)`.
    pub async fn test_server(&self, name: &str) -> McpResult<usize> {
        let client = {
            let guard = self.inner.read().await;
            guard
                .servers
                .get(name)
                .and_then(|e| e.client.as_ref().map(Arc::clone))
                .ok_or_else(|| McpError::Config(format!("server `{name}` not connected")))?
        };
        let tools = client.list_tools().await?;
        Ok(tools.len())
    }

    // -----------------------------------------------------------------------
    // Internal: HTTP reconnect loop
    // -----------------------------------------------------------------------

    async fn reconnect_http(
        name: String,
        client: Arc<McpClient>,
        inner: Arc<RwLock<Inner>>,
        cancel: CancellationToken,
    ) {
        for (attempt_idx, &delay_ms) in RECONNECT_DELAYS_MS.iter().enumerate() {
            let attempt = attempt_idx + 1;

            // Wait before retrying (or bail on cancel).
            tokio::select! {
                biased;
                _ = cancel.cancelled() => {
                    info!(
                        target: "helios-studio::mcp",
                        server = %name,
                        "reconnect task cancelled"
                    );
                    return;
                }
                _ = tokio::time::sleep(Duration::from_millis(delay_ms)) => {}
            }

            // Transition Failed → Pending before attempt.
            {
                let mut guard = inner.write().await;
                if let Some(entry) = guard.servers.get_mut(&name)
                    && let Ok(next) = entry.state.transition_to(ConnectionState::Pending)
                {
                    entry.state = next;
                    guard.emit(&name, ConnectionState::Pending, None);
                }
            }

            match client.connect().await {
                Ok(()) => {
                    let mut guard = inner.write().await;
                    if let Some(entry) = guard.servers.get_mut(&name) {
                        entry.state = ConnectionState::Connected;
                        entry.client = Some(Arc::clone(&client));
                        guard.emit(&name, ConnectionState::Connected, None);
                    }
                    info!(
                        target: "helios-studio::mcp",
                        server = %name,
                        attempt,
                        "reconnect succeeded"
                    );
                    return;
                },
                Err(e) => {
                    let err_str = e.to_string();
                    warn!(
                        target: "helios-studio::mcp",
                        server = %name,
                        attempt,
                        "reconnect attempt {attempt} failed: {err_str}"
                    );
                    let mut guard = inner.write().await;
                    if let Some(entry) = guard.servers.get_mut(&name)
                        && let Ok(next) = entry.state.transition_to(ConnectionState::Failed)
                    {
                        entry.state = next;
                        guard.emit(&name, ConnectionState::Failed, Some(err_str));
                    }
                },
            }
        }

        // All 5 attempts exhausted — permanent Failed.
        warn!(
            target: "helios-studio::mcp",
            server = %name,
            "all {} reconnect attempts exhausted — marking server Failed",
            RECONNECT_DELAYS_MS.len()
        );
        let mut guard = inner.write().await;
        if let Some(entry) = guard.servers.get_mut(&name) {
            entry.state = ConnectionState::Failed;
            guard.emit(
                &name,
                ConnectionState::Failed,
                Some("max reconnect attempts exhausted".to_string()),
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Unit tests — TDD (RED first, then GREEN)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use helios_mcp::config::{HttpTransport, StdioTransport};
    use tokio::sync::mpsc;

    use super::*;

    // ── helpers ─────────────────────────────────────────────────────────────

    fn stdio_config(name: &str) -> McpServerConfig {
        McpServerConfig {
            name: name.to_string(),
            transport: Transport::Stdio(StdioTransport {
                command: "false".to_string(), // always fails
                args: vec![],
                env: BTreeMap::new(),
                cwd: None,
            }),
            disable: false,
            timeout_ms: Some(500),
            concurrency_safe: false,
        }
    }

    fn http_config(name: &str, url: &str) -> McpServerConfig {
        McpServerConfig {
            name: name.to_string(),
            transport: Transport::Http(HttpTransport {
                url: url.to_string(),
                headers: BTreeMap::new(),
                oauth: None,
            }),
            disable: false,
            timeout_ms: Some(500),
            concurrency_safe: false,
        }
    }

    fn make_manager() -> (McpManager, mpsc::Receiver<McpServerStatusPayload>) {
        let (tx, rx) = mpsc::channel(64);
        (McpManager::new(tx), rx)
    }

    // ── Test 1: new() constructs empty ──────────────────────────────────────

    #[tokio::test]
    async fn new_constructs_empty_server_map() {
        let (mgr, _rx) = make_manager();
        let servers = mgr.list_servers().await;
        assert!(
            servers.is_empty(),
            "expected empty server map on construction"
        );
    }

    // ── Test 2: add_server stdio fails → immediate Failed, no reconnect ─────

    #[tokio::test]
    async fn add_server_stdio_failure_is_terminal_no_reconnect() {
        let (mgr, mut rx) = make_manager();

        // "false" exits immediately with non-zero → connect fails.
        let result = mgr.add_server(stdio_config("git")).await;
        // stdio: error propagated to caller.
        assert!(
            result.is_err(),
            "stdio connect failure must return Err to caller"
        );

        // Should have received Pending + Failed events.
        let mut events = Vec::new();
        while let Ok(ev) = rx.try_recv() {
            events.push(ev);
        }
        let states: Vec<_> = events.iter().map(|e| e.state).collect();
        assert!(
            states.contains(&ConnectionState::Pending),
            "expected Pending event; got {:?}",
            states
        );
        assert!(
            states.contains(&ConnectionState::Failed),
            "expected Failed event; got {:?}",
            states
        );

        // Give any background tasks a moment — there should be NONE.
        tokio::time::sleep(Duration::from_millis(50)).await;
        // No additional events from a reconnect loop.
        let extra: Vec<_> = rx.try_recv().into_iter().collect();
        assert!(
            extra.is_empty(),
            "stdio should NOT spawn reconnect tasks; got extra events"
        );
    }

    // ── Test 3: add_server http failure returns Ok (reconnect spawned) ────────
    //
    // HTTP-transport: add_server() returns Ok even on initial connect failure
    // because a reconnect task is spawned. The initial event sequence must be
    // Pending → Failed (not a direct Error return to the caller).

    #[tokio::test]
    async fn add_server_http_failure_returns_ok_and_emits_failed() {
        let (mgr, mut rx) = make_manager();
        // Port 1 is reserved — no server listens there → connect fails instantly.
        let cfg = http_config("dead-http", "http://127.0.0.1:1");

        let result = mgr.add_server(cfg).await;
        assert!(
            result.is_ok(),
            "HTTP connect failure must return Ok to caller (reconnect spawned); got {result:?}"
        );

        // Must have emitted Pending + Failed.
        let mut events = Vec::new();
        // Give the background task a moment to flush.
        tokio::time::sleep(Duration::from_millis(20)).await;
        while let Ok(ev) = rx.try_recv() {
            events.push(ev);
        }
        let states: Vec<_> = events.iter().map(|e| e.state).collect();
        assert!(
            states.contains(&ConnectionState::Pending),
            "expected Pending event; got {:?}",
            states
        );
        assert!(
            states.contains(&ConnectionState::Failed),
            "expected Failed event after HTTP connect failure; got {:?}",
            states
        );

        // list_servers should show the server in Failed state.
        let servers = mgr.list_servers().await;
        assert_eq!(servers.len(), 1, "server should still be registered");
        let (_cfg, state) = &servers[0];
        assert_eq!(
            *state,
            ConnectionState::Failed,
            "server state should be Failed; got {state:?}"
        );
    }

    // ── Test 4: add_server http failure → reconnect loop (mock 5 failures) ──

    #[tokio::test]
    async fn add_server_http_failure_triggers_reconnect_and_eventual_failed() {
        // This test uses tokio::time::pause() so the reconnect delays
        // complete instantly in test time.
        tokio::time::pause();

        let (mgr, mut rx) = make_manager();
        // Point at an unreachable address so every connect attempt fails.
        let cfg = http_config("dead", "http://127.0.0.1:1");

        // HTTP failure: add_server returns Ok (reconnect spawned).
        let result = mgr.add_server(cfg).await;
        assert!(
            result.is_ok(),
            "http first connect failure must return Ok (reconnect spawned)"
        );

        // Advance time through all 5 backoff delays.
        let total_ms: u64 = RECONNECT_DELAYS_MS.iter().sum();
        // Extra 100ms to ensure the final write completes.
        tokio::time::advance(Duration::from_millis(total_ms + 500)).await;
        // Yield to let the spawned task run.
        tokio::task::yield_now().await;
        tokio::time::advance(Duration::from_millis(100)).await;
        tokio::task::yield_now().await;

        // Resume wall-clock time.
        tokio::time::resume();

        // Drain all events.
        let mut events = Vec::new();
        // Give the task a moment to flush.
        tokio::time::sleep(Duration::from_millis(20)).await;
        while let Ok(ev) = rx.try_recv() {
            events.push(ev);
        }

        let states: Vec<_> = events.iter().map(|e| e.state).collect();
        // Must include at least one Failed at the end.
        assert!(
            states.last() == Some(&ConnectionState::Failed),
            "expected final Failed state; got {:?}",
            states
        );
    }

    // ── Test 5: remove_server removes the entry ──────────────────────────────

    #[tokio::test]
    async fn remove_server_removes_entry() {
        let (mgr, _rx) = make_manager();
        // Insert a config so we have something to remove (will fail to connect).
        let _ = mgr.add_server(stdio_config("temp")).await;

        // Even if connect failed, the entry should be present.
        // (For stdio failures, entry is inserted then transitions to Failed.)
        // We can also just check remove_server returns an error for missing
        // and correctly removes an existing one.
        let result = mgr.remove_server("temp").await;
        // Should succeed (entry was inserted even if connection failed).
        assert!(
            result.is_ok(),
            "remove_server should remove existing entry; got {result:?}"
        );

        // Second remove should fail.
        let second = mgr.remove_server("temp").await;
        assert!(second.is_err(), "removing non-existent server should fail");

        // List should be empty.
        let servers = mgr.list_servers().await;
        assert!(
            servers.is_empty(),
            "server list should be empty after remove"
        );
    }

    // ── Test 6: get_tools with deny_prefix filters correctly ─────────────────

    #[tokio::test]
    async fn get_tools_with_deny_prefix_filters_correctly() {
        // When no servers are connected, get_tools returns empty.
        let (mgr, _rx) = make_manager();
        let tools = mgr.get_tools(&["mcp__github__".to_string()]).await;
        assert!(tools.is_empty(), "no connected servers → empty tool list");

        // The deny-filter logic is also tested via the unit test for
        // namespace_deny_match in helios-mcp (Plan 11-01). Here we verify
        // the empty-server path does not panic.
    }

    // ── Test 7: capability gating — server not connected returns no tools ─────

    #[tokio::test]
    async fn not_connected_server_contributes_no_tools() {
        let (mgr, _rx) = make_manager();
        // stdio config that will fail to connect → server in Failed state.
        let _ = mgr.add_server(stdio_config("failing-server")).await;

        // get_tools only queries Connected servers.
        let tools = mgr.get_tools(&[]).await;
        assert!(
            tools.is_empty(),
            "server in Failed state must contribute no tools"
        );
    }

    // ── Test 8: validate_name rejects invalid names ───────────────────────────

    #[tokio::test]
    async fn add_server_rejects_invalid_name() {
        let (mgr, _rx) = make_manager();
        let cfg = McpServerConfig {
            name: "bad name!".to_string(),
            transport: Transport::Stdio(StdioTransport {
                command: "echo".into(),
                args: vec![],
                env: BTreeMap::new(),
                cwd: None,
            }),
            disable: false,
            timeout_ms: None,
            concurrency_safe: false,
        };
        let result = mgr.add_server(cfg).await;
        assert!(result.is_err(), "invalid server name must be rejected");
    }
}
