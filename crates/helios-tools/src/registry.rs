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

    /// Stubbed entry-point — real impl (registering `Read`/`Write`/`Edit`/`Grep`/
    /// `Bash`) lands when Plans 04-03 and 04-04 ship the tool bodies. The
    /// `_scratchpad_required` flag will be honored by Plan 04-05 when subagent
    /// registries need to omit scratchpad-requiring tools.
    #[must_use]
    pub fn with_defaults(_scratchpad_required: bool) -> Self {
        Self::default()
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
    fn test_registry_with_defaults_scaffold_is_empty_until_04_03() {
        // Plan 04-02 ships empty `with_defaults` — Plans 04-03 / 04-04 fill it
        // in. This test pins the current behavior so future changes land
        // deliberately (removing it must go through a plan that knows the
        // downstream expectations).
        let reg = ToolRegistry::with_defaults(true);
        assert!(reg.resolve("Read").is_none());
        assert!(reg.resolve("Bash").is_none());
        assert!(reg.all_schemas().is_empty());
    }
}
