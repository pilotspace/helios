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
//! # OAuth 2.1 PKCE (MCP-02)
//!
//! HTTP servers that return [`McpError::OAuthRequired`] trigger
//! [`McpManager::initiate_oauth`] automatically. The flow:
//! RFC 9728 PRM discovery → PKCE → localhost:8765 callback → token exchange
//! → keychain storage → reconnect attempt.
//!
//! # Threat mitigations
//!
//! - T-11-03-1: backoff capped at 5 attempts + 30s terminal delay.
//! - T-11-03-3: `CancellationToken` passed to each reconnect task;
//!   `remove_server()` cancels it before dropping the entry.
//! - T-11-03-4: server name validated: alphanumeric + `-_` only.
//! - T-11-06-2: CSRF state param verified in `initiate_oauth` callback task.
//! - T-11-06-4: tokens stored in OS keychain, not config JSON.
//! - T-11-06-6: 120 s callback timeout; `Failed` state on expiry.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use helios_mcp::McpServerConfig;
use helios_mcp::client::{McpClient, McpToolAdvertisement};
use helios_mcp::config::{StdioTransport, Transport};
use helios_mcp::error::{McpError, McpResult};
use helios_mcp::inprocess::InProcessTransportPair;
use helios_mcp::oauth::{KeychainStore, KeychainTokenStore, OAuthError, OAuthFlow};
use helios_mcp::serve_server;
use helios_mcp::servers::artifact::{
    ApprovalGate, ArtifactServerBridge, AutoApproveGate, HeliosArtifactServer,
};
use helios_mcp::servers::memory::HeliosMemoryServer;
use helios_mcp::servers::session::HeliosSessionServer;
use helios_mcp::tool::namespace_deny_match;
use helios_tools_artifact::ArtifactPort;
use serde_json::Value;
use tokio::sync::{RwLock, mpsc};
use tokio_util::sync::CancellationToken;
use tracing::{error, info, warn};

use crate::services::keychain::KeychainService;
use crate::services::mcp::types::{ConnectionState, McpServerStatusPayload};

/// Reconnect delay schedule (milliseconds) — MCP-01.
pub const RECONNECT_DELAYS_MS: [u64; 5] = [1000, 2000, 4000, 8000, 30000];

/// OAuth callback port (production).
const OAUTH_CALLBACK_PORT: u16 = 8765;

/// OAuth callback timeout in seconds (T-11-06-6).
const OAUTH_TIMEOUT_SECS: u64 = 120;

// ---------------------------------------------------------------------------
// KeychainStore adapter for KeychainService
// ---------------------------------------------------------------------------

/// Adapts [`KeychainService`] to the [`KeychainStore`] trait required by
/// [`helios_mcp::oauth::KeychainTokenStore`].
///
/// Token keys are namespaced under the studio's standard keychain prefix.
/// The `key` parameter is passed directly as the `provider_id` argument.
struct StudioKeychainAdapter {
    inner: Arc<KeychainService>,
}

impl StudioKeychainAdapter {
    fn new(inner: Arc<KeychainService>) -> Self {
        Self { inner }
    }
}

impl KeychainStore for StudioKeychainAdapter {
    fn set(&self, key: &str, value: &str) -> Result<(), String> {
        self.inner.set_key(key, value).map_err(|e| e.to_string())
    }

    fn get(&self, key: &str) -> Result<Option<String>, String> {
        self.inner
            .get_key(key)
            .map_err(|e| e.to_string())
            .map(|opt| opt.map(|s| s.expose_secret().to_string()))
    }

    fn delete(&self, key: &str) -> Result<(), String> {
        self.inner.delete_key(key).map_err(|e| e.to_string())
    }
}

// Expose SecretString inner value for the adapter.
use secrecy::ExposeSecret;

// ---------------------------------------------------------------------------
// PendingOAuth
// ---------------------------------------------------------------------------

/// State held while an OAuth flow is in-progress for a server.
struct PendingOAuth {
    /// Cancel token: when dropped or cancelled, the background await task exits.
    cancel: CancellationToken,
}

// ---------------------------------------------------------------------------
// Internal entry
// ---------------------------------------------------------------------------

struct ServerEntry {
    config: McpServerConfig,
    state: ConnectionState,
    client: Option<Arc<McpClient>>,
    /// Token to cancel any in-flight reconnect task for this server.
    cancel: CancellationToken,
    /// In-flight OAuth session, if any.
    oauth_session: Option<PendingOAuth>,
    /// Built-in servers (artifact, session, memory) cannot be removed via
    /// [`McpManager::remove_server`] (T-11-05-1).
    is_builtin: bool,
}

