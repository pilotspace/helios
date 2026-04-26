//! `McpTool` — adapts an MCP server's tool into the Helios [`Tool`] trait.
//!
//! # Namespacing
//!
//! Per claude-code behavior spec, every tool exposed by an MCP server MUST
//! be surfaced to the model as `mcp__<server>__<tool>`. [`namespace_tool`]
//! is the single writer — all construction paths go through it.
//!
//! # Max-result-size
//!
//! When a `tools/call` result exceeds [`MAX_INLINE_RESULT_BYTES`] (256 KiB),
//! the full JSON payload is written to
//! `std::env::temp_dir()/helios/mcp-results/<call_id>.json` and the inline
//! output carries a `truncated: true` sentinel with the first
//! `MAX_INLINE_RESULT_BYTES` bytes of the UTF-8 encoded original, plus the
//! path to the full dump. A [`ToolEvent::Progress`] is emitted so TUI /
//! audit log surface the truncation event (the task spec mentions a
//! `ResultTruncated` variant; `ToolEvent` has no such variant in
//! helios-core and scope forbids core edits — see W2_REPORT.md for the
//! deviation rationale).

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use futures::stream::{self, BoxStream};
use helios_core::error::HeliosResult;
use helios_core::id::ToolCallId;
use helios_core::tool::{ToolCtx, ToolEvent, ToolResult, ToolSchema};
use helios_core::traits::Tool;
use serde_json::{Value, json};
use tracing::warn;

use crate::client::McpClientHandle;
use crate::error::McpError;

/// Maximum inline bytes returned to the model before truncation kicks in.
pub const MAX_INLINE_RESULT_BYTES: usize = 256 * 1024;

/// Prefix marker for MCP-namespaced tool names.
pub const MCP_NAMESPACE_PREFIX: &str = "mcp__";

/// Construct a namespaced MCP tool name: `mcp__<server>__<tool>`.
///
/// Server and tool names MUST NOT contain the `__` separator; if they do,
/// `__` sequences inside either are preserved verbatim — the invariant
/// reader [`parse_mcp_name`] splits on the FIRST pair of `__` delimiters so
/// a tool name like `foo__bar` survives.
#[must_use]
pub fn namespace_tool(server: &str, tool: &str) -> String {
    format!("{MCP_NAMESPACE_PREFIX}{server}__{tool}")
}

/// Parse a namespaced MCP name back into `(server, tool)`. Returns
/// `None` if the string does not carry the `mcp__<server>__<tool>` shape.
#[must_use]
pub fn parse_mcp_name(name: &str) -> Option<(&str, &str)> {
    let rest = name.strip_prefix(MCP_NAMESPACE_PREFIX)?;
    // Split on FIRST `__` so inner `__` in tool-name survives.
    let idx = rest.find("__")?;
    let (server, rest_tool) = rest.split_at(idx);
    let tool = rest_tool.strip_prefix("__")?;
    if server.is_empty() || tool.is_empty() {
        return None;
    }
    Some((server, tool))
}

/// Returns `true` when `tool_name` matches a deny-rule `deny_prefix`.
///
/// The prefix must end at a `__` segment boundary:
/// - `mcp__server` denies `mcp__server__anything`
/// - `mcp__server__tool` denies `mcp__server__tool` exactly
///
/// Prevents substring collisions: `mcp__s1` must NOT deny `mcp__s10__x`
/// (T-11-01-1 mitigation).
///
/// # Examples
///
/// ```
/// use helios_mcp::tool::namespace_deny_match;
/// assert!(namespace_deny_match("mcp__server1__tool_a", "mcp__server1"));
/// assert!(!namespace_deny_match("mcp__server12__tool", "mcp__server1"));
/// ```
#[must_use]
pub fn namespace_deny_match(tool_name: &str, deny_prefix: &str) -> bool {
    if tool_name == deny_prefix {
        return true;
    }
    // Normalise the prefix: strip any trailing underscores so that both
    // "mcp__server1" and "mcp__server1__" behave identically, then check
    // that tool_name starts with `<normalised>__`.
    // This ensures `mcp__server1` does NOT match `mcp__server12__tool`
    // because the boundary character `__` is required after the server name.
    let boundary = deny_prefix.trim_end_matches('_');
    tool_name.starts_with(&format!("{boundary}__"))
}

