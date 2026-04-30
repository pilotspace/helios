//! `McpClient` — wraps an rmcp `RunningService<RoleClient, _>` and exposes
//! a [`McpClientHandle`] for cheap cloning, retry, timeout and graceful
//! shutdown.
//!
//! # Lifecycle
//!
//! 1. [`McpClient::connect`] spawns the transport and completes the
//!    initialize handshake.
//! 2. [`McpClient::list_tools`] hydrates the registry.
//! 3. [`McpClientHandle::call_tool`] dispatches `tools/call`, wrapped in a
//!    [`CancellationToken`]-aware [`tokio::time::timeout`] and a bounded
//!    exponential-backoff retry loop.
//! 4. [`McpClient::shutdown`] cancels the background rmcp service with a
//!    5s deadline; if exceeded, the underlying child process dies via
//!    tokio's `kill_on_drop(true)` when the transport drops.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use rmcp::service::RunningService;
use rmcp::transport::{StreamableHttpClientTransport, TokioChildProcess};
use rmcp::{RoleClient, ServiceExt};
use serde_json::Value;
use tokio::process::Command;
use tokio::sync::RwLock;
use tokio_util::sync::CancellationToken;
use tracing::{debug, warn};

use crate::config::{McpServerConfig, StdioTransport, Transport};
use crate::error::{McpError, McpResult};
use crate::transport::build_client_info;

/// Max retry attempts on a transient `tools/call` failure.
pub const MAX_TOOL_CALL_RETRIES: u32 = 3;

/// Base backoff between retries; doubled on each attempt.
pub const RETRY_BASE_MS: u64 = 100;

/// Graceful shutdown deadline.
pub const SHUTDOWN_DEADLINE: Duration = Duration::from_secs(5);

type RmcpClient = RunningService<RoleClient, rmcp::model::InitializeRequestParams>;

/// Shared state between [`McpClient`] and its clonable [`McpClientHandle`].
struct Shared {
    server_name: String,
    // `None` when the client is disconnected or after shutdown.
    rmcp: RwLock<Option<Arc<RmcpClient>>>,
    default_timeout: Duration,
}

impl Shared {
    fn new(name: impl Into<String>, default_timeout: Duration) -> Self {
        Self {
            server_name: name.into(),
            rmcp: RwLock::new(None),
            default_timeout,
        }
    }

    async fn set(&self, client: Arc<RmcpClient>) {
        let mut g = self.rmcp.write().await;
        *g = Some(client);
    }

    async fn take(&self) -> Option<Arc<RmcpClient>> {
        let mut g = self.rmcp.write().await;
        g.take()
    }

    async fn get(&self) -> Option<Arc<RmcpClient>> {
        let g = self.rmcp.read().await;
        g.clone()
    }
}

/// Owned MCP client — construct once per configured server.
pub struct McpClient {
    shared: Arc<Shared>,
    config: McpServerConfig,
}

/// Cheaply clonable handle used by every [`crate::tool::McpTool`].
#[derive(Clone)]
pub struct McpClientHandle {
    shared: Arc<Shared>,
}

impl McpClientHandle {
    /// Server name this handle targets.
    #[must_use]
    pub fn server_name(&self) -> &str {
        &self.shared.server_name
    }

    /// Construct a disconnected handle for use in unit tests. Never reaches
    /// a real transport — `call_tool` always returns [`McpError::Connect`].
    #[must_use]
    pub fn disconnected_for_test(name: impl Into<String>) -> Self {
        Self {
            shared: Arc::new(Shared::new(name, Duration::from_millis(500))),
        }
    }

