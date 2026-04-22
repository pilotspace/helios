//! `ToolDispatcher` — schema-validation gate + delegates to `Tool::run`.
//! Task 5 of Plan 04-02 lands the body; this file carries a typed placeholder
//! so `lib.rs` re-exports compile cleanly.

use std::sync::Arc;

use crate::registry::ToolRegistry;

/// Placeholder dispatcher — real impl lands in Task 5 of Plan 04-02.
pub struct ToolDispatcher {
    #[allow(dead_code)] // populated in Task 5
    registry: Arc<ToolRegistry>,
}

impl ToolDispatcher {
    /// Construct a dispatcher over the given registry.
    #[must_use]
    pub fn new(registry: Arc<ToolRegistry>) -> Self {
        Self { registry }
    }
}
