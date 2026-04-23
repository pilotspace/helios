//! Passive reader for chaos-run reports written under
//! `target/helios-chaos/<iso8601-utc>/report.json` by plan 08-5-03's
//! engine-side harness (see `crates/helios-engine/tests/chaos/`).
//!
//! Shape mirrors [`crate::PerfCollector`] — no side effects beyond reading
//! the filesystem. The aggregator (plan 08-5-04) composes both collectors
//! into the final `AlphaShipGateReport`.
//!
//! ## Reconciliation with D-23
//!
//! The engine harness writes **one `report.json` per suite-run** (two
//! suites → two timestamped directories per `cargo test -p helios-engine`
//! invocation). [`ChaosCollector::load`] scans every timestamped directory
//! under the root, keeps reports within a **7-day freshness horizon**,
//! and picks the most recent report for each of `stream_watchdog` and
//! `subagent_oom`. If a suite has no report within the horizon its name
//! lands in [`ChaosGateResults::missing_runs`] and its accuracy fields
//! default to `f64::NAN`.

use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

use crate::error::{EvalError, EvalResult};

/// Per-suite chaos report — the on-disk JSON shape emitted by
/// `crates/helios-engine/tests/chaos/mod.rs::write_report`.
///
/// Kept `pub` (not `pub(crate)`) so downstream tooling and the aggregator
/// can deserialize directly.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChaosRunReport {
    /// Suite name — `"stream_watchdog"` or `"subagent_oom"`.
    pub suite: String,
    /// Total iteration count (10k faulty + 100 clean for stream_watchdog).
    pub run_count: u32,
    /// `(iteration_index, reason)` for each failed iteration.
    pub failures: Vec<(u32, String)>,
    /// `(run_count - failures.len()) / run_count * 100`.
    pub accuracy_percent: f64,
    /// `std::env::consts::OS` at run time.
    pub platform: String,
    /// Wall-clock duration in seconds.
    pub duration_s: f64,
    /// `true` when the suite skipped for platform reasons (macOS
    /// subagent-OOM per D-21).
    pub skipped: bool,
}

/// Aggregated chaos-gate view — consumed by the BENCH-04 ship gate.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct ChaosGateResults {
    /// Zero-false-positive stream-watchdog accuracy. `f64::NAN` when no
    /// run was found within the freshness horizon.
    pub watchdog_accuracy_percent: f64,
    /// Subagent OOM isolation accuracy. `f64::NAN` when no run was
    /// found.
    pub subagent_isolation_accuracy_percent: f64,
    /// `true` when the most recent stream-watchdog run reported
    /// `skipped: true` (not currently produced — kept for symmetry).
    pub watchdog_skipped: bool,
    /// `true` when the most recent subagent-OOM run reported
    /// `skipped: true` (macOS per D-21).
    pub subagent_skipped: bool,
    /// Suite names with no report inside the 7-day horizon.
    pub missing_runs: Vec<String>,
}

/// Freshness horizon for report selection — directories older than this
/// are ignored. 7 days per D-23 reconciliation.
const FRESHNESS_HORIZON: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// Passive reader for chaos reports. Stateless — spawn per-call.
#[derive(Debug, Default)]
pub struct ChaosCollector;

