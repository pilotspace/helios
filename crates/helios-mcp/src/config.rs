//! Configuration types for MCP servers.
//!
//! These shapes map directly to the `[mcp_servers]` array inside
//! `settings.json` / `.helios/settings.json`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Default per-server tool-call timeout in milliseconds.
pub const DEFAULT_TIMEOUT_MS: u64 = 120_000;

/// Top-level container wired into `Settings` in `helios-cli`.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default)]
pub struct McpServersBlock {
    /// Configured MCP servers (array-concat across settings layers).
    pub mcp_servers: Vec<McpServerConfig>,
}

/// One configured MCP server — either stdio or HTTP.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct McpServerConfig {
    /// Server name — used as the `<server>` token in `mcp__<server>__<tool>`.
    pub name: String,
    /// Transport configuration.
    #[serde(flatten)]
    pub transport: Transport,
    /// Disable flag — configured but skipped at load.
    #[serde(default)]
    pub disable: bool,
    /// Per-server tool-call timeout in milliseconds. Default
    /// [`DEFAULT_TIMEOUT_MS`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
    /// Opt-in for concurrency-safe dispatch (default `false`).
    #[serde(default)]
    pub concurrency_safe: bool,
}

impl McpServerConfig {
    /// Resolved timeout (fallback to [`DEFAULT_TIMEOUT_MS`]).
    #[must_use]
    pub fn effective_timeout_ms(&self) -> u64 {
        self.timeout_ms.unwrap_or(DEFAULT_TIMEOUT_MS)
    }
}

/// MCP transport flavours.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "transport", rename_all = "snake_case")]
pub enum Transport {
    /// Subprocess over stdio.
    Stdio(StdioTransport),
    /// Streamable HTTP transport (MCP 2025-03-26 rev).
    Http(HttpTransport),
    /// Reserved for a future WebSocket transport (serde skip — not stable).
    #[serde(skip)]
    Ws,
}

/// Stdio subprocess transport.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct StdioTransport {
    /// Executable.
    pub command: String,
    /// Args passed verbatim.
    #[serde(default)]
    pub args: Vec<String>,
    /// Extra env overlaid on parent's env.
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// Optional cwd.
    #[serde(default)]
    pub cwd: Option<std::path::PathBuf>,
}

/// Streamable HTTP / SSE transport.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct HttpTransport {
    /// Absolute URL of the MCP endpoint.
    pub url: String,
    /// Additional request headers.
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    /// OAuth configuration (None = no auth).
    #[serde(default)]
    pub oauth: Option<OAuthConfig>,
}

/// OAuth 2.1 authorization-code + PKCE configuration.
///
/// Helios delegates the actual flow to rmcp's
/// [`rmcp::transport::auth::AuthorizationManager`] / `OAuthState` state
/// machine (see `client.rs`). Credentials are persisted via a custom
/// `CredentialStore` that writes to
/// `~/.config/helios/mcp-tokens.json` mode 0600.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct OAuthConfig {
    /// Requested scopes.
    #[serde(default)]
    pub scopes: Vec<String>,
    /// Redirect URI the local callback listens on.
    #[serde(default)]
    pub redirect_uri: Option<String>,
}

impl Default for OAuthConfig {
    fn default() -> Self {
        Self {
            scopes: vec![],
            redirect_uri: Some("http://127.0.0.1:8765/callback".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stdio_config_roundtrip_json() {
        let cfg = McpServerConfig {
            name: "git".into(),
            transport: Transport::Stdio(StdioTransport {
                command: "uvx".into(),
                args: vec!["mcp-server-git".into()],
                env: BTreeMap::new(),
                cwd: None,
            }),
            disable: false,
            timeout_ms: None,
            concurrency_safe: false,
        };
        let j = serde_json::to_string(&cfg).expect("serialize");
        assert!(j.contains("\"transport\":\"stdio\""));
        let back: McpServerConfig = serde_json::from_str(&j).expect("deserialize");
        assert_eq!(back, cfg);
    }

    #[test]
    fn http_config_roundtrip_json() {
        let cfg = McpServerConfig {
            name: "remote".into(),
            transport: Transport::Http(HttpTransport {
                url: "https://mcp.example.com".into(),
                headers: BTreeMap::from([("X-Api-Key".into(), "abc".into())]),
                oauth: None,
            }),
            disable: false,
            timeout_ms: Some(5000),
            concurrency_safe: true,
        };
        let j = serde_json::to_string(&cfg).expect("serialize");
        let back: McpServerConfig = serde_json::from_str(&j).expect("deserialize");
        assert_eq!(back, cfg);
    }

    #[test]
    fn servers_block_default_is_empty() {
        let b: McpServersBlock = serde_json::from_str("{}").expect("parse empty");
        assert!(b.mcp_servers.is_empty());
    }

    #[test]
    fn effective_timeout_falls_back_to_default() {
        let cfg = McpServerConfig {
            name: "x".into(),
            transport: Transport::Stdio(StdioTransport {
                command: "true".into(),
                args: vec![],
                env: BTreeMap::new(),
                cwd: None,
            }),
            disable: false,
            timeout_ms: None,
            concurrency_safe: false,
        };
        assert_eq!(cfg.effective_timeout_ms(), DEFAULT_TIMEOUT_MS);
    }

    #[test]
    fn oauth_default_has_redirect_uri() {
        let o = OAuthConfig::default();
        assert_eq!(
            o.redirect_uri.as_deref(),
            Some("http://127.0.0.1:8765/callback")
        );
    }
}