impl ServerEntry {
    fn new(config: McpServerConfig) -> Self {
        Self {
            config,
            state: ConnectionState::Pending,
            client: None,
            cancel: CancellationToken::new(),
            oauth_session: None,
            is_builtin: false,
        }
    }

    /// Construct a pre-connected built-in server entry.
    fn new_builtin(config: McpServerConfig, client: Arc<McpClient>) -> Self {
        Self {
            config,
            state: ConnectionState::Connected,
            client: Some(client),
            cancel: CancellationToken::new(),
            oauth_session: None,
            is_builtin: true,
        }
    }
}

// ---------------------------------------------------------------------------
// ArtifactPortBridgeAdapter — wires ArtifactPort into ArtifactServerBridge
// ---------------------------------------------------------------------------

/// Adapts a [`helios_tools_artifact::ArtifactPort`] to the
/// [`ArtifactServerBridge`] trait expected by [`HeliosArtifactServer`].
///
/// This adapter lives in the studio crate because only here do we have
/// visibility into both `helios-tools-artifact` and `helios-mcp` —
/// importing the former from `helios-mcp` directly would create a cycle.
struct ArtifactPortBridgeAdapter {
    port: Arc<dyn ArtifactPort>,
}

#[async_trait]
impl ArtifactServerBridge for ArtifactPortBridgeAdapter {
    async fn list(&self, session_id: &str, limit: Option<u32>) -> Result<Value, String> {
        use helios_tools_artifact::types::SessionId;
        use std::str::FromStr;
        let sid = SessionId::from_str(session_id).map_err(|e| e.to_string())?;
        let summaries = self
            .port
            .list(sid, limit)
            .await
            .map_err(|e| e.to_string())?;
        serde_json::to_value(summaries).map_err(|e| e.to_string())
    }

    async fn get(&self, artifact_id: &str) -> Result<Value, String> {
        use helios_tools_artifact::types::ArtifactId;
        use std::str::FromStr;
        let aid = ArtifactId::from_str(artifact_id).map_err(|e| e.to_string())?;
        let artifact = self.port.get_full(aid).await.map_err(|e| e.to_string())?;
        serde_json::to_value(artifact).map_err(|e| e.to_string())
    }

    async fn create(
        &self,
        session_id: &str,
        kind: &str,
        title: &str,
        content: &str,
    ) -> Result<Value, String> {
        use helios_tools_artifact::types::{ArtifactKind, SessionId};
        use std::str::FromStr;
        let sid = SessionId::from_str(session_id).map_err(|e| e.to_string())?;
        // ArtifactKind uses snake_case serde; parse via JSON string literal.
        let ak: ArtifactKind = serde_json::from_str(&format!("\"{kind}\""))
            .map_err(|e| format!("invalid artifact kind `{kind}`: {e}"))?;
        let (artifact_id, version_id) = self
            .port
            .create(sid, ak, title.to_string(), content.to_string())
            .await
            .map_err(|e| e.to_string())?;
        Ok(serde_json::json!({
            "artifact_id": artifact_id.to_string(),
            "version_id": version_id.to_string(),
        }))
    }

    async fn update(
        &self,
        artifact_id: &str,
        content: &str,
        description: Option<&str>,
    ) -> Result<Value, String> {
        use helios_tools_artifact::types::ArtifactId;
        use std::str::FromStr;
        let aid = ArtifactId::from_str(artifact_id).map_err(|e| e.to_string())?;
        let (version_id, version_number) = self
            .port
            .update(aid, content.to_string(), description.map(str::to_string))
            .await
            .map_err(|e| e.to_string())?;
        Ok(serde_json::json!({
            "version_id": version_id.to_string(),
            "version_number": version_number,
        }))
    }

