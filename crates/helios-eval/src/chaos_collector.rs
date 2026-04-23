//! Passive reader for chaos-run reports under `target/helios-chaos/` — bodies populated by Plan 08-5-03.
//!
//! Wave-1 seeded stub: Plan 08-5-03 (chaos harness) overwrites this file with the
//! full implementation. The skeleton exists so Plan 00's `pub use` re-exports in
//! `lib.rs` resolve at compile time.
#![allow(dead_code)]

/// Seeded stub — Plan 08-5-03 populates fields per D-23
/// (`watchdog_accuracy_percent`, `subagent_isolation_accuracy_percent`,
/// `watchdog_skipped`, `subagent_skipped`, `missing_runs`).
#[derive(Debug, Default, Clone)]
pub struct ChaosGateResults {
    // TODO(08-5-03): populate fields per D-23
}

/// Seeded stub — Plan 08-5-03 implements `load(target_dir)` per D-23
/// (passive reader of the latest `target/helios-chaos/<timestamp>/report.json`).
#[derive(Debug, Default)]
pub struct ChaosCollector;
