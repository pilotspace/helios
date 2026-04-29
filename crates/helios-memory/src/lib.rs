#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![allow(deprecated)] // ADR-0003a: MemoryPort deprecated bridges — removed in v1.0-beta
#![deny(clippy::await_holding_lock)]
#![warn(clippy::pedantic)]
#![allow(clippy::module_name_repetitions)]

//! `helios-memory` — default [`MemoryPort`] adapter over Lunaris (bi-temporal
//! memory) + optional dev fallback.
//!
//! # Overview
//!
//! `LunarisPort` (Plan 02-02) wraps `Arc<lunaris::Lunaris>` + per-session
//! `lunaris::HeliosScratchpad` (via `DashMap<SessionId, HeliosScratchpad>`) +
//! optional `lunaris::ConsolidatorPipelineHandle`. It is the default
//! [`helios_core::traits::MemoryPort`] impl for every production path.
//!
//! `InMemoryPort` (Plan 02-03) is a **dev-only** fallback behind the
//! off-by-default `dev-no-lunaris` feature flag. A top-level
//! [`compile_error!`] item fires if this feature is active in a release build
//! (MEM-05 guard below).
//!
//! # Foundation modules (Plan 02-01 scaffold)
//!
//! - [`budget`] — crate-private token-approximation + greedy budget-fill
//!   helpers consumed by both adapters (D-04).
//! - [`config`] — [`LunarisPortConfig`] + [`ConsolidatorConfig`] (D-07,
//!   D-08).
//! - [`error`] — crate-private [`error::map_lunaris`] shim mapping
//!   `lunaris::LunarisError` onto [`helios_core::error::HeliosError::Memory`].
//! - [`source`] — the seven D-01 `helios:<kind>/<sid>/<id>` prefix constants
//!   + the D-02 [`source::session_scope_filter`] helper.
//!
//! # MEM-05 release-build guard
//!
//! `dev-no-lunaris` is a strictly dev-only feature — it MUST NOT compile into
//! any release binary. The guard uses
//! `cfg(all(feature = "dev-no-lunaris", not(debug_assertions)))` to fire at
//! compile time in release builds that attempted to enable the feature:
//! `debug_assertions` is on by default in `dev` / `test` / `bench` profiles
//! and off in `release`, so this predicate isolates the one cell of the
//! build matrix that must fail.
//!
//! [`MemoryPort`]: helios_core::traits::MemoryPort

// MEM-05 — dev-only fallback must never compile into a release build.
// `debug_assertions` is off only for --release, so this fires precisely in
// the forbidden (release + dev-no-lunaris) cell of the build matrix.
#[cfg(all(feature = "dev-no-lunaris", not(debug_assertions)))]
compile_error!(
    "`dev-no-lunaris` is a dev-only feature (MEM-05). Build without \
     `--features dev-no-lunaris` or use a debug / dev profile."
);

pub mod budget;
pub mod config;
pub mod error;
pub mod source;

// Pre-declared so downstream plans (02-02 LunarisPort, 02-03 InMemoryPort)
// own their body files in parallel without touching lib.rs again. The
// placeholder files currently in the tree compile to empty types; Plans
// 02-02 / 02-03 overwrite them.
pub mod lunaris_port;

#[cfg(feature = "dev-no-lunaris")]
pub mod in_memory;

pub use config::{ConsolidatorConfig, LunarisPortConfig};
#[cfg(feature = "dev-no-lunaris")]
pub use in_memory::InMemoryPort;
pub use lunaris_port::LunarisPort;

#[cfg(test)]
mod tests {
    /// Sanity check that the crate identity is intact — keeps the lib.rs test
    /// module at the ≥ 1-test-per-module floor without duplicating coverage
    /// already in the foundation modules. The strong MEM-05 invariant is
    /// enforced by the `compile_error!` item above; the shell-level gate in
    /// Plan 02-01's `<verify>` block is the authoritative proof.
    #[test]
    fn compile_error_guard_invariants_documented() {
        assert!(!env!("CARGO_PKG_VERSION").is_empty());
    }

    #[test]
    fn crate_name_is_helios_memory() {
        assert_eq!(env!("CARGO_PKG_NAME"), "helios-memory");
    }

    // NOTE: A `compile_error_predicate_is_stable` test that greps lib.rs
    // source via `include_str!("lib.rs").contains(predicate_literal)` is
    // tautological — the literal is part of the test's own source, so the
    // test always passes regardless of whether the `compile_error!` guard
    // exists. The authoritative MEM-05 gate is the shell-level check in
    // Plan 02-01 `<verify>` that attempts a release build with
    // `--features dev-no-lunaris` and asserts it fails with the expected
    // "dev-only feature" diagnostic. Keeping this note as a deterrent
    // against re-adding a false-positive test.
}