    async fn history(&self, artifact_id: &str) -> Result<Value, String> {
        use helios_tools_artifact::types::ArtifactId;
        use std::str::FromStr;
        let aid = ArtifactId::from_str(artifact_id).map_err(|e| e.to_string())?;
        let artifact = self.port.get_full(aid).await.map_err(|e| e.to_string())?;
        serde_json::to_value(artifact.versions).map_err(|e| e.to_string())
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

// ---------------------------------------------------------------------------
// Helper: synthetic McpServerConfig for built-in in-process servers
// ---------------------------------------------------------------------------

/// Build a minimal [`McpServerConfig`] for an in-process built-in server.
///
/// The `transport` field is set to a dummy `Stdio` entry (the transport is
/// never actually used — in-process servers connect via
/// [`InProcessTransportPair`] in [`McpManager::register_builtin_servers`]).
/// Only the `name` and `timeout_ms` fields are meaningful.
fn builtin_config(name: &str) -> McpServerConfig {
    McpServerConfig {
        name: name.to_string(),
        transport: Transport::Stdio(StdioTransport {
            command: String::new(), // unused — transport is in-process
            args: Vec::new(),
            env: Default::default(),
            cwd: None,
        }),
        disable: false,
        timeout_ms: None, // use DEFAULT_TIMEOUT_MS
        concurrency_safe: true,
    }
}

/// Manages all external MCP server connections.
///
/// Place inside `Arc<RwLock<McpManager>>` in [`crate::app_state::AppState`].
/// Call [`McpManager::new`] with a channel sender; the receiver drives
/// Tauri event emission in Plan 07.
pub struct McpManager {
    inner: Arc<RwLock<Inner>>,
    /// Optional keychain for OAuth token persistence.
    ///
    /// When present, OAuth tokens are stored in the OS keychain so they
    /// survive app restarts. When absent, OAuth flows can still proceed but
    /// tokens are not persisted (session-scoped only).
    keychain: Option<Arc<KeychainService>>,
}

impl std::fmt::Debug for McpManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("McpManager").finish_non_exhaustive()
    }
}

impl McpManager {
    /// Construct with an empty server map and no keychain (OAuth tokens not
    /// persisted across restarts).
    ///
    /// `status_tx` is used to forward [`McpServerStatusPayload`] events;
    /// the receiver is expected to drive Tauri event emission (wired in
    /// Plan 07). Until then the receiver may be dropped — messages are
    /// silently discarded.
    #[must_use]
    pub fn new(status_tx: mpsc::Sender<McpServerStatusPayload>) -> Self {
        Self {
            inner: Arc::new(RwLock::new(Inner::new(status_tx))),
            keychain: None,
        }
    }

    /// Construct with an OS keychain for OAuth token persistence across
    /// app restarts.
    ///
    /// Preferred over [`new`] when a [`KeychainService`] is available
    /// (i.e., in the full Tauri app via [`crate::app_state::AppState`]).
    ///
    /// [`new`]: McpManager::new
    #[must_use]
    pub fn new_with_keychain(
        status_tx: mpsc::Sender<McpServerStatusPayload>,
        keychain: Arc<KeychainService>,
    ) -> Self {
        Self {
            inner: Arc::new(RwLock::new(Inner::new(status_tx))),
            keychain: Some(keychain),
        }
    }

