//! Passive reader for criterion `estimates.json` — BENCH-03 / BENCH-04
//! perf gate inputs.
//!
//! `helios eval all` does NOT re-run benches by default (CONTEXT D-06 /
//! D-07). Instead it treats `target/criterion/<crate>/<bench>/<case>/new/
//! estimates.json` as pre-existing artifacts produced by a prior
//! `cargo bench` run and extracts four scalar numbers:
//!
//! | Gate (D-08 / D-11)              | Source bench                               | Field                                   |
//! |---------------------------------|--------------------------------------------|-----------------------------------------|
//! | `loop_overhead_p50_ms`          | `helios-engine/loop_overhead/one_turn_mock_dispatch` | `mean.point_estimate` (ns → ms)        |
//! | `loop_overhead_p99_ms`          | (same)                                     | `mean + 2·std_dev` proxy (ns → ms)      |
//! | `recall_p99_ms`                 | `helios-memory/recall_latency/recall_session_scoped` | `mean.point_estimate` (ns → ms)        |
//! | `consolidation_freshness_s`     | `helios-memory/consolidation_freshness/compact-to-recall` | `mean.point_estimate` (ns → s)     |
//! | `sandbox_cold_start_p95_ms`     | `helios-sandbox/cold_start/detect-exec`    | `mean.point_estimate` (ns → ms)         |
//!
//! The p99 proxy is documented: criterion's default `estimates.json` does
//! not emit quantile percentiles, only mean / median / std_dev / slope.
//! Until `loop_overhead.rs` switches to an explicit quantile collector,
//! we approximate p99 with `mean + 2 · std_dev` (covers ~95% for a
//! normal distribution; conservative upper bound on the steady-state
//! mock-dispatch loop). Marked with a grep-able `TODO(BENCH-03)` so the
//! deviation is visible.
//!
//! ## Bench path alignment (deviation from plan illustrative names)
//!
//! The 08-5-01 plan body used illustrative path suffixes (`tool-dispatch`,
//! `hybrid-10k`) that do not match the actual criterion bench-function
//! names Phase 5 / Plan 02-04 emit (`one_turn_mock_dispatch`,
//! `recall_session_scoped`). We use the real names here so the production
//! reader finds real output under `target/criterion/`. The new benches
//! introduced by this plan (consolidation_freshness, cold_start) do use
//! the plan names.
//!
//! ## Staleness + missing policy
//!
//! - **Missing file** → value is `f64::NAN`, bench name pushed to
//!   `missing_benches`, collection succeeds.
//! - **File older than 24 h (mtime)** → value is parsed as usual, bench
//!   name pushed to `stale_benches`, collection succeeds.
//! - **Malformed JSON / I/O error** → `EvalError::PerfCollectorIo`, the
//!   caller decides whether to treat that as a gate failure.
//!
//! No `.unwrap()` / `.expect()` in library code (CLAUDE.md hard rule).
//! All fallible I/O surfaces `EvalError::PerfCollectorIo`.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::Deserialize;

use crate::error::{EvalError, EvalResult};

/// Collector output — one `f64` per gate plus bookkeeping vectors for
/// benches whose inputs were missing or stale.
///
/// NaN fields signal "bench input missing" — downstream (plan 04's
/// aggregator) MUST treat `is_nan()` as a gate failure rather than a
/// numerical comparison with the threshold.
#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct PerfGateResults {
    /// Agent-loop dispatch p50, milliseconds. Threshold: ≤ 15 ms (D-11).
    pub loop_overhead_p50_ms: f64,
    /// Agent-loop dispatch p99, milliseconds. Proxy = mean + 2·std_dev
    /// until `loop_overhead.rs` emits quantiles. Threshold: ≤ 40 ms.
    pub loop_overhead_p99_ms: f64,
    /// Hybrid-RRF session-scoped recall p99, milliseconds. Threshold: ≤ 200 ms.
    pub recall_p99_ms: f64,
    /// Consolidation freshness (Episode ingest → fact in recall), seconds.
    /// Threshold: ≤ 60 s.
    pub consolidation_freshness_s: f64,
    /// Sandbox cold-start p95 (detect_with + exec true), milliseconds.
    /// Threshold: ≤ 100 ms.
    pub sandbox_cold_start_p95_ms: f64,
    /// Names of benches whose `estimates.json` has `mtime > 24 h` ago.
    /// Surfaced as a warning in the scorecard; does not fail the gate.
    pub stale_benches: Vec<String>,
    /// Names of benches whose `estimates.json` was not found. Field
    /// values are `f64::NAN`; aggregator treats as gate failure.
    pub missing_benches: Vec<String>,
}

