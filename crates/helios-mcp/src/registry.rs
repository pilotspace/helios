//! `McpRegistry` — aggregates live MCP tools across all connected servers.
//!
//! Uses [`arc_swap::ArcSwap`] to hot-swap the tool map when a server emits
//! `notifications/tools/list_changed`. Callers holding a previous snapshot
//! continue seeing the old set (consistent view); the next `snapshot()`
//! reflects the new one.

use std::collections::HashMap;
use std::sync::Arc;

use arc_swap::ArcSwap;
use helios_core::tool::ToolSchema;
use helios_core::traits::Tool;

use crate::tool::McpTool;

/// Aggregated MCP tool registry with atomic hot-swap semantics.
#[derive(Default)]
pub struct McpRegistry {
    /// Namespaced name (`mcp__<server>__<tool>`) -> tool.
    tools: ArcSwap<HashMap<String, Arc<McpTool>>>,
}

impl McpRegistry {
    /// New empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Install an initial tool set. Typically called once per server after
    /// `tools/list` completes during startup.
    pub fn install(&self, tools: impl IntoIterator<Item = Arc<McpTool>>) {
        let mut map = HashMap::new();
        for t in tools {
            map.insert(t.name().to_string(), t);
        }
        self.tools.store(Arc::new(map));
    }

    /// Merge a server's refreshed tool set into the registry, keyed by
    /// namespaced tool name. Old entries from that server are dropped;
    /// entries from other servers are preserved.
    pub fn replace_server(&self, server: &str, tools: impl IntoIterator<Item = Arc<McpTool>>) {
        let current = self.tools.load();
        let mut new_map: HashMap<String, Arc<McpTool>> = HashMap::with_capacity(current.len());
        // Copy over tools from OTHER servers.
        for (k, v) in current.iter() {
            if v.server() != server {
                new_map.insert(k.clone(), v.clone());
            }
        }
        // Install new ones from THIS server.
        for t in tools {
            new_map.insert(t.name().to_string(), t);
        }
        self.tools.store(Arc::new(new_map));
    }

    /// Remove all tools attached to `server` (e.g., on disconnect).
    pub fn drop_server(&self, server: &str) {
        let current = self.tools.load();
        let new_map: HashMap<String, Arc<McpTool>> = current
            .iter()
            .filter(|(_, v)| v.server() != server)
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        self.tools.store(Arc::new(new_map));
    }

    /// Snapshot the current tool set. Cheap (`Arc` clone).
    #[must_use]
    pub fn snapshot(&self) -> Arc<HashMap<String, Arc<McpTool>>> {
        arc_swap::Guard::into_inner(self.tools.load())
    }

    /// Resolve by namespaced name.
    #[must_use]
    pub fn resolve(&self, namespaced: &str) -> Option<Arc<McpTool>> {
        self.tools.load().get(namespaced).cloned()
    }

    /// All advertised schemas.
    #[must_use]
    pub fn all_schemas(&self) -> Vec<ToolSchema> {
        self.tools.load().values().map(|t| t.schema()).collect()
    }

    /// Total tool count.
    #[must_use]
    pub fn len(&self) -> usize {
        self.tools.load().len()
    }

    /// True if empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tools.load().is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::McpClientHandle;
    use serde_json::json;
    use std::time::Duration;

    fn mk_tool(server: &str, name: &str) -> Arc<McpTool> {
        Arc::new(McpTool::new(
            server,
            name,
            format!("{server} {name}"),
            json!({"type": "object"}),
            McpClientHandle::disconnected_for_test(server),
            Duration::from_millis(1_000),
            false,
        ))
    }

    #[test]
    fn new_registry_is_empty() {
        let r = McpRegistry::new();
        assert!(r.is_empty());
        assert_eq!(r.len(), 0);
        assert!(r.all_schemas().is_empty());
    }

    #[test]
    fn install_populates_and_resolve_namespaced() {
        let r = McpRegistry::new();
        r.install([mk_tool("git", "status"), mk_tool("git", "diff")]);
        assert_eq!(r.len(), 2);
        assert!(r.resolve("mcp__git__status").is_some());
        assert!(r.resolve("mcp__git__diff").is_some());
        assert!(
            r.resolve("status").is_none(),
            "un-namespaced must not resolve"
        );
    }

    #[test]
    fn replace_server_preserves_other_servers() {
        let r = McpRegistry::new();
        r.install([mk_tool("git", "status"), mk_tool("fs", "list")]);
        r.replace_server("git", [mk_tool("git", "log")]);
        assert!(
            r.resolve("mcp__git__status").is_none(),
            "old git tool dropped"
        );
        assert!(r.resolve("mcp__git__log").is_some(), "new git tool present");
        assert!(r.resolve("mcp__fs__list").is_some(), "fs tool preserved");
    }

    #[test]
    fn drop_server_removes_only_that_server() {
        let r = McpRegistry::new();
        r.install([mk_tool("git", "status"), mk_tool("fs", "list")]);
        r.drop_server("git");
        assert_eq!(r.len(), 1);
        assert!(r.resolve("mcp__fs__list").is_some());
    }

    #[test]
    fn snapshot_stable_across_hot_swap() {
        let r = McpRegistry::new();
        r.install([mk_tool("git", "status")]);
        let before = r.snapshot();
        r.install([mk_tool("git", "diff")]);
        // Old snapshot preserves the pre-swap map.
        assert!(before.contains_key("mcp__git__status"));
        assert!(!before.contains_key("mcp__git__diff"));
        // Live registry reflects the new one.
        assert!(r.resolve("mcp__git__diff").is_some());
    }
}
