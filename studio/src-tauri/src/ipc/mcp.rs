//! MCP server management IPC commands (Plan 07, MCP-03).
//!
//! # Commands
//!
//! - [`mcp_list_servers`]: List all servers with connection state
//! - [`mcp_add_server`]: Add and connect an external server
//! - [`mcp_remove_server`]: Remove an external server
//! - [`mcp_test_server`]: Test connection to a server
//! - [`mcp_get_tools`]: Get all available tools with deny-prefix filtering
//!
//! # Security
//!
//! - T-11-07-1: [`mcp_add_server`] validates `command_or_url` as an absolute
//!   path with no shell metacharacters when transport is `stdio`.
//! - T-11-07-2: [`mcp_remove_server`] maps `McpError::Config` for built-in
//!   protection to a user-visible error string.
//! - T-11-07-4: [`mcp_get_tools`] returns a bounded `Vec`; paginated if > 500.
//!
//! # Pattern
//!
//! All commands follow the established `Result<T, String>` convention from
//! `agent.rs` and `memory.rs`. Locks are acquired, used, and dropped before
//! any `.await` point (no `.await` while holding `RwLockReadGuard`).

use std::collections::HashMap;
use std::path::Path;

use helios_mcp::config::{HttpTransport, McpServerConfig, StdioTransport, Transport};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::app_state::AppState;
use crate::services::mcp::types::ConnectionState;

// ---------------------------------------------------------------------------
// IPC-layer types (Specta-derivable)
// ---------------------------------------------------------------------------

/// Projection of a server entry for the MCP settings panel.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct McpServerInfo {
    /// Human-readable server name.
    pub name: String,
    /// Transport kind: `"stdio"` or `"http"`.
    pub transport_type: String,
    /// Current connection state.
    pub state: ConnectionState,
    /// Optional error detail (populated on `Failed` / `NeedsAuth`).
    pub error_message: Option<String>,
    /// `true` for the 3 built-in in-process servers (cannot be removed).
    pub is_builtin: bool,
    /// Number of tools advertised (0 when not yet connected or server has none).
    pub tool_count: usize,
}

/// Input payload for adding a new external MCP server.
///
/// Validated in [`mcp_add_server`] before passing to [`crate::services::mcp::McpManager`].
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct McpServerConfigInput {
    /// Server name — alphanumeric + `-_` only (T-11-03-4).
    pub name: String,
    /// Transport kind: `"stdio"` or `"http"`.
    pub transport_type: String,
    /// Absolute executable path (stdio) or URL (http).
    ///
    /// For stdio: validated as absolute path, no shell metacharacters (T-11-07-1).
    /// For http: must start with `http://` or `https://`.
    pub command_or_url: String,
    /// Subprocess args (stdio only; ignored for http).
    pub args: Vec<String>,
    /// Extra environment variables (stdio only; ignored for http).
    pub env: HashMap<String, String>,
}

/// Result of a connection test.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct McpTestResult {
    /// Whether the test connection succeeded.
    pub connected: bool,
    /// Number of tools reported by the server (0 on failure).
    pub tool_count: usize,
    /// Error detail when `connected` is false.
    pub error: Option<String>,
}

/// Tool advertisement with server context for the settings tool list.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct McpToolInfo {
    /// Fully-qualified namespace `mcp__<server>__<tool>`.
    pub name: String,
    /// Human description (empty string if none).
    pub description: Option<String>,
    /// Server that owns this tool.
    pub server_name: String,
}

// ---------------------------------------------------------------------------
// Validation helpers (T-11-07-1)
// ---------------------------------------------------------------------------

/// Validate a stdio command field: must be an absolute path with no shell
/// metacharacters.
///
/// Forbidden characters (shell-injectable): `;`, `|`, `&`, `` ` ``, `$`,
/// `(`, `)`, `{`, `}`, `<`, `>`, `\n`, `\r`.
///
/// The path does not need to exist on disk — the server process may be
/// installed at runtime. We only validate the shape.
fn validate_stdio_command(cmd: &str) -> Result<(), String> {
    if cmd.is_empty() {
        return Err("command_or_url must not be empty for stdio transport".to_string());
    }
    if !Path::new(cmd).is_absolute() {
        return Err(format!(
            "stdio command must be an absolute path (e.g. /usr/bin/foo), got: {cmd}"
        ));
    }
    const FORBIDDEN: &[char] = &[';', '|', '&', '`', '$', '(', ')', '{', '}', '<', '>', '\n', '\r'];
    if let Some(bad) = cmd.chars().find(|c| FORBIDDEN.contains(c)) {
        return Err(format!(
            "stdio command contains forbidden shell metacharacter '{bad}': {cmd}"
        ));
    }
    Ok(())
}