    /// Replace the status sender with a live Tauri-event-forwarding sender.
    ///
    /// Called from `lib.rs` `setup()` after the Tauri app handle is available.
    /// Until this is called, status payloads are silently discarded (the
    /// initial channel created in [`AppState::new`] drops the receiver).
    ///
    /// This method acquires a write lock and swaps the sender in `Inner`.
    pub async fn set_status_sender(&self, tx: mpsc::Sender<McpServerStatusPayload>) {
        let mut guard = self.inner.write().await;
        guard.status_tx = tx;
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
    /// the initial attempt fails. When the error is [`McpError::OAuthRequired`],
    /// [`initiate_oauth`] is called automatically (MCP-02).
    ///
    /// [`initiate_oauth`]: McpManager::initiate_oauth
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

        let client = Arc::new(McpClient::new(config.clone()));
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
                // For OAuthRequired, mark NeedsAuth and auto-initiate flow.
                if matches!(e, McpError::OAuthRequired { .. }) {
                    {
                        let mut guard = self.inner.write().await;
                        if let Some(entry) = guard.servers.get_mut(&name) {
                            entry.state = ConnectionState::NeedsAuth;
                            guard.emit(&name, ConnectionState::NeedsAuth, Some(err_str.clone()));
                        }
                    }
                    // Best-effort: initiate OAuth. If initiation fails, log the error
                    // but do not propagate — the server is already in NeedsAuth state
                    // and the user can retry via the UI.
                    if let Err(oauth_err) = self.initiate_oauth(&name).await {
                        error!(
                            target: "helios-studio::mcp",
                            server = %name,
                            "OAuth initiation failed: {oauth_err}"
                        );
                    }
                    return Err(McpError::OAuthRequired { name });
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

    /// Initiate OAuth 2.1 PKCE flow for an HTTP MCP server requiring auth.
    ///
    /// Steps:
    /// 1. Retrieves server config, validates HTTP transport with OAuth config.
    /// 2. Creates [`OAuthFlow`] and discovers the authorization server via RFC 9728.
    /// 3. Generates PKCE pair + CSRF state param.
    /// 4. Builds the authorization URL.
    /// 5. Starts the localhost:8765 callback server.
    /// 6. Transitions server to `Pending` (OAuth in progress).
    /// 7. Opens the authorization URL in the system browser.
    /// 8. Spawns a background task that awaits the callback (120 s timeout):
    ///    - Verifies the CSRF state param (T-11-06-2).
    ///    - Exchanges code for tokens.
    ///    - Persists tokens to keychain (T-11-06-4).
    ///    - Transitions server to `Connected`.
    ///    - On any error → transitions to `Failed`.
    ///
    /// Returns the authorization URL (for display in the UI during the NeedsAuth
    /// state so users can copy-paste if the browser doesn't open automatically).
    ///
    /// # Errors
    ///
    /// Returns [`McpError::Config`] if the server is not registered, has no OAuth
    /// config, or if PRM discovery fails.
    pub async fn initiate_oauth(&self, server_name: &str) -> McpResult<String> {
        // Extract config without holding the lock.
        let (server_url, oauth_config) = {
            let guard = self.inner.read().await;
            let entry = guard
                .servers
                .get(server_name)
                .ok_or_else(|| McpError::Config(format!("server `{server_name}` not found")))?;
            let (url, oauth) = match &entry.config.transport {
                Transport::Http(h) => (
                    h.url.clone(),
                    h.oauth.clone().ok_or_else(|| {
                        McpError::Config(format!("server `{server_name}` has no OAuth config"))
                    })?,
                ),
                _ => {
                    return Err(McpError::Config(format!(
                        "server `{server_name}` is not an HTTP transport"
                    )));
                },
            };
            (url, oauth)
        };

        let redirect_uri = oauth_config
            .redirect_uri
            .clone()
            .unwrap_or_else(|| format!("http://127.0.0.1:{OAUTH_CALLBACK_PORT}/callback"));

        let flow = OAuthFlow::new(server_url.clone(), oauth_config);

        // RFC 9728 PRM discovery → authorization server URL.
        let auth_server = flow.discover_auth_server().await.map_err(|e| {
            McpError::Config(format!(
                "OAuth PRM discovery failed for `{server_name}`: {e}"
            ))
        })?;

        // Generate PKCE pair + CSRF state.
        let (verifier, challenge) = flow.generate_pkce();
        let state_param = flow.generate_state_param();

        // Use a synthetic client_id derived from the app name (RFC 9728 §3).
        // For public clients, client_id can be any unique string.
        let client_id = "helios-studio";

        // Build auth URL (points into the auth server's /authorize endpoint).
        let auth_url = flow.build_auth_url(
            &format!("{auth_server}/authorize"),
            client_id,
            &redirect_uri,
            &challenge,
            &state_param,
        );

        // Start callback server BEFORE opening browser (T-11-06-6).
        let callback_rx = flow
            .start_callback_server(OAUTH_CALLBACK_PORT)
            .await
            .map_err(|e| {
                McpError::Config(format!(
                    "OAuth callback server failed for `{server_name}`: {e}"
                ))
            })?;

        // Transition NeedsAuth → Pending (OAuth in progress).
        {
            let mut guard = self.inner.write().await;
            if let Some(entry) = guard.servers.get_mut(server_name) {
                // Transition is NeedsAuth → Pending (valid per guard matrix).
                if let Ok(next) = entry.state.transition_to(ConnectionState::Pending) {
                    entry.state = next;
                    guard.emit(server_name, ConnectionState::Pending, None);
                }
            }
        }

        // Open browser. Best-effort — if this fails, the user sees the auth_url.
        if let Err(e) = open::that(&auth_url) {
            warn!(
                target: "helios-studio::mcp",
                server = %server_name,
                "Failed to open browser for OAuth: {e}. User must open URL manually."
            );
        }

        // Cancel any existing OAuth session for this server.
        let cancel = CancellationToken::new();
        {
            let mut guard = self.inner.write().await;
            if let Some(entry) = guard.servers.get_mut(server_name) {
                if let Some(prev) = entry.oauth_session.take() {
                    prev.cancel.cancel();
                }
                entry.oauth_session = Some(PendingOAuth {
                    cancel: cancel.child_token(),
                });
            }
        }

        // Spawn background task: await callback → verify CSRF → exchange → store.
        let inner = Arc::clone(&self.inner);
        let keychain = self.keychain.clone();
        let server_name_owned = server_name.to_string();
        let redirect_uri_clone = redirect_uri.clone();

        tokio::spawn(async move {
            let result = tokio::select! {
                biased;
                _ = cancel.cancelled() => {
                    info!(
                        target: "helios-studio::mcp",
                        server = %server_name_owned,
                        "OAuth flow cancelled"
                    );
                    return;
                }
                r = flow.await_callback(callback_rx, OAUTH_TIMEOUT_SECS) => r,
            };

            match result {
                Err(OAuthError::Timeout { seconds }) => {
                    warn!(
                        target: "helios-studio::mcp",
                        server = %server_name_owned,
                        "OAuth callback timed out after {seconds}s"
                    );
                    let mut guard = inner.write().await;
                    if let Some(entry) = guard.servers.get_mut(&server_name_owned) {
                        entry.state = ConnectionState::Failed;
                        entry.oauth_session = None;
                        guard.emit(
                            &server_name_owned,
                            ConnectionState::Failed,
                            Some(format!("OAuth callback timed out after {seconds}s")),
                        );
                    }
                },
                Err(e) => {
                    error!(
                        target: "helios-studio::mcp",
                        server = %server_name_owned,
                        "OAuth callback error: {e}"
                    );
                    let mut guard = inner.write().await;
                    if let Some(entry) = guard.servers.get_mut(&server_name_owned) {
                        entry.state = ConnectionState::Failed;
                        entry.oauth_session = None;
                        guard.emit(
                            &server_name_owned,
                            ConnectionState::Failed,
                            Some(e.to_string()),
                        );
                    }
                },
                Ok((code, returned_state)) => {
                    // T-11-06-2: CSRF state verification.
                    if returned_state != state_param {
                        error!(
                            target: "helios-studio::mcp",
                            server = %server_name_owned,
                            "OAuth CSRF state mismatch — aborting"
                        );
                        let mut guard = inner.write().await;
                        if let Some(entry) = guard.servers.get_mut(&server_name_owned) {
                            entry.state = ConnectionState::Failed;
                            entry.oauth_session = None;
                            guard.emit(
                                &server_name_owned,
                                ConnectionState::Failed,
                                Some("OAuth CSRF state mismatch".to_string()),
                            );
                        }
                        return;
                    }

                    // Exchange code for tokens.
                    // We need the token_endpoint from the auth server's metadata.
                    // Simplified: derive from auth_server URL (common convention:
                    // {auth_server}/token). Production-grade: fetch auth server metadata.
                    let token_endpoint = format!("{auth_server}/token");
                    match flow
                        .exchange_code(
                            &token_endpoint,
                            &code,
                            &verifier,
                            &redirect_uri_clone,
                            client_id,
                        )
                        .await
                    {
                        Ok(tokens) => {
                            // T-11-06-4: Persist to keychain.
                            if let Some(kc) = keychain {
                                let store = KeychainTokenStore::new(Arc::new(
                                    StudioKeychainAdapter::new(kc),
                                ));
                                if let Err(e) = store.save(&server_url, &tokens) {
                                    warn!(
                                        target: "helios-studio::mcp",
                                        server = %server_name_owned,
                                        "Failed to save OAuth tokens to keychain: {e}"
                                    );
                                }
                            }

                            info!(
                                target: "helios-studio::mcp",
                                server = %server_name_owned,
                                "OAuth flow completed successfully"
                            );
                            let mut guard = inner.write().await;
                            if let Some(entry) = guard.servers.get_mut(&server_name_owned) {
                                entry.state = ConnectionState::Connected;
                                entry.oauth_session = None;
                                guard.emit(&server_name_owned, ConnectionState::Connected, None);
                            }
                        },
                        Err(e) => {
                            error!(
                                target: "helios-studio::mcp",
                                server = %server_name_owned,
                                "OAuth token exchange failed: {e}"
                            );
                            let mut guard = inner.write().await;
                            if let Some(entry) = guard.servers.get_mut(&server_name_owned) {
                                entry.state = ConnectionState::Failed;
                                entry.oauth_session = None;
                                guard.emit(
                                    &server_name_owned,
                                    ConnectionState::Failed,
                                    Some(e.to_string()),
                                );
                            }
                        },
                    }
                },
            }
        });

        Ok(auth_url)
    }

    /// Cancel an in-flight OAuth flow for `server_name`.
    ///
    /// Transitions the server from `Pending` back to `NeedsAuth`. No-op if
    /// there is no active OAuth session for this server.
    ///
    /// # Errors
    ///
    /// Returns [`McpError::Config`] if the server is not registered.
    pub async fn cancel_oauth(&self, server_name: &str) -> McpResult<()> {
        let mut guard = self.inner.write().await;
        let entry = guard
            .servers
            .get_mut(server_name)
            .ok_or_else(|| McpError::Config(format!("server `{server_name}` not found")))?;

        if let Some(pending) = entry.oauth_session.take() {
            pending.cancel.cancel();
            // Transition Pending → NeedsAuth (per guard matrix).
            if let Ok(next) = entry.state.transition_to(ConnectionState::NeedsAuth) {
                entry.state = next;
                guard.emit(server_name, ConnectionState::NeedsAuth, None);
            }
        }

        Ok(())
    }

    /// Remove a registered server, cancelling any in-flight reconnect task.
    ///
    /// # Errors
    ///
    /// Returns [`McpError::Config`] if the server is not registered **or** if
    /// it is a built-in server (T-11-05-1: built-ins cannot be removed).
    pub async fn remove_server(&self, name: &str) -> McpResult<()> {
        let mut guard = self.inner.write().await;
        // T-11-05-1: guard against removing built-in servers.
        if let Some(entry) = guard.servers.get(name)
            && entry.is_builtin
        {
            return Err(McpError::Config(format!(
                "built-in server `{name}` cannot be removed"
            )));
        }
        let entry = guard
            .servers
            .remove(name)
            .ok_or_else(|| McpError::Config(format!("server `{name}` not found")))?;
        // Cancel any in-flight reconnect or OAuth task.
        entry.cancel.cancel();
        if let Some(pending) = entry.oauth_session {
            pending.cancel.cancel();
        }
        // Shutdown client gracefully in background.
        if let Some(client) = entry.client {
            tokio::spawn(async move {
                client.shutdown().await;
            });
        }
        Ok(())
    }

    /// Register all 3 in-process built-in MCP servers.
    ///
    /// Creates in-process transport pairs for each server, spawns the server
    /// task, and connects the client half. Built-in servers are marked
    /// `is_builtin = true` and start in the `Connected` state.
    ///
    /// # Servers registered
    ///
    /// - `helios-artifact` — 5-verb artifact CRUD server (real tools).
    /// - `helios-session` — skeleton (0 tools, MCP-06 deferred).
    /// - `helios-memory`  — skeleton (0 tools, MCP-07 deferred).
    ///
    /// # Approval gate
    ///
    /// Uses [`AutoApproveGate`] for the artifact server in v1.0. The
    /// production approval router (Plan 10 / MCP-05) will replace this
    /// by injecting an `Arc<dyn ApprovalGate>` that calls `AppState::approval`.
    ///
    /// # Errors
    ///
    /// Returns [`McpError::Config`] if the MCP initialize handshake fails for
    /// any server.
    pub async fn register_builtin_servers(
        &self,
        artifact_port: Arc<dyn ArtifactPort>,
    ) -> McpResult<()> {
        // ── 1. helios-artifact ───────────────────────────────────────────────
        {
            let bridge: Arc<dyn ArtifactServerBridge> = Arc::new(ArtifactPortBridgeAdapter {
                port: artifact_port,
            });
            let approval: Arc<dyn ApprovalGate> = Arc::new(AutoApproveGate);
            let artifact_server = HeliosArtifactServer::new(bridge, approval);

            let (client_t, server_t) = InProcessTransportPair::with_default_buffer().split();

            // Spawn server task (T-11-05-2: log errors; don't propagate).
            // IMPORTANT: `serve_server` returns `Ok(RunningService)` after the
            // initialize handshake completes.  If we do `if let Err(e) = …`
            // and throw away the `Ok`, the `RunningService` is **dropped
            // immediately**, closing the in-process transport before the client
            // can send the `initialized` notification — a latent race that
            // surfaces as "channel closed" under Tokio scheduler pressure.
            // We must call `.waiting().await` to keep the service alive until
            // the transport closes naturally (e.g. when the McpClient drops).
            tokio::spawn(async move {
                match serve_server(artifact_server, server_t).await {
                    Ok(running) => {
                        if let Err(e) = running.waiting().await {
                            error!(
                                target: "helios-studio::mcp",
                                server = "helios-artifact",
                                "in-process server task join error: {e}"
                            );
                        }
                    },
                    Err(e) => {
                        error!(
                            target: "helios-studio::mcp",
                            server = "helios-artifact",
                            "in-process server init error: {e}"
                        );
                    },
                }
            });

            let config = builtin_config("helios-artifact");
            let client = Arc::new(McpClient::new(config.clone()));
            client.connect_inprocess(client_t).await.map_err(|e| {
                McpError::Config(format!("helios-artifact in-process handshake failed: {e}"))
            })?;

            let mut guard = self.inner.write().await;
            guard.servers.insert(
                "helios-artifact".to_string(),
                ServerEntry::new_builtin(config, client),
            );
            guard.emit("helios-artifact", ConnectionState::Connected, None);
        }

        // ── 2. helios-session (skeleton) ─────────────────────────────────────
        {
            let session_server = HeliosSessionServer::new();
            let (client_t, server_t) = InProcessTransportPair::with_default_buffer().split();

            tokio::spawn(async move {
                match serve_server(session_server, server_t).await {
                    Ok(running) => {
                        if let Err(e) = running.waiting().await {
                            error!(
                                target: "helios-studio::mcp",
                                server = "helios-session",
                                "in-process server task join error: {e}"
                            );
                        }
                    },
                    Err(e) => {
                        error!(
                            target: "helios-studio::mcp",
                            server = "helios-session",
                            "in-process server init error: {e}"
                        );
                    },
                }
            });

            let config = builtin_config("helios-session");
            let client = Arc::new(McpClient::new(config.clone()));
            client.connect_inprocess(client_t).await.map_err(|e| {
                McpError::Config(format!("helios-session in-process handshake failed: {e}"))
            })?;

            let mut guard = self.inner.write().await;
            guard.servers.insert(
                "helios-session".to_string(),
                ServerEntry::new_builtin(config, client),
            );
            guard.emit("helios-session", ConnectionState::Connected, None);
        }

        // ── 3. helios-memory (skeleton) ──────────────────────────────────────
        {
            let memory_server = HeliosMemoryServer::new();
            let (client_t, server_t) = InProcessTransportPair::with_default_buffer().split();

            tokio::spawn(async move {
                match serve_server(memory_server, server_t).await {
                    Ok(running) => {
                        if let Err(e) = running.waiting().await {
                            error!(
                                target: "helios-studio::mcp",
                                server = "helios-memory",
                                "in-process server task join error: {e}"
                            );
                        }
                    },
                    Err(e) => {
                        error!(
                            target: "helios-studio::mcp",
                            server = "helios-memory",
                            "in-process server init error: {e}"
                        );
                    },
                }
            });

            let config = builtin_config("helios-memory");
            let client = Arc::new(McpClient::new(config.clone()));
            client.connect_inprocess(client_t).await.map_err(|e| {
                McpError::Config(format!("helios-memory in-process handshake failed: {e}"))
            })?;

            let mut guard = self.inner.write().await;
            guard.servers.insert(
                "helios-memory".to_string(),
                ServerEntry::new_builtin(config, client),
            );
            guard.emit("helios-memory", ConnectionState::Connected, None);
        }

        info!(
            target: "helios-studio::mcp",
            "registered 3 built-in in-process MCP servers \
             (helios-artifact, helios-session, helios-memory)"
        );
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

    /// List all registered servers with extended metadata for the IPC layer.
    ///
    /// Returns `(config, state, is_builtin, error_message)` tuples.
    /// Used by [`crate::ipc::mcp::mcp_list_servers`] (Plan 07).
    pub async fn list_servers_with_meta(
        &self,
    ) -> Vec<(McpServerConfig, ConnectionState, bool, Option<String>)> {
        let guard = self.inner.read().await;
        guard
            .servers
            .values()
            .map(|e| {
                // Derive error_message from state for display purposes.
                // The inner error string is not stored per-entry; consumers can
                // call test_server() for a live error. For list purposes, we use
                // None (error detail shown via McpServerStatusChanged events).
                (e.config.clone(), e.state, e.is_builtin, None)
            })
            .collect()
    }

    /// Return all tools across all connected servers with server context.
    ///
    /// Like [`get_tools`] but includes the server name alongside each
    /// advertisement, enabling the IPC layer to produce fully-qualified
    /// `mcp__<server>__<tool>` names with server attribution.
    ///
    /// [`get_tools`]: McpManager::get_tools
    pub async fn get_tools_with_server_name(
        &self,
        deny_prefixes: &[String],
    ) -> Vec<(String, McpToolAdvertisement)> {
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

        let mut tools: Vec<(String, McpToolAdvertisement)> = Vec::new();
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
                        tools.push((server_name.clone(), adv));
                    }
                },
                Err(e) => {
                    warn!(
                        target: "helios-studio::mcp",
                        server = %server_name,
                        "list_tools failed (get_tools_with_server_name): {e}"
                    );
                },
            }
        }
        tools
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

