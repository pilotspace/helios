//! `ToolRegistry` — three-tier (`builtins > sdk > user`) lookup per CONTEXT
//! §D-10.
//!
//! `resolve(name)` walks `user > sdk > builtins` — user customizations win.
//! `register_*` collision within tier logs WARN via `tracing` and overwrites
//! (prevents silent duplicate-registration bugs). `all_schemas()` dedupes by
//! name using the same precedence.
//!
//! Plan 04-02 Task 5 ships the surface + tests; `with_defaults(scratchpad_
//! required)` stays a no-op here — Plans 04-03 / 04-04 fill in the five
//! builtin registrations once tool bodies land.

use std::collections::HashMap;
use std::sync::Arc;

use helios_core::tool::ToolSchema;
use helios_core::traits::Tool;

/// Three-tier tool registry (`user > sdk > builtin`).
#[derive(Default)]
pub struct ToolRegistry {
    builtins: HashMap<String, Arc<dyn Tool>>,
    sdk: HashMap<String, Arc<dyn Tool>>,
    user: HashMap<String, Arc<dyn Tool>>,
}

impl ToolRegistry {
    /// New empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Register the default builtin tool set.
    ///
    /// Plan 04-03 wires `Read`, `Write`, `Edit`. Plan 04-04 will add `Grep`
    /// and `Bash`.
    ///
    /// When `scratchpad_required = true` (production / default parent agent
    /// context), all memory-first tools register. When `false` (e.g., a
    /// read-only subagent registry), only scratchpad-free tools register —
    /// currently `Read` (which gracefully falls through to the filesystem
    /// when `ctx.scratchpad = None`). Write + Edit require a populated
    /// scratchpad and are therefore omitted in the read-only profile.
    #[must_use]
    pub fn with_defaults(scratchpad_required: bool) -> Self {
        let mut reg = Self::default();
        reg.register_builtin("Read", Arc::new(crate::tools::Read));
        if scratchpad_required {
            reg.register_builtin("Write", Arc::new(crate::tools::Write));
            reg.register_builtin("Edit", Arc::new(crate::tools::Edit));
            reg.register_builtin("Grep", Arc::new(crate::tools::Grep));
        }
        // Bash is sandbox-gated, not scratchpad-gated — registers in both
        // profiles so subagents can still run verify commands when a sandbox
        // handle is attached to ctx.
        reg.register_builtin("Bash", Arc::new(crate::tools::Bash));
        // WebFetch always available — read-only HTTP GET for URL content.
        reg.register_builtin("WebFetch", Arc::new(crate::tools::WebFetch));
        // WebSearch always available — read-only web search.
        reg.register_builtin("WebSearch", Arc::new(crate::tools::WebSearch));
        // Office format tools — read/write for DOCX, XLSX, PDF, and Jupyter notebooks.
        reg.register_builtin("DocxRead", Arc::new(crate::tools::DocxReadTool));
        reg.register_builtin("DocxWrite", Arc::new(crate::tools::DocxWriteTool));
        reg.register_builtin("XlsxRead", Arc::new(crate::tools::XlsxReadTool));
        reg.register_builtin("XlsxWrite", Arc::new(crate::tools::XlsxWriteTool));
        reg.register_builtin("PdfRead", Arc::new(crate::tools::PdfReadTool));
        reg.register_builtin("NbRead", Arc::new(crate::tools::NbReadTool));
        // Phase 15 code-intelligence — symbol outline via tree-sitter.
        reg.register_builtin("FileOutline", Arc::new(crate::tools::FileOutline));
        reg
    }

    /// Register a builtin tool. Collision within tier logs WARN and
    /// overwrites — prevents silent duplicate-registration bugs.
    pub fn register_builtin(&mut self, name: impl Into<String>, tool: Arc<dyn Tool>) {
        let name = name.into();
        if self.builtins.insert(name.clone(), tool).is_some() {
            tracing::warn!(
                target: "helios-tools",
                tier = "builtin",
                name = %name,
                "tool replaced in tier"
            );
        }
    }

    /// Register an SDK-provided tool.
    pub fn register_sdk(&mut self, name: impl Into<String>, tool: Arc<dyn Tool>) {
        let name = name.into();
        if self.sdk.insert(name.clone(), tool).is_some() {
            tracing::warn!(
                target: "helios-tools",
                tier = "sdk",
                name = %name,
                "tool replaced in tier"
            );
        }
    }

    /// Register a user-provided tool (highest precedence).
    pub fn register_user(&mut self, name: impl Into<String>, tool: Arc<dyn Tool>) {
        let name = name.into();
        if self.user.insert(name.clone(), tool).is_some() {
            tracing::warn!(
                target: "helios-tools",
                tier = "user",
                name = %name,
                "tool replaced in tier"
            );
        }
    }

