#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![allow(deprecated)] // ADR-0003a: MemoryPort deprecated bridges — removed in v1.0-beta
#![deny(clippy::await_holding_lock)]
#![warn(clippy::pedantic)]
#![allow(clippy::module_name_repetitions)]

//! `helios-tools` — memory-first tool builtins + `ToolRegistry` +
//! `ToolDispatcher` + `TestRunnerVerifier`. Phase 4 scope per
//! `.planning/phases/04-memory-first-tools-verifier/04-CONTEXT.md` — see that
//! doc for decisions D-01..D-11.
//!
//! Tools (bodies land in Plans 04-03 / 04-04):
//!
//! - `Read` / `Write` / `Edit` / `Grep` — memory-first via `ScratchpadPort`,
//!   filesystem fallback.
//! - `Bash` — sandboxed-only via `Sandbox` trait.
//! - `TestRunnerVerifier` — default `Verifier` impl (`CargoTest` / `Pytest` /
//!   `Custom` strategies). Plan 04-05.
//!
//! Layered-arch: imports `helios_core` (traits, types) only. No dep on
//! `helios-memory`, `helios-sandbox`, or `helios-engine`.

pub mod dispatcher;
pub mod path;
pub mod registry;
pub mod schema;
pub mod tools;
pub mod verifier;

#[cfg(any(test, feature = "test-util"))]
pub mod testing;

#[cfg(test)]
mod test_support;

pub use dispatcher::ToolDispatcher;
pub use registry::ToolRegistry;
// Errors live in helios-core per layering constraint N6 — re-export canonical
// names so helios-tools consumers don't need to reach into helios-core.
pub use helios_core::error::{PathEscapeReason, ToolError};
// Tool builtins — Phase 5 engine wires these via ToolRegistry::with_defaults,
// but direct re-export lets SDK / integration tests reach them by short path.
pub use tools::{Bash, Edit, Grep, Read, Write};
// Verifier surface — Phase 5 / 7 consumers construct TestRunnerVerifier at
// session start from helios.toml's [verifier] section.
pub use verifier::{TestRunnerVerifier, VerifyStrategy};

#[cfg(test)]
mod lib_tests {
    //! Smoke tests — scaffold compiles, re-exports resolve.

    #[test]
    fn crate_compiles() {
        // Construction of the canonical registry type proves the re-export.
        let _r = crate::ToolRegistry::new();
    }

    #[test]
    fn error_reexport_is_canonical() {
        // The re-exported `ToolError` must be the same type as the one in
        // `helios_core::error` — not a local shadow.
        let e: crate::ToolError = helios_core::error::ToolError::Cancelled;
        // Match proves the variant set is real.
        match e {
            helios_core::error::ToolError::Cancelled => {},
            _ => panic!("unexpected variant"),
        }
    }

    #[test]
    fn path_escape_reason_reexport() {
        let r: crate::PathEscapeReason = helios_core::error::PathEscapeReason::AbsolutePath;
        assert!(matches!(
            r,
            helios_core::error::PathEscapeReason::AbsolutePath
        ));
    }
}
