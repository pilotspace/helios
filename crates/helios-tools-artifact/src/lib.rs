#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![deny(clippy::await_holding_lock)]
#![warn(clippy::pedantic)]
#![allow(clippy::module_name_repetitions)]

//! `helios-tools-artifact` — artifact CRUD as Helios tools, backed by MVCC storage.
//!
//! Provides domain types (`Artifact`, `ArtifactVersion`, `ArtifactKind`),
//! the `ArtifactPort` storage trait, an `InMemoryArtifactStore` reference
//! implementation, a line-level diff engine, and JSON Schema constants for
//! the 5 artifact tools (create, update, get, list, diff).
//!
//! Wave 2 plans (06-02 through 06-05) implement the individual tool bodies
//! in the `tools` submodules.

pub mod diff;
pub mod port;
pub mod schema;
pub mod store;
pub mod tools;
pub mod types;

// Re-exports for ergonomic downstream use.
pub use port::ArtifactPort;
pub use store::InMemoryArtifactStore;
pub use types::{
    Artifact, ArtifactId, ArtifactKind, ArtifactSummary, ArtifactVersion, CreatedBy, DiffHunk,
    DiffOp, VersionId,
};

// Tool re-exports — downstream consumers construct tools via the registration
// helper, but re-exports support manual wiring and testing.
pub use tools::create::ArtifactCreate;
pub use tools::diff::ArtifactDiff;
pub use tools::get::ArtifactGet;
pub use tools::list::ArtifactList;
pub use tools::update::ArtifactUpdate;

/// Register all 5 artifact tools into a [`helios_tools::ToolRegistry`] as builtins.
///
/// The `port` is shared (via `Arc`) across all tools. Callers construct an
/// [`InMemoryArtifactStore`] (or a future `LunarisArtifactStore`) and pass it
/// in. Phase 9 swaps the port impl to Lunaris-backed without changing this
/// registration surface.
///
/// Tool names registered: `ArtifactCreate`, `ArtifactUpdate`, `ArtifactGet`,
/// `ArtifactList`, `ArtifactDiff`.
pub fn register_artifact_tools(
    registry: &mut helios_tools::ToolRegistry,
    port: std::sync::Arc<dyn ArtifactPort>,
) {
    registry.register_builtin(
        "ArtifactCreate",
        std::sync::Arc::new(ArtifactCreate::new(port.clone())),
    );
    registry.register_builtin(
        "ArtifactUpdate",
        std::sync::Arc::new(ArtifactUpdate::new(port.clone())),
    );
    registry.register_builtin(
        "ArtifactGet",
        std::sync::Arc::new(ArtifactGet::new(port.clone())),
    );
    registry.register_builtin(
        "ArtifactList",
        std::sync::Arc::new(ArtifactList::new(port.clone())),
    );
    registry.register_builtin(
        "ArtifactDiff",
        std::sync::Arc::new(ArtifactDiff::new(port)),
    );
}

#[cfg(test)]
mod lib_tests {
    use std::sync::Arc;

    use serde_json::Value;

    use super::*;

    #[test]
    fn test_register_artifact_tools_all_five_present() {
        let store: Arc<dyn ArtifactPort> = Arc::new(InMemoryArtifactStore::new());
        let mut registry = helios_tools::ToolRegistry::new();
        register_artifact_tools(&mut registry, store);

        for name in [
            "ArtifactCreate",
            "ArtifactUpdate",
            "ArtifactGet",
            "ArtifactList",
            "ArtifactDiff",
        ] {
            assert!(
                registry.resolve(name).is_some(),
                "{name} must be registered after register_artifact_tools"
            );
        }
    }

    #[test]
    fn test_register_artifact_tools_schemas_count() {
        let store: Arc<dyn ArtifactPort> = Arc::new(InMemoryArtifactStore::new());
        let mut registry = helios_tools::ToolRegistry::new();
        register_artifact_tools(&mut registry, store);

        let schemas = registry.all_schemas();
        assert_eq!(
            schemas.len(),
            5,
            "expected 5 artifact tool schemas, got {}",
            schemas.len()
        );
        let names: Vec<&str> = schemas.iter().map(|s| s.name.as_str()).collect();
        for expected in [
            "ArtifactCreate",
            "ArtifactUpdate",
            "ArtifactGet",
            "ArtifactList",
            "ArtifactDiff",
        ] {
            assert!(
                names.contains(&expected),
                "schema for {expected} missing from all_schemas: {names:?}"
            );
        }
    }

    #[test]
    fn test_artifact_tool_concurrency_readonly_profiles() {
        let store: Arc<dyn ArtifactPort> = Arc::new(InMemoryArtifactStore::new());
        let mut registry = helios_tools::ToolRegistry::new();
        register_artifact_tools(&mut registry, store);

        // Write tools: not concurrency-safe, not read-only.
        let cases_write: &[&str] = &["ArtifactCreate", "ArtifactUpdate"];
        for name in cases_write {
            let tool = registry
                .resolve(name)
                .unwrap_or_else(|| panic!("{name} must be registered"));
            assert!(
                !tool.is_concurrency_safe(&Value::Null),
                "{name} must NOT be concurrency-safe"
            );
            assert!(
                !tool.is_read_only(&Value::Null),
                "{name} must NOT be read-only"
            );
        }

        // Read tools: concurrency-safe and read-only.
        let cases_read: &[&str] = &["ArtifactGet", "ArtifactList", "ArtifactDiff"];
        for name in cases_read {
            let tool = registry
                .resolve(name)
                .unwrap_or_else(|| panic!("{name} must be registered"));
            assert!(
                tool.is_concurrency_safe(&Value::Null),
                "{name} must be concurrency-safe"
            );
            assert!(
                tool.is_read_only(&Value::Null),
                "{name} must be read-only"
            );
        }
    }
}