    /// Resolve a tool by name — user > sdk > builtin.
    #[must_use]
    pub fn resolve(&self, name: &str) -> Option<Arc<dyn Tool>> {
        self.user
            .get(name)
            .or_else(|| self.sdk.get(name))
            .or_else(|| self.builtins.get(name))
            .cloned()
    }

    /// Aggregate all tool schemas, dedup by name with user > sdk > builtin
    /// precedence.
    #[must_use]
    pub fn all_schemas(&self) -> Vec<ToolSchema> {
        let mut out: HashMap<String, ToolSchema> = HashMap::new();
        for (name, tool) in &self.builtins {
            out.insert(name.clone(), tool.schema());
        }
        for (name, tool) in &self.sdk {
            out.insert(name.clone(), tool.schema());
        }
        for (name, tool) in &self.user {
            out.insert(name.clone(), tool.schema());
        }
        out.into_values().collect()
    }

    /// Attach MCP tools as an SDK-tier snapshot. Each MCP tool's
    /// namespaced name (`mcp__<server>__<tool>`) is validated against the
    /// `builtins` tier; collisions are **rejected with a WARN** and
    /// dropped from the registry (invariant: builtins always win).
    ///
    /// Returns a count of MCP tools accepted.
    ///
    /// Gated behind the `mcp` feature so MCP-free builds don't pay the
    /// `rmcp` dep cost.
    #[cfg(feature = "mcp")]
    pub fn with_mcp(mut self, mcp_registry: &helios_mcp::McpRegistry) -> (Self, usize) {
        let snapshot = mcp_registry.snapshot();
        let mut accepted = 0usize;
        for (name, tool) in snapshot.iter() {
            if self.builtins.contains_key(name) {
                tracing::warn!(
                    target: "helios-tools",
                    tier = "mcp",
                    name = %name,
                    "MCP tool name collides with builtin — refused"
                );
                continue;
            }
            // Re-wrap the `Arc<McpTool>` as `Arc<dyn Tool>`.
            let arc_dyn: Arc<dyn Tool> = tool.clone();
            self.sdk.insert(name.clone(), arc_dyn);
            accepted += 1;
        }
        (self, accepted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::StubTool;

    fn mk_tool(name: &str, description: &str) -> Arc<dyn Tool> {
        Arc::new(StubTool::new(name, description))
    }

    #[test]
    fn test_registry_empty_resolve_returns_none() {
        let reg = ToolRegistry::new();
        assert!(reg.resolve("Read").is_none());
        assert!(reg.all_schemas().is_empty());
    }

    #[test]
    fn test_registry_resolve_user_over_sdk_over_builtin() {
        let mut reg = ToolRegistry::new();
        reg.register_builtin("Read", mk_tool("Read", "builtin-read"));
        reg.register_sdk("Read", mk_tool("Read", "sdk-read"));
        reg.register_user("Read", mk_tool("Read", "user-read"));

        let found = reg.resolve("Read").expect("resolves");
        assert_eq!(
            found.schema().description,
            "user-read",
            "user tier wins over sdk + builtin"
        );
    }

    #[test]
    fn test_registry_register_builtin_warns_on_replace() {
        // Capture-via-behavior: the first insert returns None; re-insertion
        // triggers the WARN branch. tracing log capture is heavyweight for
        // a unit test, so this asserts the behavior path (the second
        // register succeeds and the new tool wins) rather than scraping log
        // output. The WARN emission itself is exercised by this call.
        let mut reg = ToolRegistry::new();
        reg.register_builtin("Read", mk_tool("Read", "v1"));
        reg.register_builtin("Read", mk_tool("Read", "v2"));
        assert_eq!(
            reg.resolve("Read").expect("present").schema().description,
            "v2"
        );
    }

    #[test]
    fn test_registry_all_schemas_dedups_by_precedence() {
        let mut reg = ToolRegistry::new();
        reg.register_builtin("Read", mk_tool("Read", "builtin"));
        reg.register_user("Read", mk_tool("Read", "user"));
        reg.register_builtin("Write", mk_tool("Write", "builtin-write"));

        let schemas = reg.all_schemas();
        assert_eq!(schemas.len(), 2, "dedup by name → Read + Write");
        let read = schemas
            .iter()
            .find(|s| s.name == "Read")
            .expect("Read present");
        assert_eq!(
            read.description, "user",
            "dedup preserves user-tier precedence"
        );
    }

    #[test]
    fn test_registry_with_defaults_true_registers_all_fourteen() {
        // scratchpad_required=true registers all 14 builtins:
        // Read, Write, Edit, Grep, Bash, WebFetch, WebSearch,
        // DocxRead, DocxWrite, XlsxRead, XlsxWrite, PdfRead, NbRead, FileOutline.
        let reg = ToolRegistry::with_defaults(true);
        assert!(reg.resolve("Read").is_some(), "Read must register");
        assert!(reg.resolve("Write").is_some(), "Write must register");
        assert!(reg.resolve("Edit").is_some(), "Edit must register");
        assert!(reg.resolve("Grep").is_some(), "Grep must register");
        assert!(reg.resolve("Bash").is_some(), "Bash must register");
        assert!(reg.resolve("WebFetch").is_some(), "WebFetch must register");
        assert!(
            reg.resolve("WebSearch").is_some(),
            "WebSearch must register"
        );
        assert!(reg.resolve("DocxRead").is_some(), "DocxRead must register");
        assert!(
            reg.resolve("DocxWrite").is_some(),
            "DocxWrite must register"
        );
        assert!(reg.resolve("XlsxRead").is_some(), "XlsxRead must register");
        assert!(
            reg.resolve("XlsxWrite").is_some(),
            "XlsxWrite must register"
        );
        assert!(reg.resolve("PdfRead").is_some(), "PdfRead must register");
        assert!(reg.resolve("NbRead").is_some(), "NbRead must register");
        assert!(
            reg.resolve("FileOutline").is_some(),
            "FileOutline must register"
        );
    }

    #[test]
    fn test_registry_with_defaults_false_excludes_scratchpad_tools() {
        // Subagent / plan-mode profile: scratchpad_required = false.
        // Read still registers (FS-fallback handles the absent-scratchpad case);
        // Bash still registers (sandbox-gated, not scratchpad-gated);
        // Write + Edit + Grep omit because they need a populated scratchpad.
        let reg = ToolRegistry::with_defaults(false);
        assert!(reg.resolve("Read").is_some(), "Read still registers");
        assert!(
            reg.resolve("Bash").is_some(),
            "Bash still registers (sandbox-gated)"
        );
        assert!(
            reg.resolve("Write").is_none(),
            "Write omitted in ro profile"
        );
        assert!(reg.resolve("Edit").is_none(), "Edit omitted in ro profile");
        assert!(reg.resolve("Grep").is_none(), "Grep omitted in ro profile");
        assert!(
            reg.resolve("WebFetch").is_some(),
            "WebFetch still registers (read-only)"
        );
        assert!(
            reg.resolve("WebSearch").is_some(),
            "WebSearch still registers (read-only)"
        );
    }

    /// R-04 registry contract: Phase 5 `dispatch_parallel` (ENG-04) consumes
    /// per-tool `is_concurrency_safe` + `is_read_only` through the `Arc<dyn
    /// Tool>` trait-object, so the virtual-dispatch profile must match the
    /// documented flags for every builtin. Pins the contract end-to-end.
    #[test]
    fn test_builtin_concurrency_and_readonly_profiles_match_expected() {
        use serde_json::Value;
        let reg = ToolRegistry::with_defaults(true);
        let cases: &[(&str, bool, bool)] = &[
            ("Read", true, true),
            ("Grep", true, true),
            ("Write", false, false),
            ("Edit", false, false),
            ("Bash", false, false),
        ];
        for (name, concurrency, read_only) in cases {
            let t = reg
                .resolve(name)
                .unwrap_or_else(|| panic!("{name} must be registered"));
            assert_eq!(
                t.is_concurrency_safe(&Value::Null),
                *concurrency,
                "{name} concurrency flag mismatch"
            );
            assert_eq!(
                t.is_read_only(&Value::Null),
                *read_only,
                "{name} read_only flag mismatch"
            );
        }
    }

    #[cfg(feature = "mcp")]
    #[test]
    fn test_with_mcp_attaches_namespaced_tools_and_rejects_builtin_collision() {
        use helios_mcp::client::McpClientHandle;
        use helios_mcp::{McpRegistry, McpTool};
        use serde_json::json;
        use std::time::Duration;

        // Compose MCP registry with one unique tool and one that collides
        // by namespaced name with a builtin (set up via register_builtin).
        let mcp_reg = McpRegistry::new();
        let unique = Arc::new(McpTool::new(
            "git",
            "status",
            "git status",
            json!({"type": "object"}),
            McpClientHandle::disconnected_for_test("git"),
            Duration::from_millis(1000),
            false,
        ));
        // Deliberately pick a name equal to a builtin to exercise the
        // collision branch (builtins use un-namespaced names, so we
        // rely on a contrived builtin having a namespaced name).
        let collide = Arc::new(McpTool::new(
            "x",
            "t",
            "collides",
            json!({"type": "object"}),
            McpClientHandle::disconnected_for_test("x"),
            Duration::from_millis(1000),
            false,
        ));
        mcp_reg.install([unique, collide.clone()]);

        // Construct a base registry whose builtins include the same
        // namespaced name as `collide`.
        let mut base = ToolRegistry::new();
        base.register_builtin("mcp__x__t", collide as Arc<dyn Tool>);

        let (merged, accepted) = base.with_mcp(&mcp_reg);
        assert_eq!(
            accepted, 1,
            "only one mcp tool should be accepted (the other collides)"
        );
        assert!(merged.resolve("mcp__git__status").is_some());
        // Builtin wins the collision.
        assert!(merged.resolve("mcp__x__t").is_some());
    }
}