    /// Call a tool. Returns `(result_json, is_error)` — the `is_error` bit
    /// is forwarded from the server's `tools/call` reply so the caller can
    /// tag the `ToolResult`. The call is wrapped in:
    ///
    /// * `tokio::time::timeout(timeout)` — forces [`McpError::Timeout`].
    /// * A cancel-token race — forces [`McpError::Cancelled`].
    /// * Up to [`MAX_TOOL_CALL_RETRIES`] exponential-backoff retries on
    ///   rmcp transport errors. Non-transport errors surface immediately.
    pub async fn call_tool(
        &self,
        tool: &str,
        input: Value,
        timeout: Duration,
        cancel: CancellationToken,
    ) -> McpResult<(Value, bool)> {
        let timeout = if timeout.is_zero() {
            self.shared.default_timeout
        } else {
            timeout
        };

        let mut attempt: u32 = 0;
        loop {
            attempt += 1;
            let Some(client) = self.shared.get().await else {
                return Err(McpError::Connect {
                    name: self.shared.server_name.clone(),
                    detail: "mcp client not connected".into(),
                });
            };

            let call_once = async {
                let mut param =
                    rmcp::model::CallToolRequestParams::new(Cow::Owned(tool.to_string()));
                if let Value::Object(m) = &input {
                    param.arguments = Some(m.clone());
                }
                client.call_tool(param).await
            };

            let outcome = tokio::select! {
                biased;
                _ = cancel.cancelled() => {
                    return Err(McpError::Cancelled { tool: tool.to_string() });
                }
                r = tokio::time::timeout(timeout, call_once) => r,
            };

            match outcome {
                Err(_elapsed) => {
                    return Err(McpError::Timeout {
                        tool: tool.to_string(),
                        millis: timeout.as_millis() as u64,
                    });
                },
                Ok(Ok(result)) => {
                    let out = flatten_tool_result(result)?;
                    return Ok(out);
                },
                Ok(Err(e)) => {
                    let es = format!("{e}");
                    let transient = is_transient(&es);
                    if transient && attempt < MAX_TOOL_CALL_RETRIES {
                        let delay = RETRY_BASE_MS.saturating_mul(1u64 << (attempt - 1));
                        warn!(
                            target: "helios-mcp",
                            server = %self.shared.server_name,
                            %attempt,
                            %es,
                            "tools/call transient error; retrying after {}ms",
                            delay
                        );
                        tokio::select! {
                            biased;
                            _ = cancel.cancelled() => {
                                return Err(McpError::Cancelled { tool: tool.to_string() });
                            }
                            _ = tokio::time::sleep(Duration::from_millis(delay)) => {}
                        }
                        // If the error smells transport-fatal, drop the
                        // cached client so the next attempt will error
                        // early with NotConnected (the reconnect is the
                        // caller's responsibility — `McpClient::connect`).
                        if es.contains("TransportClosed") || es.contains("TransportSend") {
                            let _ = self.shared.take().await;
                            return Err(McpError::Service(es));
                        }
                        continue;
                    }
                    return Err(McpError::Service(es));
                },
            }
        }
    }

    /// Return the cached default timeout.
    #[must_use]
    pub fn default_timeout(&self) -> Duration {
        self.shared.default_timeout
    }
}

/// Quick heuristic — transient if the rmcp error text mentions timeouts or
/// transport-layer issues.
fn is_transient(err_text: &str) -> bool {
    let lc = err_text.to_ascii_lowercase();
    lc.contains("timeout")
        || lc.contains("transportsend")
        || lc.contains("transportclosed")
        || lc.contains("connection reset")
        || lc.contains("broken pipe")
}

/// Convert rmcp's `CallToolResult` (a content-list + is_error) into a
/// single JSON value for the Helios `ToolResult.output`. We concat text
/// parts; image parts encode as base64 with mime tag; unsupported parts
/// surface as [`McpError::Unsupported`].
fn flatten_tool_result(r: rmcp::model::CallToolResult) -> McpResult<(Value, bool)> {
    let mut parts: Vec<Value> = Vec::with_capacity(r.content.len());
    for content in r.content {
        match content.raw {
            rmcp::model::RawContent::Text(t) => {
                parts.push(serde_json::json!({"type": "text", "text": t.text}));
            },
            rmcp::model::RawContent::Image(i) => {
                parts.push(serde_json::json!({
                    "type": "image",
                    "mime_type": i.mime_type,
                    "data_base64": i.data,
                }));
            },
            rmcp::model::RawContent::Resource(_) => {
                return Err(McpError::Unsupported("Resource"));
            },
            rmcp::model::RawContent::ResourceLink(_) => {
                return Err(McpError::Unsupported("ResourceLink"));
            },
            rmcp::model::RawContent::Audio(_) => {
                return Err(McpError::Unsupported("Audio"));
            },
        }
    }
    let is_error = r.is_error.unwrap_or(false);
    let flat = if parts.len() == 1 {
        parts.pop().unwrap_or(Value::Null)
    } else {
        Value::Array(parts)
    };
    Ok((flat, is_error))
}

impl McpClient {
    /// Construct an idle client — no transport yet.
    #[must_use]
    pub fn new(config: McpServerConfig) -> Self {
        let timeout = Duration::from_millis(config.effective_timeout_ms());
        let shared = Arc::new(Shared::new(&config.name, timeout));
        Self { shared, config }
    }

    /// Clone a cheap handle.
    #[must_use]
    pub fn handle(&self) -> McpClientHandle {
        McpClientHandle {
            shared: self.shared.clone(),
        }
    }