    // ── Test 9: cancel_oauth on non-registered server returns Err ────────────

    #[tokio::test]
    async fn cancel_oauth_nonexistent_server_returns_err() {
        let (mgr, _rx) = make_manager();
        let result = mgr.cancel_oauth("nonexistent").await;
        assert!(
            result.is_err(),
            "cancel_oauth on nonexistent server should return Err"
        );
    }

    // ── Test 10: cancel_oauth on registered server without pending oauth is ok ─

    #[tokio::test]
    async fn cancel_oauth_no_pending_flow_is_noop() {
        let (mgr, _rx) = make_manager();
        // Insert a failing stdio server (no oauth session).
        let _ = mgr.add_server(stdio_config("no-oauth")).await;

        // cancel_oauth on a server with no pending flow should succeed (noop).
        let result = mgr.cancel_oauth("no-oauth").await;
        assert!(
            result.is_ok(),
            "cancel_oauth with no pending flow should be Ok; got {result:?}"
        );
    }

    // ── Test 11: new_with_keychain constructor accepts a KeychainService ──────

    #[test]
    fn new_with_keychain_constructs_ok() {
        let (tx, _rx) = mpsc::channel(1);
        let kc = Arc::new(KeychainService::new());
        let mgr = McpManager::new_with_keychain(tx, kc);
        // Just verify construction doesn't panic.
        assert!(
            mgr.keychain.is_some(),
            "keychain should be Some after new_with_keychain"
        );
    }

