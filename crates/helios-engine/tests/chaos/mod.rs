//! Chaos harness top-level — plan 08-5-03.
//!
//! Glues the per-suite chaos modules together under a single `[[test]]
//! name = "chaos"` binary (cargo requires a top-level `.rs` entry point per
//! test binary). Declares:
//!
//! * [`ChaosRunReport`] — the serde-ser(de) shape written to
//!   `target/helios-chaos/<ts>/report.json`. Shape matches CONTEXT D-23.
//! * [`write_report`] — shared helper for both suites.
//! * `mod stream_watchdog_chaos` — D-20 4×fault-type 10k-iter harness.
//! * `mod subagent_oom_chaos` — D-21 rlimit-based OOM harness (Linux).
//!
//! Both suites SKIP unless `HELIOS_CHAOS=1` is set — the default
//! `cargo test -p helios-engine` run is unaffected.

use std::io::Write;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

mod stream_watchdog_chaos;
mod subagent_oom_chaos;

/// Serialized per-run report written once per chaos suite invocation.
///
/// Consumed by `helios_eval::ChaosCollector::load` (plan 08-5-03 task 3).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct ChaosRunReport {
    pub suite: String,
    pub run_count: u32,
    pub failures: Vec<(u32, String)>,
    pub accuracy_percent: f64,
    pub platform: String,
    pub duration_s: f64,
    pub skipped: bool,
}

/// Write `report` to `target/helios-chaos/<iso8601-utc>/report.json`.
///
/// Returns the written path on success. Test-only — test bodies swallow
/// the error on IO failure (`let _ = write_report(...)`) so the chaos
/// accuracy assertion still fires.
pub(crate) fn write_report(report: &ChaosRunReport) -> std::io::Result<PathBuf> {
    let ts = chrono::Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    let dir = PathBuf::from("target").join("helios-chaos").join(&ts);
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("report.json");
    let bytes = serde_json::to_vec_pretty(report)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    let mut f = std::fs::File::create(&path)?;
    f.write_all(&bytes)?;
    Ok(path)
}

// Silence dead-code warnings when a suite module stubs out a codepath.
// `ChaosRunReport` fields aren't read by the engine-side tests, only
// written — serde::Serialize counts as "read" for the compiler.
#[allow(dead_code)]
fn _unused_anchor() {
    let _ = ChaosRunReport {
        suite: String::new(),
        run_count: 0,
        failures: Vec::new(),
        accuracy_percent: 0.0,
        platform: String::new(),
        duration_s: 0.0,
        skipped: false,
    };
}