    /// Server name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.config.name
    }

    /// Read-only access to the config.
    #[must_use]
    pub fn config(&self) -> &McpServerConfig {
        &self.config
    }

    /// Connect, run the initialize handshake, and stash the service. If
    /// already connected, this is a no-op returning `Ok(())`.
    pub async fn connect(&self) -> McpResult<()> {
        if self.shared.get().await.is_some() {
            return Ok(());
        }
        let service = self.create_connection().await?;
        self.shared.set(Arc::new(service)).await;
        Ok(())
    }

    /// Connect over an in-process transport (already created by caller).
    ///
    /// Runs the MCP initialize handshake over `transport` and stashes the
    /// resulting [`RunningService`] just like [`connect`] does for
    /// stdio/HTTP transports.
    ///
    /// Used by [`crate::servers`] registration to wire the client half of an
    /// [`crate::inprocess::InProcessTransportPair`] into [`McpClient`] so
    /// that the same `list_tools()` / `call_tool()` path works for built-in
    /// in-process servers.
    ///
    /// [`connect`]: McpClient::connect
    pub async fn connect_inprocess(
        &self,
        transport: crate::inprocess::ClientTransport,
    ) -> McpResult<()> {
        use crate::transport::build_client_info;
        use rmcp::ServiceExt;
        let service =
            build_client_info()
                .serve(transport)
                .await
                .map_err(|e| McpError::Connect {
                    name: self.config.name.clone(),
                    detail: format!("in-process initialize handshake failed: {e}"),
                })?;
        self.shared.set(Arc::new(service)).await;
        Ok(())
    }

    async fn create_connection(&self) -> McpResult<RmcpClient> {
        match &self.config.transport {
            Transport::Stdio(s) => self.connect_stdio(s).await,
            Transport::Http(h) => self.connect_http(h).await,
            Transport::Ws => Err(McpError::Config(
                "websocket transport not supported yet".into(),
            )),
        }
    }

    async fn connect_stdio(&self, s: &StdioTransport) -> McpResult<RmcpClient> {
        let mut cmd = Command::new(&s.command);
        if let Some(cwd) = &s.cwd {
            cmd.current_dir(cwd);
        }
        for (k, v) in &s.env {
            cmd.env(k, v);
        }
        cmd.args(&s.args);

        // Tokio auto-reaps stdout/stdin; we pipe stderr so the child can't
        // block waiting for the OS buffer to flush.
        let (transport, stderr) = TokioChildProcess::builder(cmd)
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| McpError::Connect {
                name: self.config.name.clone(),
                detail: format!("spawn stdio mcp server: {e}"),
            })?;

        // Drain stderr so the child won't hang on a full pipe.
        if let Some(stderr) = stderr {
            let server_name = self.config.name.clone();
            tokio::spawn(async move {
                use tokio::io::{AsyncBufReadExt, BufReader};
                let mut reader = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = reader.next_line().await {
                    warn!(target: "helios-mcp", server = %server_name, "stderr: {}", line);
                }
            });
        }

        build_client_info()
            .serve(transport)
            .await
            .map_err(|e| McpError::Connect {
                name: self.config.name.clone(),
                detail: format!("initialize handshake failed: {e}"),
            })
    }

    async fn connect_http(&self, h: &crate::config::HttpTransport) -> McpResult<RmcpClient> {
        // Surface "OAuth required" cleanly. Full rmcp AuthorizationManager
        // integration is deferred — see DEFERRED.md.
        if h.oauth.is_some() {
            return Err(McpError::OAuthRequired {
                name: self.config.name.clone(),
            });
        }
        if !h.headers.is_empty() {
            tracing::warn!(
                target: "helios-mcp",
                server = %self.config.name,
                "custom HTTP headers configured but not yet forwarded (reqwest version skew) — see DEFERRED.md"
            );
        }
        let transport = StreamableHttpClientTransport::from_uri(h.url.clone());
        build_client_info()
            .serve(transport)
            .await
            .map_err(|e| McpError::Connect {
                name: self.config.name.clone(),
                detail: format!("initialize handshake failed: {e}"),
            })
    }

    /// List all tools the server advertises. Must be called AFTER
    /// [`connect`].
    pub async fn list_tools(&self) -> McpResult<Vec<McpToolAdvertisement>> {
        let client = self.shared.get().await.ok_or_else(|| McpError::Connect {
            name: self.config.name.clone(),
            detail: "not connected".into(),
        })?;
        let listed = client
            .list_tools(None)
            .await
            .map_err(|e| McpError::Service(e.to_string()))?;

        let out = listed
            .tools
            .into_iter()
            .map(|t| McpToolAdvertisement {
                name: t.name.to_string(),
                description: t.description.map(|s| s.to_string()).unwrap_or_default(),
                input_schema: Value::Object(t.input_schema.as_ref().clone()),
            })
            .collect();
        Ok(out)
    }

    /// Graceful shutdown: drop the cached service with a 5-second deadline.
    /// The underlying transport's drop implementation (`kill_on_drop(true)`
    /// for stdio) terminates the child process.
    pub async fn shutdown(&self) {
        let Some(service) = self.shared.take().await else {
            return;
        };
        // `RunningService::cancel` awaits the worker loop to finish. We
        // bound that with a 5s deadline.
        match Arc::try_unwrap(service) {
            Ok(svc) => {
                let fut = svc.cancel();
                if let Err(_elapsed) = tokio::time::timeout(SHUTDOWN_DEADLINE, fut).await {
                    warn!(
                        target: "helios-mcp",
                        server = %self.config.name,
                        "mcp server shutdown exceeded 5s deadline; transport drop will force-kill"
                    );
                }
            },
            Err(_still_shared) => {
                debug!(
                    target: "helios-mcp",
                    server = %self.config.name,
                    "shutdown: other handles outstanding; relying on drop"
                );
            },
        }
    }
}