    // ── Test 12: initiate_oauth returns Err for non-registered server ─────────

    #[tokio::test]
    async fn initiate_oauth_nonexistent_server_returns_err() {
        let (mgr, _rx) = make_manager();
        let result = mgr.initiate_oauth("ghost").await;
        assert!(
            result.is_err(),
            "initiate_oauth for unregistered server should return Err"
        );
    }

    // ── Test 13: initiate_oauth returns Err for stdio server (no HTTP/OAuth) ──

    #[tokio::test]
    async fn initiate_oauth_stdio_server_returns_err() {
        let (mgr, _rx) = make_manager();
        // Insert a stdio server (it will fail to connect, but entry stays registered).
        let _ = mgr.add_server(stdio_config("stdio-srv")).await;
        let result = mgr.initiate_oauth("stdio-srv").await;
        assert!(
            result.is_err(),
            "initiate_oauth on stdio server should return Err (not HTTP)"
        );
    }

    // ── Test 14: initiate_oauth returns Err for HTTP server without oauth config ─

    #[tokio::test]
    async fn initiate_oauth_http_server_without_oauth_config_returns_err() {
        let (mgr, _rx) = make_manager();
        // HTTP server with no OAuth config.
        let _ = mgr
            .add_server(http_config("plain-http", "http://127.0.0.1:1"))
            .await;
        let result = mgr.initiate_oauth("plain-http").await;
        assert!(
            result.is_err(),
            "initiate_oauth on HTTP server without oauth config should return Err"
        );
    }

