//! v0.1.0-alpha ship-gate scorecard composition — bodies populated by Plan 08-5-04.
//!
//! Wave-1 seeded stub: Plan 08-5-04 (aggregator + markdown writer) overwrites this file
//! with the full `AlphaShipGateReport` composition, verdict logic, and markdown/JSON
//! renderers per CONTEXT D-24..D-28. The skeleton exists so Plan 00's `pub use`
//! re-exports in `lib.rs` resolve at compile time.
#![allow(dead_code)]

/// Seeded stub — Plan 08-5-04 fills fields + impls per D-24 / D-27
/// (`timestamp`, `helios_git_sha`, `suites`, `perf_gates`, `chaos_gates`,
/// `per_gate_result`, `verdict`).
#[derive(Debug, Default)]
pub struct AlphaShipGateReport {
    // TODO(08-5-04): populate fields per D-24
}

/// Seeded stub — Plan 08-5-04 populates the five variants per D-26
/// (`Green`, `BlockedPrimary`, `BlockedPerf`, `BlockedChaos`, `Regression`).
#[derive(Debug, Default)]
pub enum ShipGateVerdict {
    /// Default variant — every gate passes. Plan 08-5-04 replaces with full discriminants.
    #[default]
    Green,
    // TODO(08-5-04): BlockedPrimary, BlockedPerf, BlockedChaos, Regression
}

/// Seeded stub — Plan 08-5-04 fills fields per D-24
/// (`name`, `target`, `actual`, `passed`, `notes`).
#[derive(Debug, Default, Clone)]
pub struct GateResult {
    // TODO(08-5-04): populate fields per D-24
}