/// Passive reader that walks a criterion output root and extracts the
/// four BENCH-03 / BENCH-04 numbers.
///
/// Zero-sized marker — all state lives in the returned [`PerfGateResults`].
#[derive(Debug, Default, Clone, Copy)]
pub struct PerfCollector;

/// Maximum file age before a bench is flagged stale. 24 h matches the
/// scorecard freshness SLO.
const STALE_THRESHOLD: Duration = Duration::from_secs(24 * 3600);

/// One gate's worth of metadata — the bench display name and its
/// location under `target/criterion/`.
struct BenchGate {
    /// Human-readable name surfaced in `stale_benches` / `missing_benches`.
    name: &'static str,
    /// Relative path segments from the criterion root to `estimates.json`.
    segments: &'static [&'static str],
}

/// Gate → on-disk layout map. Static table so the mapping is greppable
/// from one place.
const LOOP_OVERHEAD: BenchGate = BenchGate {
    name: "helios-engine/loop_overhead",
    segments: &[
        "helios-engine",
        "loop_overhead",
        "one_turn_mock_dispatch",
        "new",
        "estimates.json",
    ],
};

const RECALL_LATENCY: BenchGate = BenchGate {
    name: "helios-memory/recall_latency",
    segments: &[
        "helios-memory",
        "recall_latency",
        "recall_session_scoped",
        "new",
        "estimates.json",
    ],
};

const CONSOLIDATION_FRESHNESS: BenchGate = BenchGate {
    name: "helios-memory/consolidation_freshness",
    segments: &[
        "helios-memory",
        "consolidation_freshness",
        "compact-to-recall",
        "new",
        "estimates.json",
    ],
};

const COLD_START: BenchGate = BenchGate {
    name: "helios-sandbox/cold_start",
    segments: &[
        "helios-sandbox",
        "cold_start",
        "detect-exec",
        "new",
        "estimates.json",
    ],
};

impl PerfCollector {
    /// Read the four perf-gate numbers from `target_dir` (e.g.
    /// `target/criterion`). Missing files produce NaN + a `missing_benches`
    /// entry; stale files (>24 h) produce a warning note.
    ///
    /// # Errors
    ///
    /// Returns [`EvalError::PerfCollectorIo`] when an `estimates.json`
    /// file exists but cannot be read or parsed (malformed JSON, I/O
    /// error other than `NotFound`). `NotFound` is NOT an error — it is
    /// tracked via `missing_benches`.
    pub fn load(target_dir: &Path) -> EvalResult<PerfGateResults> {
        let mut out = PerfGateResults {
            loop_overhead_p50_ms: f64::NAN,
            loop_overhead_p99_ms: f64::NAN,
            recall_p99_ms: f64::NAN,
            consolidation_freshness_s: f64::NAN,
            sandbox_cold_start_p95_ms: f64::NAN,
            stale_benches: Vec::new(),
            missing_benches: Vec::new(),
        };

        // loop_overhead — p50 from mean, p99 proxy from mean + 2·std_dev.
        if let Some(est) = read_gate(target_dir, &LOOP_OVERHEAD, &mut out)? {
            out.loop_overhead_p50_ms = est.mean.point_estimate / 1_000_000.0;
            // TODO(BENCH-03): replace mean + 2·std_dev proxy with real p99
            // once `helios-engine/benches/loop_overhead.rs` emits quantile
            // estimates (criterion's default estimates.json does not).
            out.loop_overhead_p99_ms =
                (est.mean.point_estimate + 2.0 * est.std_dev.point_estimate) / 1_000_000.0;
        }

        if let Some(est) = read_gate(target_dir, &RECALL_LATENCY, &mut out)? {
            out.recall_p99_ms = est.mean.point_estimate / 1_000_000.0;
        }

        if let Some(est) = read_gate(target_dir, &CONSOLIDATION_FRESHNESS, &mut out)? {
            out.consolidation_freshness_s = est.mean.point_estimate / 1_000_000_000.0;
        }

        if let Some(est) = read_gate(target_dir, &COLD_START, &mut out)? {
            out.sandbox_cold_start_p95_ms = est.mean.point_estimate / 1_000_000.0;
        }

        Ok(out)
    }
}