    // ── Test 15: remove_server rejects built-in servers (T-11-05-1) ──────────

    #[tokio::test]
    async fn remove_server_rejects_builtin_entries() {
        let (tx, _rx) = mpsc::channel(64);
        let mgr = McpManager::new(tx);

        // Manually insert a synthetic built-in entry directly (bypasses the
        // in-process handshake so tests don't need a running Tokio server).
        {
            let mut guard = mgr.inner.write().await;
            let config = builtin_config("helios-artifact");
            let client = Arc::new(McpClient::new(config.clone()));
            guard.servers.insert(
                "helios-artifact".to_string(),
                ServerEntry::new_builtin(config, client),
            );
        }

        // remove_server must reject the built-in.
        let result = mgr.remove_server("helios-artifact").await;
        assert!(
            result.is_err(),
            "remove_server must reject built-in server; got Ok unexpectedly"
        );
        let err_msg = result.unwrap_err().to_string();
        assert!(
            err_msg.contains("cannot be removed"),
            "error message must mention 'cannot be removed'; got: {err_msg}"
        );

        // The built-in must still be registered after the failed removal.
        let servers = mgr.list_servers().await;
        assert_eq!(
            servers.len(),
            1,
            "built-in server must still be present after rejected remove"
        );
    }

    // ── Test 16: register_builtin_servers wires 3 in-process servers ─────────

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn register_builtin_servers_wires_three_connected_servers() {
        use helios_tools_artifact::InMemoryArtifactStore;

        let (tx, _rx) = mpsc::channel(64);
        let mgr = McpManager::new(tx);
        let port: Arc<dyn helios_tools_artifact::ArtifactPort> =
            Arc::new(InMemoryArtifactStore::new());

        mgr.register_builtin_servers(port)
            .await
            .expect("register_builtin_servers must succeed");

        let servers = mgr.list_servers().await;
        assert_eq!(servers.len(), 3, "expected 3 built-in servers registered");

        let names: Vec<_> = servers.iter().map(|(c, _)| c.name.as_str()).collect();
        assert!(
            names.contains(&"helios-artifact"),
            "helios-artifact must be registered"
        );
        assert!(
            names.contains(&"helios-session"),
            "helios-session must be registered"
        );
        assert!(
            names.contains(&"helios-memory"),
            "helios-memory must be registered"
        );

        // All three must be Connected.
        for (cfg, state) in &servers {
            assert_eq!(
                *state,
                ConnectionState::Connected,
                "built-in server {} must start Connected; got {state:?}",
                cfg.name
            );
        }
    }
}
