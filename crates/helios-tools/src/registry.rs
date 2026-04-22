//! `ToolRegistry` — three-tier lookup (Task 5 lands the body).

use std::collections::HashMap;
use std::sync::Arc;

use helios_core::tool::ToolSchema;
use helios_core::traits::Tool;

/// Placeholder registry — real body lands in Task 5 of Plan 04-02.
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