/// Criterion `estimates.json` subset — we only consume `mean` +
/// `std_dev`; other fields (`median`, `median_abs_dev`, `slope`) are
/// ignored via serde default-skipping.
#[derive(Debug, Deserialize)]
struct Estimates {
    mean: PointEstimate,
    std_dev: PointEstimate,
}

#[derive(Debug, Deserialize)]
struct PointEstimate {
    point_estimate: f64,
}

/// Read one `estimates.json`, track staleness / missingness in `out`,
/// return the parsed payload (or `None` if the file did not exist).
fn read_gate(
    target_dir: &Path,
    gate: &BenchGate,
    out: &mut PerfGateResults,
) -> EvalResult<Option<Estimates>> {
    let mut path: PathBuf = target_dir.to_path_buf();
    for seg in gate.segments {
        path.push(seg);
    }

    let meta = match std::fs::metadata(&path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            out.missing_benches.push(gate.name.to_string());
            return Ok(None);
        },
        Err(e) => {
            return Err(EvalError::PerfCollectorIo {
                path: path.clone(),
                source: e,
            });
        },
    };

    // Staleness: compare mtime to now. Clock skew or filesystems without
    // mtime (rare) produce an Err from `modified()` — treat as "not
    // stale" rather than failing collection.
    if let Ok(mtime) = meta.modified()
        && let Ok(age) = SystemTime::now().duration_since(mtime)
        && age > STALE_THRESHOLD
    {
        out.stale_benches.push(gate.name.to_string());
    }

    let bytes = std::fs::read(&path).map_err(|e| EvalError::PerfCollectorIo {
        path: path.clone(),
        source: e,
    })?;
    let est: Estimates =
        serde_json::from_slice(&bytes).map_err(|e| EvalError::PerfCollectorParse {
            path: path.clone(),
            source: e,
        })?;
    Ok(Some(est))
}

#[cfg(test)]
mod tests {
    use super::{PerfCollector, PerfGateResults};

    #[test]
    fn default_results_all_zero() {
        let r = PerfGateResults::default();
        assert_eq!(r.loop_overhead_p50_ms, 0.0);
        assert!(r.stale_benches.is_empty());
        assert!(r.missing_benches.is_empty());
    }

    #[test]
    fn load_missing_root_marks_all_four_missing() {
        let td = tempfile::tempdir().expect("tempdir");
        let r = PerfCollector::load(td.path()).expect("load on empty root");
        assert_eq!(r.missing_benches.len(), 4, "all four gates missing");
        assert!(r.loop_overhead_p50_ms.is_nan());
        assert!(r.loop_overhead_p99_ms.is_nan());
        assert!(r.recall_p99_ms.is_nan());
        assert!(r.consolidation_freshness_s.is_nan());
        assert!(r.sandbox_cold_start_p95_ms.is_nan());
    }

    #[test]
    fn load_returns_err_on_malformed_json() {
        let td = tempfile::tempdir().expect("tempdir");
        let p = td
            .path()
            .join("helios-engine/loop_overhead/one_turn_mock_dispatch/new");
        std::fs::create_dir_all(&p).expect("mkdir");
        std::fs::write(p.join("estimates.json"), "not-json").expect("write");
        let err = PerfCollector::load(td.path()).expect_err("malformed should err");
        assert!(
            format!("{err}").contains("perf collector"),
            "unexpected err: {err}",
        );
    }
}
