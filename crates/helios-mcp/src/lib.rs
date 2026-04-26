#![forbid(unsafe_code)]
#![warn(missing_docs)]

//! `helios-mcp` — Model Context Protocol client integration.
//!
//! Brings forward MCP from v0.2.0: stdio + streamable-HTTP transports via
//! [`rmcp`], namespaced tool registration (`mcp__<server>__<tool>`), hot-swap
//! on `notifications/tools/list_changed`, OAuth 2.1 authorization-code with
//! PKCE, and max-result-size truncation to disk.
//!
//! Entry points:
//! - [`McpClient`] / [`McpClientHandle`] — one per configured server.
//! - [`McpRegistry`] — aggregates live tools across all connected servers
//!   with `ArcSwap` hot-swap on tools/list_changed.
//! - [`McpTool`] — impls [`helios_core::traits::Tool`]; enforces
//!   `mcp__<server>__<tool>` namespacing.
//! - [`config::McpServerConfig`] — settings-layer binding.
//!
//! See crate-level tests and `W2_REPORT.md` for transport coverage and
//! deviations from the invariant spec.

pub mod client;
pub mod config;
pub mod error;
pub mod inprocess;
pub mod oauth;
pub mod registry;
pub mod servers;
pub mod tool;
pub mod transport;

pub use client::{McpClient, McpClientHandle};
pub use config::{
    DEFAULT_TIMEOUT_MS, HttpTransport, McpServerConfig, McpServersBlock, OAuthConfig,
    StdioTransport, Transport,
};
pub use error::{McpError, McpResult};
pub use inprocess::InProcessTransportPair;
pub use oauth::{
    KeychainStore, KeychainTokenStore, OAuthError, OAuthFlow, OAuthFlowState, OAuthTokens,
};
pub use registry::McpRegistry;
pub use rmcp::{ServerHandler, ServiceExt, serve_server};
pub use servers::artifact::{
    ApprovalAction, ApprovalGate, ArtifactServerBridge, AutoApproveGate, AutoRejectGate,
    HeliosArtifactServer,
};
pub use servers::memory::HeliosMemoryServer;
pub use servers::session::HeliosSessionServer;
pub use tool::{McpTool, namespace_deny_match, namespace_tool, parse_mcp_name};