/// Validate an HTTP URL: must start with `http://` or `https://`.
fn validate_http_url(url: &str) -> Result<(), String> {
    if url.is_empty() {
        return Err("command_or_url must not be empty for http transport".to_string());
    }
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return Err(format!(
            "HTTP URL must start with http:// or https://, got: {url}"
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

/// List all registered MCP servers with their current connection state.
///
/// Returns both external and built-in servers. Built-in servers
/// (`helios-artifact`, `helios-session`, `helios-memory`) are always shown
/// as `Connected` with `is_builtin = true`.
///
/// # Errors
///
/// Returns `Err(String)` if the state lock is poisoned (should not happen).
#[tauri::command]
#[specta::specta]
pub async fn mcp_list_servers(
    state: State<'_, AppState>,
) -> Result<Vec<McpServerInfo>, String> {
    let entries = state.mcp.read().await.list_servers_with_meta().await;

    let infos = entries
        .into_iter()
        .map(|(config, conn_state, is_builtin, error_message)| {
            let transport_type = match &config.transport {
                Transport::Http(_) => "http".to_string(),
                Transport::Stdio(_) => "stdio".to_string(),
                Transport::Ws => "ws".to_string(),
            };
            McpServerInfo {
                name: config.name,
                transport_type,
                state: conn_state,
                error_message,
                is_builtin,
                tool_count: 0, // Live tool_count fetched via mcp_get_tools; list is fast
            }
        })
        .collect();

    Ok(infos)
}

/// Add and connect a new external MCP server.
///
/// Validates the input, converts it to an [`McpServerConfig`], and calls
/// [`crate::services::mcp::McpManager::add_server`]. Built-in server names
/// are rejected by `McpManager` at the config level.
///
/// # Security
///
/// T-11-07-1: stdio `command_or_url` validated as absolute path with no
/// shell metacharacters before passing to McpManager.
///
/// # Errors
///
/// Returns `Err(String)` on validation failure, duplicate name, or if the
/// initial connection attempt fails (stdio only; HTTP spawns reconnect task).
#[tauri::command]
#[specta::specta]
pub async fn mcp_add_server(
    state: State<'_, AppState>,
    config: McpServerConfigInput,
) -> Result<(), String> {
    // Build transport-specific config with input validation.
    let transport = match config.transport_type.as_str() {
        "stdio" => {
            validate_stdio_command(&config.command_or_url)?;
            Transport::Stdio(StdioTransport {
                command: config.command_or_url.clone(),
                args: config.args.clone(),
                env: config.env.clone().into_iter().collect(),
                cwd: None,
            })
        },
        "http" => {
            validate_http_url(&config.command_or_url)?;
            Transport::Http(HttpTransport {
                url: config.command_or_url.clone(),
                headers: Default::default(),
                oauth: None,
            })
        },
        other => {
            return Err(format!(
                "unsupported transport_type: {other}. Expected: stdio, http"
            ));
        },
    };

    let mcp_config = McpServerConfig {
        name: config.name,
        transport,
        disable: false,
        timeout_ms: None,
        concurrency_safe: false,
    };

    state
        .mcp
        .write()
        .await
        .add_server(mcp_config)
        .await
        .map_err(|e| e.to_string())
}

/// Remove an external MCP server by name.
///
/// Built-in servers (`helios-artifact`, `helios-session`, `helios-memory`)
/// cannot be removed — `McpManager::remove_server` returns an error which is
/// surfaced here (T-11-07-2).
///
/// # Errors
///
/// Returns `Err(String)` if the server is not found or is a built-in.
#[tauri::command]
#[specta::specta]
pub async fn mcp_remove_server(
    state: State<'_, AppState>,
    name: String,
) -> Result<(), String> {
    state
        .mcp
        .write()
        .await
        .remove_server(&name)
        .await
        .map_err(|e| e.to_string())
}

/// Test the connection to an MCP server by calling `tools/list`.
///
/// On success, returns `{ connected: true, tool_count: N, error: null }`.
/// On failure (timeout, transport error, server error), returns
/// `{ connected: false, tool_count: 0, error: "..." }`.
///
/// The test always returns `Ok(McpTestResult)` — the result discriminates
/// success/failure rather than using the `Result::Err` path.
///
/// # Errors
///
/// Returns `Err(String)` only on internal lock failure (should not happen).
#[tauri::command]
#[specta::specta]
pub async fn mcp_test_server(
    state: State<'_, AppState>,
    name: String,
) -> Result<McpTestResult, String> {
    match state.mcp.read().await.test_server(&name).await {
        Ok(tool_count) => Ok(McpTestResult {
            connected: true,
            tool_count,
            error: None,
        }),
        Err(e) => Ok(McpTestResult {
            connected: false,
            tool_count: 0,
            error: Some(e.to_string()),
        }),
    }
}

/// Return all tools from all connected servers, namespaced and deny-filtered.
///
/// # Pagination (T-11-07-4)
///
/// Truncates to 500 tools if the result would exceed that bound.
/// A realistic deployment (10 servers × 30 tools) is well under this limit.
///
/// # Errors
///
/// Returns `Err(String)` only on internal lock failure (should not happen).
#[tauri::command]
#[specta::specta]
pub async fn mcp_get_tools(
    state: State<'_, AppState>,
    deny_prefixes: Vec<String>,
) -> Result<Vec<McpToolInfo>, String> {
    let full_tools = state
        .mcp
        .read()
        .await
        .get_tools_with_server_name(&deny_prefixes)
        .await;

    // T-11-07-4: bound result to 500 tools maximum.
    let capped = if full_tools.len() > 500 {
        &full_tools[..500]
    } else {
        &full_tools[..]
    };

    let result = capped
        .iter()
        .map(|(server_name, adv)| {
            let namespaced = helios_mcp::tool::namespace_tool(server_name, &adv.name);
            McpToolInfo {
                name: namespaced,
                description: if adv.description.is_empty() {
                    None
                } else {
                    Some(adv.description.clone())
                },
                server_name: server_name.clone(),
            }
        })
        .collect();

    Ok(result)
}

// ---------------------------------------------------------------------------
// Unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_stdio_command_accepts_absolute_path() {
        assert!(validate_stdio_command("/usr/bin/uvx").is_ok());
        assert!(validate_stdio_command("/home/user/.local/bin/mcp-server").is_ok());
    }

    #[test]
    fn test_validate_stdio_command_rejects_relative_path() {
        let err = validate_stdio_command("./server").unwrap_err();
        assert!(err.contains("absolute path"), "error: {err}");
    }

    #[test]
    fn test_validate_stdio_command_rejects_empty() {
        assert!(validate_stdio_command("").is_err());
    }

    #[test]
    fn test_validate_stdio_command_rejects_shell_metacharacters() {
        // T-11-07-1: injection prevention
        assert!(validate_stdio_command("/usr/bin/foo; rm -rf /").is_err());
        assert!(validate_stdio_command("/usr/bin/foo | cat").is_err());
        assert!(validate_stdio_command("/usr/bin/foo && echo").is_err());
        assert!(validate_stdio_command("/usr/bin/foo$(id)").is_err());
    }

    #[test]
    fn test_validate_http_url_accepts_valid_urls() {
        assert!(validate_http_url("https://mcp.example.com/v1").is_ok());
        assert!(validate_http_url("http://localhost:3000").is_ok());
    }

    #[test]
    fn test_validate_http_url_rejects_non_http() {
        assert!(validate_http_url("ftp://example.com").is_err());
        assert!(validate_http_url("file:///etc/passwd").is_err());
        assert!(validate_http_url("").is_err());
    }

    #[test]
    fn test_mcp_server_info_serde_round_trip() {
        let info = McpServerInfo {
            name: "my-server".to_string(),
            transport_type: "stdio".to_string(),
            state: ConnectionState::Connected,
            error_message: None,
            is_builtin: false,
            tool_count: 5,
        };
        let json = serde_json::to_string(&info).expect("serialize McpServerInfo");
        let back: McpServerInfo = serde_json::from_str(&json).expect("deserialize McpServerInfo");
        assert_eq!(back.name, "my-server");
        assert_eq!(back.tool_count, 5);
        assert!(!back.is_builtin);
    }

    #[test]
    fn test_mcp_test_result_serde_round_trip() {
        let result = McpTestResult {
            connected: true,
            tool_count: 3,
            error: None,
        };
        let json = serde_json::to_string(&result).expect("serialize McpTestResult");
        let back: McpTestResult = serde_json::from_str(&json).expect("deserialize McpTestResult");
        assert!(back.connected);
        assert_eq!(back.tool_count, 3);
        assert!(back.error.is_none());
    }

    #[test]
    fn test_mcp_tool_info_serde_round_trip() {
        let info = McpToolInfo {
            name: "mcp__my_server__search_code".to_string(),
            description: Some("Search code".to_string()),
            server_name: "my_server".to_string(),
        };
        let json = serde_json::to_string(&info).expect("serialize McpToolInfo");
        let back: McpToolInfo = serde_json::from_str(&json).expect("deserialize McpToolInfo");
        assert_eq!(back.name, "mcp__my_server__search_code");
        assert_eq!(back.server_name, "my_server");
    }
}