/// A tool advertised by a connected MCP server.
pub struct McpTool {
    /// Server name (used in namespacing + handle lookup).
    server: String,
    /// Underlying tool name as reported by the server.
    tool: String,
    /// Full namespaced name (cached — immutable for tool lifetime).
    full_name: String,
    /// JSON Schema describing the tool's input.
    input_schema: Value,
    /// Human description.
    description: String,
    /// Client handle used to invoke `tools/call`.
    handle: McpClientHandle,
    /// Per-server tool-call timeout.
    timeout: Duration,
    /// Concurrency-safe opt-in (defaults to false — safer posture).
    concurrency_safe: bool,
}

impl McpTool {
    /// Construct an MCP tool wrapper.
    #[must_use]
    pub fn new(
        server: impl Into<String>,
        tool: impl Into<String>,
        description: impl Into<String>,
        input_schema: Value,
        handle: McpClientHandle,
        timeout: Duration,
        concurrency_safe: bool,
    ) -> Self {
        let server = server.into();
        let tool = tool.into();
        let full_name = namespace_tool(&server, &tool);
        Self {
            server,
            tool,
            full_name,
            input_schema,
            description: description.into(),
            handle,
            timeout,
            concurrency_safe,
        }
    }

    /// Return the server name this tool belongs to.
    #[must_use]
    pub fn server(&self) -> &str {
        &self.server
    }

    /// Return the raw (un-namespaced) tool name.
    #[must_use]
    pub fn raw_tool(&self) -> &str {
        &self.tool
    }

    /// Per-call timeout (read-only).
    #[must_use]
    pub fn timeout(&self) -> Duration {
        self.timeout
    }
}

#[async_trait]
impl Tool for McpTool {
    fn name(&self) -> &str {
        &self.full_name
    }

    fn schema(&self) -> ToolSchema {
        ToolSchema {
            name: self.full_name.clone(),
            description: self.description.clone(),
            input_schema: self.input_schema.clone(),
        }
    }

    fn is_concurrency_safe(&self, _input: &Value) -> bool {
        self.concurrency_safe
    }

    fn is_read_only(&self, _input: &Value) -> bool {
        // Safer default — MCP servers can mutate arbitrary state. Callers
        // that know a server is read-only can opt in via a builtin wrapper.
        false
    }

    async fn run(&self, input: Value, ctx: ToolCtx) -> HeliosResult<BoxStream<'static, ToolEvent>> {
        let call_id = ctx.call_id.unwrap_or_default();
        let cancel = ctx.cancel.clone();
        let handle = self.handle.clone();
        let tool_name = self.tool.clone();
        let full_name = self.full_name.clone();
        let timeout = self.timeout;

        // Execute tools/call, observing the cancellation token and the
        // per-server timeout. Retries live in `McpClientHandle::call_tool`.
        let call_fut = handle.call_tool(&tool_name, input.clone(), timeout, cancel.clone());

        // Run the call, transform into a Started + [Progress?] + Finished
        // event vector. `run` returns a stream so tests can observe the
        // full lifecycle even when the server returns instantly.
        let result: Result<(Value, bool), McpError> = call_fut.await;

        let (output, is_error, extra_events) = match result {
            Ok((raw, server_is_error)) => {
                let encoded = serde_json::to_string(&raw).unwrap_or_else(|_| "null".into());
                if encoded.len() > MAX_INLINE_RESULT_BYTES {
                    let path = truncation_path(call_id);
                    let mut events = Vec::new();
                    match persist_full_result(&path, &encoded).await {
                        Ok(()) => {
                            let msg = format!(
                                "mcp result truncated: {} bytes written to {}",
                                encoded.len(),
                                path.display()
                            );
                            events.push(ToolEvent::Progress {
                                call_id,
                                message: msg,
                            });
                            let truncated = encoded
                                .get(..MAX_INLINE_RESULT_BYTES)
                                .unwrap_or(&encoded)
                                .to_string();
                            let output = json!({
                                "truncated": true,
                                "path": path.display().to_string(),
                                "total_bytes": encoded.len(),
                                "returned_bytes": truncated.len(),
                                "content": truncated,
                            });
                            (output, server_is_error, events)
                        },
                        Err(persist_err) => {
                            // Fall back to inline truncation even if persist fails.
                            warn!(target: "helios-mcp", %persist_err, "failed to persist truncated mcp result");
                            let truncated = encoded
                                .get(..MAX_INLINE_RESULT_BYTES)
                                .unwrap_or(&encoded)
                                .to_string();
                            let output = json!({
                                "truncated": true,
                                "persist_error": persist_err.to_string(),
                                "total_bytes": encoded.len(),
                                "returned_bytes": truncated.len(),
                                "content": truncated,
                            });
                            (output, server_is_error, events)
                        },
                    }
                } else {
                    (raw, server_is_error, Vec::new())
                }
            },
            Err(err) => {
                let is_err_code = match &err {
                    McpError::Timeout { .. } => "timeout",
                    McpError::Cancelled { .. } => "cancelled",
                    McpError::OAuthRequired { .. } => "oauth_required",
                    McpError::Connect { .. } => "connect_failed",
                    _ => "mcp_error",
                };
                (
                    json!({ "error": is_err_code, "detail": err.to_string(), "tool": full_name }),
                    true,
                    Vec::new(),
                )
            },
        };

