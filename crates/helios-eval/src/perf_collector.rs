//! Passive reader for criterion `estimates.json` output — bodies populated by Plan 08-5-01.
//!
//! Wave-1 seeded stub: Plan 08-5-01 (perf-gate collectors) overwrites this file with the
//! full implementation (`PerfCollector::load(target_dir)` + all `PerfGateResults` fields
//! per CONTEXT D-06..D-11). The skeleton exists so Plan 00's `pub use` re-exports in
//! `lib.rs` resolve at compile time while Wave-1 plans execute in parallel.
#![allow(dead_code)]

/// Seeded stub — Plan 08-5-01 populates all fields per D-08 / D-11
/// (`loop_overhead_p50_ms`, `loop_overhead_p99_ms`, `recall_p99_ms`,
/// `consolidation_freshness_s`, `sandbox_cold_start_p95_ms`, `stale_benches`,
/// `missing_benches`).
#[derive(Debug, Default, Clone)]
pub struct PerfGateResults {
    // TODO(08-5-01): populate all fields per D-08 / D-11
}

/// Seeded stub — Plan 08-5-01 implements `load(target_dir)` per D-06
/// (passive reader of `target/criterion/<bench>/<case>/new/estimates.json`).
#[derive(Debug, Default)]
pub struct PerfCollector;
