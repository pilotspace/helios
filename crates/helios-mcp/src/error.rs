//! Error types for helios-mcp.

use thiserror::Error;

/// Errors surfaced by the MCP client stack.
#[derive(Debug, Error)]
pub enum McpError {
    /// Underlying rmcp transport/service error.
    #[error("mcp service error: {0}")]
    Service(String),

    /// Connection to an MCP server failed (stdio spawn, HTTP connect, etc.).
    #[error("mcp connect failed for `{name}`: {detail}")]
    Connect {
        /// Server name.
        name: String,
        /// Human-readable detail.
        detail: String,
    },

    /// Server requires OAuth and we have no valid stored credentials.
    #[error("mcp server `{name}` requires OAuth authentication")]
    OAuthRequired {
        /// Server name.
        name: String,
    },

    /// Tool call timed out.
    #[error("mcp tool call timeout after {millis}ms (tool `{tool}`)")]
    Timeout {
        /// Tool name.
        tool: String,
        /// Elapsed milliseconds.
        millis: u64,
    },

    /// Cancellation token fired.
    #[error("mcp tool call cancelled (tool `{tool}`)")]
    Cancelled {
        /// Tool name.
        tool: String,
    },

    /// Tool not found on the server.
    #[error("mcp tool `{0}` not found")]
    ToolNotFound(String),

    /// Tool name collides with a Helios builtin.
    #[error("mcp tool `{0}` collides with builtin tool name — refused")]
    BuiltinShadow(String),

    /// Configuration error.
    #[error("mcp config error: {0}")]
    Config(String),

    /// IO error (usually token file / result truncation file).
    #[error("mcp io error: {0}")]
    Io(#[from] std::io::Error),

    /// Serde error.
    #[error("mcp json error: {0}")]
    Json(#[from] serde_json::Error),

    /// Unsupported response content from the server.
    #[error("unsupported mcp response content: {0}")]
    Unsupported(&'static str),
}

impl McpError {
    /// Returns the CLI-04 exit code appropriate for this error.
    ///
    /// * `21` — connection failure (reachability, spawn fail).
    /// * `22` — OAuth required but not interactive / no stored creds.
    /// * `1`  — generic failure (default).
    #[must_use]
    pub fn exit_code(&self) -> i32 {
        match self {
            McpError::Connect { .. } | McpError::Service(_) => 21,
            McpError::OAuthRequired { .. } => 22,
            _ => 1,
        }
    }
}

/// Convenience alias.
pub type McpResult<T> = Result<T, McpError>;