        let mut events: Vec<ToolEvent> = Vec::with_capacity(2 + extra_events.len());
        events.push(ToolEvent::Started { call_id });
        events.extend(extra_events);
        events.push(ToolEvent::Finished {
            call_id,
            result: ToolResult {
                call_id,
                is_error,
                output,
            },
        });
        Ok(Box::pin(stream::iter(events)))
    }
}

/// Filesystem path for a truncated-result dump.
fn truncation_path(call_id: ToolCallId) -> PathBuf {
    std::env::temp_dir()
        .join("helios")
        .join("mcp-results")
        .join(format!("{call_id}.json"))
}

/// Write the full encoded JSON result to the target path. Creates parent
/// dirs best-effort.
async fn persist_full_result(path: &PathBuf, encoded: &str) -> Result<(), std::io::Error> {
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    tokio::fs::write(path, encoded.as_bytes()).await
}

#[allow(dead_code)]
type _ArcDynTool = Arc<dyn Tool>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn namespace_tool_produces_mcp_prefix() {
        let name = namespace_tool("git", "status");
        assert_eq!(name, "mcp__git__status");
    }

    #[test]
    fn parse_mcp_name_roundtrip() {
        let name = namespace_tool("github", "create_pr");
        let parsed = parse_mcp_name(&name).expect("parses");
        assert_eq!(parsed, ("github", "create_pr"));
    }

    #[test]
    fn parse_mcp_name_rejects_non_namespaced() {
        assert_eq!(parse_mcp_name("Read"), None);
        assert_eq!(parse_mcp_name("mcp__onlyserver"), None);
        assert_eq!(parse_mcp_name("mcp____tool"), None);
        assert_eq!(parse_mcp_name("mcp__server__"), None);
    }

    #[test]
    fn parse_mcp_name_preserves_inner_double_underscore() {
        // A tool literally named `foo__bar` on server `srv`.
        let name = namespace_tool("srv", "foo__bar");
        // parse_mcp_name splits on the FIRST `__` after the prefix.
        let (srv, tool) = parse_mcp_name(&name).expect("parses");
        assert_eq!(srv, "srv");
        assert_eq!(tool, "foo__bar");
    }

    #[test]
    fn max_inline_result_is_256k() {
        assert_eq!(MAX_INLINE_RESULT_BYTES, 256 * 1024);
    }

    #[test]
    fn truncation_path_uses_temp_dir() {
        let id = ToolCallId::new();
        let p = truncation_path(id);
        assert!(p.starts_with(std::env::temp_dir()));
        assert!(p.to_string_lossy().contains("mcp-results"));
    }

    // --- namespace_deny_match tests ---

    #[test]
    fn deny_match_prefix_denies_server_tools() {
        assert!(namespace_deny_match("mcp__server1__tool_a", "mcp__server1"));
    }

    #[test]
    fn deny_match_different_server_not_denied() {
        assert!(!namespace_deny_match(
            "mcp__server1__tool_a",
            "mcp__server2"
        ));
    }

    #[test]
    fn deny_match_exact_name_is_denied() {
        // Exact match must also be denied.
        assert!(namespace_deny_match(
            "mcp__server1__tool_a",
            "mcp__server1__tool_a"
        ));
    }

    #[test]
    fn deny_match_no_substring_collision() {
        // mcp__server1 must NOT deny mcp__server12__tool (segment boundary required).
        assert!(!namespace_deny_match("mcp__server12__tool", "mcp__server1"));
    }

    #[test]
    fn deny_match_prefix_without_trailing_separator_works() {
        // Deny prefix without trailing __ still works via boundary normalisation.
        assert!(namespace_deny_match("mcp__server1__x", "mcp__server1"));
    }

    #[test]
    fn deny_match_empty_tool_name_not_denied_by_prefix() {
        // An empty tool name should not be denied by a non-matching prefix.
        assert!(!namespace_deny_match("", "mcp__server1"));
    }
}