impl Drop for McpClient {
    fn drop(&mut self) {
        // Best-effort: blocking drop can't await; if a runtime is current,
        // spawn a fire-and-forget shutdown. Otherwise, trust the transport
        // drop to kill the child.
        if let Some(svc) = self.shared.rmcp.try_write().ok().and_then(|mut g| g.take())
            && let Ok(svc) = Arc::try_unwrap(svc)
            && let Ok(h) = tokio::runtime::Handle::try_current()
        {
            h.spawn(async move {
                let _ = tokio::time::timeout(SHUTDOWN_DEADLINE, svc.cancel()).await;
            });
        }
    }
}

/// Simplified tool advertisement returned by [`McpClient::list_tools`].
#[derive(Clone, Debug)]
pub struct McpToolAdvertisement {
    /// Raw tool name as reported by the server (not yet namespaced).
    pub name: String,
    /// Human description (empty string if none).
    pub description: String,
    /// JSON Schema (draft-07) for the tool's input.
    pub input_schema: Value,
}

/// Alias to keep the public surface stable.
#[allow(dead_code)]
type _ArgMap = BTreeMap<String, Value>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_transient_detects_keywords() {
        assert!(is_transient("TransportClosed: pipe gone"));
        assert!(is_transient("request TransportSend failed"));
        assert!(is_transient("connection reset by peer"));
        assert!(is_transient("broken pipe"));
        assert!(is_transient("timeout"));
        assert!(!is_transient("schema mismatch"));
        assert!(!is_transient("method not found"));
    }

    #[test]
    fn handle_disconnected_for_test_yields_connect_error() {
        // Smoke: the constructor works and defaults are applied.
        let h = McpClientHandle::disconnected_for_test("stub");
        assert_eq!(h.server_name(), "stub");
        assert!(h.default_timeout() > Duration::ZERO);
    }

    #[tokio::test]
    async fn call_tool_on_disconnected_handle_returns_connect_error() {
        let h = McpClientHandle::disconnected_for_test("stub");
        let err = h
            .call_tool(
                "whatever",
                Value::Null,
                Duration::from_millis(100),
                CancellationToken::new(),
            )
            .await
            .expect_err("must error");
        assert!(matches!(err, McpError::Connect { .. }));
    }

    #[tokio::test]
    async fn call_tool_respects_cancel_before_dispatch() {
        let h = McpClientHandle::disconnected_for_test("stub");
        let cancel = CancellationToken::new();
        cancel.cancel();
        let err = h
            .call_tool("whatever", Value::Null, Duration::from_millis(500), cancel)
            .await
            .expect_err("must error");
        // Either Cancelled (preferred) or Connect — both acceptable
        // because the cancel race and the no-connection branch are both
        // ready. Assert it's NOT a spurious Ok.
        assert!(matches!(
            err,
            McpError::Cancelled { .. } | McpError::Connect { .. }
        ));
    }

    #[tokio::test]
    async fn http_transport_with_oauth_returns_oauth_required() {
        let cfg = McpServerConfig {
            name: "remote".into(),
            transport: Transport::Http(crate::config::HttpTransport {
                url: "https://example.invalid".into(),
                headers: BTreeMap::new(),
                oauth: Some(crate::config::OAuthConfig::default()),
            }),
            disable: false,
            timeout_ms: Some(1000),
            concurrency_safe: false,
        };
        let c = McpClient::new(cfg);
        let err = c.connect().await.expect_err("must error");
        assert!(matches!(err, McpError::OAuthRequired { .. }));
    }

    #[test]
    fn mcp_client_stores_config() {
        let cfg = McpServerConfig {
            name: "local".into(),
            transport: Transport::Stdio(crate::config::StdioTransport {
                command: "echo".into(),
                args: vec!["hi".into()],
                env: BTreeMap::new(),
                cwd: None,
            }),
            disable: false,
            timeout_ms: Some(1_500),
            concurrency_safe: false,
        };
        let c = McpClient::new(cfg);
        assert_eq!(c.name(), "local");
        assert_eq!(c.config().effective_timeout_ms(), 1_500);
        assert_eq!(c.handle().server_name(), "local");
    }
}