impl ChaosCollector {
    /// Walk `target_dir` (typically `target/helios-chaos`) and pick the
    /// most-recently-modified report for each suite within the 7-day
    /// freshness horizon.
    ///
    /// Returns [`ChaosGateResults`] populated for every suite that was
    /// found. Missing suites are appended to `missing_runs` and their
    /// accuracy fields are set to `f64::NAN`.
    ///
    /// # Errors
    ///
    /// - [`EvalError::Io`] when `target_dir` exists but cannot be read,
    ///   or a discovered `report.json` cannot be opened.
    /// - [`EvalError::DatasetParse`] when a discovered `report.json` is
    ///   malformed.
    ///
    /// Missing `target_dir` is **not** an error — it yields a result
    /// with both suites in `missing_runs`.
    pub fn load(target_dir: &Path) -> EvalResult<ChaosGateResults> {
        let mut out = ChaosGateResults {
            watchdog_accuracy_percent: f64::NAN,
            subagent_isolation_accuracy_percent: f64::NAN,
            watchdog_skipped: false,
            subagent_skipped: false,
            missing_runs: Vec::new(),
        };

        if !target_dir.exists() {
            out.missing_runs.push("stream_watchdog".into());
            out.missing_runs.push("subagent_oom".into());
            return Ok(out);
        }

        let mut candidates: Vec<(SystemTime, ChaosRunReport)> = Vec::new();
        let now = SystemTime::now();

        for entry in fs::read_dir(target_dir)? {
            let entry = entry?;
            let ft = entry.file_type()?;
            if !ft.is_dir() {
                continue;
            }
            let report_path = entry.path().join("report.json");
            if !report_path.is_file() {
                continue;
            }
            let md = fs::metadata(&report_path)?;
            let mtime = md.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            if let Ok(age) = now.duration_since(mtime)
                && age > FRESHNESS_HORIZON
            {
                continue;
            }
            let bytes = fs::read(&report_path)?;
            let report: ChaosRunReport =
                serde_json::from_slice(&bytes).map_err(EvalError::DatasetParse)?;
            candidates.push((mtime, report));
        }

        // Freshest first.
        candidates.sort_by(|a, b| b.0.cmp(&a.0));

        let mut watchdog: Option<ChaosRunReport> = None;
        let mut subagent: Option<ChaosRunReport> = None;

        for (_, rpt) in candidates {
            match rpt.suite.as_str() {
                "stream_watchdog" if watchdog.is_none() => watchdog = Some(rpt),
                "subagent_oom" if subagent.is_none() => subagent = Some(rpt),
                _ => {},
            }
            if watchdog.is_some() && subagent.is_some() {
                break;
            }
        }

        if let Some(w) = watchdog {
            out.watchdog_accuracy_percent = w.accuracy_percent;
            out.watchdog_skipped = w.skipped;
        } else {
            out.missing_runs.push("stream_watchdog".into());
        }

        if let Some(s) = subagent {
            out.subagent_isolation_accuracy_percent = s.accuracy_percent;
            out.subagent_skipped = s.skipped;
        } else {
            out.missing_runs.push("subagent_oom".into());
        }

        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn write_run(dir: &Path, name: &str, json: &str) {
        let run = dir.join(name);
        fs::create_dir_all(&run).expect("mkdir run");
        fs::write(run.join("report.json"), json).expect("write report");
    }

    #[test]
    fn missing_target_dir_yields_both_missing() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let res = ChaosCollector::load(&tmp.path().join("does-not-exist"))
            .expect("load ok");
        assert_eq!(res.missing_runs.len(), 2);
        assert!(res.watchdog_accuracy_percent.is_nan());
        assert!(res.subagent_isolation_accuracy_percent.is_nan());
    }

    #[test]
    fn loads_watchdog_only_marks_subagent_missing() {
        let tmp = tempfile::tempdir().expect("tempdir");
        write_run(
            tmp.path(),
            "20260423T120000Z",
            r#"{"suite":"stream_watchdog","run_count":10100,"failures":[],
                "accuracy_percent":100.0,"platform":"linux","duration_s":287.3,
                "skipped":false}"#,
        );
        let res = ChaosCollector::load(tmp.path()).expect("load ok");
        assert_eq!(res.watchdog_accuracy_percent, 100.0);
        assert!(!res.watchdog_skipped);
        assert!(res.subagent_isolation_accuracy_percent.is_nan());
        assert_eq!(res.missing_runs, vec!["subagent_oom".to_string()]);
    }

    #[test]
    fn loads_both_suites_from_separate_dirs() {
        let tmp = tempfile::tempdir().expect("tempdir");
        write_run(
            tmp.path(),
            "20260423T120000Z",
            r#"{"suite":"stream_watchdog","run_count":10100,"failures":[],
                "accuracy_percent":100.0,"platform":"linux","duration_s":287.3,
                "skipped":false}"#,
        );
        write_run(
            tmp.path(),
            "20260423T120500Z",
            r#"{"suite":"subagent_oom","run_count":10000,"failures":[],
                "accuracy_percent":100.0,"platform":"linux","duration_s":412.5,
                "skipped":false}"#,
        );
        let res = ChaosCollector::load(tmp.path()).expect("load ok");
        assert_eq!(res.watchdog_accuracy_percent, 100.0);
        assert_eq!(res.subagent_isolation_accuracy_percent, 100.0);
        assert!(res.missing_runs.is_empty());
    }

    #[test]
    fn honors_skipped_flag_on_macos_subagent() {
        let tmp = tempfile::tempdir().expect("tempdir");
        write_run(
            tmp.path(),
            "20260423T120000Z",
            r#"{"suite":"subagent_oom","run_count":0,"failures":[],
                "accuracy_percent":100.0,"platform":"macos","duration_s":0.0,
                "skipped":true}"#,
        );
        let res = ChaosCollector::load(tmp.path()).expect("load ok");
        assert!(res.subagent_skipped);
        assert_eq!(res.subagent_isolation_accuracy_percent, 100.0);
        assert!(
            res.missing_runs.contains(&"stream_watchdog".to_string()),
            "watchdog should be missing"
        );
    }
}
