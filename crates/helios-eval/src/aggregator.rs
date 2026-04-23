//! v0.1.0-alpha ship-gate scorecard composition.
//!
//! Composes every prior Phase 8.5 plan's output into a single
//! [`AlphaShipGateReport`] consumed by `helios eval all` (plan 08-5-04 Task
//! 3). Implements the D-26 verdict decision logic, the D-25 section-ordered
//! markdown emission, and the D-11 greppable gate-threshold constants.
//!
//! ## Gate thresholds (D-11)
//!
//! All thresholds live as `pub const` values so they are greppable from one
//! place and test-pinnable without crossing crate boundaries.
//!
//! | Constant                              | Value  | Source     |
//! |---------------------------------------|--------|------------|
//! | [`LOOP_OVERHEAD_P50_MAX_MS`]          | 15.0   | PROJECT §perf hard-gate |
//! | [`LOOP_OVERHEAD_P99_MAX_MS`]          | 40.0   | Phase 8.5 D-08 |
//! | [`RECALL_P99_MAX_MS`]                 | 200.0  | PROJECT §perf hard-gate |
//! | [`CONSOLIDATION_FRESHNESS_MAX_S`]     | 60.0   | PROJECT §perf hard-gate |
//! | [`SANDBOX_COLD_START_P95_MAX_MS`]     | 100.0  | PROJECT §perf hard-gate |
//! | [`TB2_PRIMARY_MIN_PERCENT`]           | 58.0   | PROJECT ship gate (BENCH-01) |
//! | [`SWE_PRO_SECONDARY_MIN_PERCENT`]     | 45.0   | PROJECT §benchmark honesty (BENCH-02) |
//! | [`WATCHDOG_CHAOS_MIN_PERCENT`]        | 100.0  | BENCH-04 |
//! | [`SUBAGENT_ISOLATION_MIN_PERCENT`]    | 100.0  | BENCH-04 |
//!
//! ## Verdict priority (D-26)
//!
//! `decide_verdict` follows primary → perf → chaos order:
//!
//! 1. TB-2 < 58 % OR TB-2 suite missing          → [`ShipGateVerdict::BlockedPrimary`]
//! 2. Any failing `perf.*` gate                  → [`ShipGateVerdict::BlockedPerf`]
//! 3. Any failing `chaos.*` gate                 → [`ShipGateVerdict::BlockedChaos`]
//! 4. Otherwise                                  → [`ShipGateVerdict::Green`]
//!
//! The [`ShipGateVerdict::Regression`] variant is plumbed for Phase 9's
//! "> 5 % drop vs. previous green" gate but is never returned by the Phase
//! 8.5 aggregator.

use std::collections::BTreeMap;
use std::fmt::Write;

use serde::{Deserialize, Serialize};

use crate::scorecard::Scorecard;
use crate::{ChaosGateResults, PerfGateResults};

// ─── Gate-threshold constants (D-11) ────────────────────────────────────

/// Maximum p50 agent-loop dispatch overhead, milliseconds.
pub const LOOP_OVERHEAD_P50_MAX_MS: f64 = 15.0;
/// Maximum p99 agent-loop dispatch overhead, milliseconds.
pub const LOOP_OVERHEAD_P99_MAX_MS: f64 = 40.0;
/// Maximum p99 hybrid-RRF recall latency, milliseconds.
pub const RECALL_P99_MAX_MS: f64 = 200.0;
/// Maximum consolidation freshness (Episode ingest → fact in recall), seconds.
pub const CONSOLIDATION_FRESHNESS_MAX_S: f64 = 60.0;
/// Maximum sandbox cold-start p95, milliseconds.
pub const SANDBOX_COLD_START_P95_MAX_MS: f64 = 100.0;
/// Minimum TB-2 primary pass rate, percent. **Primary ship gate (BENCH-01).**
pub const TB2_PRIMARY_MIN_PERCENT: f64 = 58.0;
/// Minimum SWE-Bench Pro secondary pass rate, percent (reporting-only per D-26).
pub const SWE_PRO_SECONDARY_MIN_PERCENT: f64 = 45.0;
/// Minimum stream-watchdog chaos-run accuracy, percent.
pub const WATCHDOG_CHAOS_MIN_PERCENT: f64 = 100.0;
/// Minimum subagent-isolation chaos-run accuracy, percent.
pub const SUBAGENT_ISOLATION_MIN_PERCENT: f64 = 100.0;

// ─── D-34 pinned version constants ──────────────────────────────────────
//
// Each is a `pub const` so greppable from one place and bump-on-upstream-bump
// with a single edit. Values reflect upstream state at v0.1.0-alpha freeze.

/// Terminal-Bench 2.0 harness version pinned into every scorecard (D-34).
/// Captured from tbench.ai/leaderboard/terminal-bench/2.0 reference at
/// v0.1.0-alpha freeze. Runtime `tb --version` takes precedence when
/// available (see `Reproducibility::capture`); this constant is the
/// fallback + the metadata-pin default.
pub const TB2_HARNESS_VERSION_DEFAULT: &str = "terminal-bench-2.0";
/// Terminal-Bench 2.0 dataset version pinned into every scorecard (D-34).
pub const TB2_DATASET_VERSION_DEFAULT: &str = "tb2-dataset-v1";
/// Scale SEAL standardized-harness commit pinned at alpha freeze (D-34).
/// Value is the SEAL harness revision used for SWE-Bench Pro scoring per
/// PROJECT.md's honesty requirement. Update when SEAL publishes a new
/// harness commit; `build-env` overrides via `option_env!("SEAL_HARNESS_COMMIT")`.
pub const SEAL_HARNESS_COMMIT_DEFAULT: &str = "seal-swebench-pro-2026-04";
/// τ-Bench release version pinned into every scorecard (D-34).
pub const TAU_BENCH_VERSION_DEFAULT: &str = "tau-bench-v0.1.0";
/// GAIA benchmark release version pinned into every scorecard (D-34).
pub const GAIA_VERSION_DEFAULT: &str = "gaia-level1-v1";

// ─── Domain types (D-24) ────────────────────────────────────────────────

/// One gate's pass/fail verdict, target, and actual — the leaf row that
/// feeds the markdown and JSON emitters.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GateResult {
    /// Canonical gate name — e.g. `"primary.tb2_pass_rate"`, `"perf.loop_overhead_p50_ms"`.
    pub name: String,
    /// Human-readable target threshold (e.g. `"≥ 58%"` or `"≤ 15 ms"`).
    pub target: String,
    /// Human-readable measured value (e.g. `"62.0%"` or `"8.00 ms"`).
    pub actual: String,
    /// `true` when the measured value meets the threshold.
    pub passed: bool,
    /// Optional note — explains skipped / missing / stale gates and
    /// non-blocking failures (secondary suites).
    pub notes: Option<String>,
}

/// Final ship-gate verdict. Exactly five variants per D-24.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ShipGateVerdict {
    /// Every gate passed — alpha release is cleared.
    Green,
    /// Primary ship gate (TB-2 ≥ 58 %, BENCH-01) failed.
    BlockedPrimary {
        /// Gate identifier (e.g. `"BENCH-01"`).
        gate: String,
        /// Human-readable actual value or reason (e.g. `"40.0%"`, `"missing"`).
        actual: String,
    },
    /// One or more performance gates failed.
    BlockedPerf {
        /// Names of every failing `perf.*` gate, in deterministic order.
        gates: Vec<String>,
    },
    /// One or more chaos gates failed.
    BlockedChaos {
        /// Names of every failing `chaos.*` gate.
        gates: Vec<String>,
    },
    /// Regression guard (Phase 9+). Plumbed for forward compatibility; never
    /// returned by the Phase 8.5 aggregator.
    Regression {
        /// Names of every regressed gate.
        gates: Vec<String>,
    },
}

/// v0.1.0-alpha ship-gate scorecard — the single artifact `helios eval all`
/// emits and Phase 9 consumes to decide alpha release.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AlphaShipGateReport {
    /// ISO-8601 UTC timestamp at aggregation time.
    pub timestamp: String,
    /// Helios git SHA captured at build time (or `"unknown"`).
    pub helios_git_sha: String,
    /// Per-suite [`Scorecard`]s — BTree-ordered key → deterministic JSON + MD.
    pub suites: BTreeMap<String, Scorecard>,
    /// Perf-gate values + stale/missing bookkeeping.
    pub perf_gates: PerfGateResults,
    /// Chaos-gate values + skip/missing bookkeeping.
    pub chaos_gates: ChaosGateResults,
    /// Canonical per-gate map — the source of truth for markdown rows.
    pub per_gate_result: BTreeMap<String, GateResult>,
    /// Final verdict (D-26).
    pub verdict: ShipGateVerdict,
    /// D-34 pinned metadata — harness versions, toolchain, git rev, capture
    /// timestamp. `None` on legacy reports constructed before Phase 9-06;
    /// `Some(_)` on every fresh `helios eval all` emission.
    #[serde(default)]
    pub metadata: Option<ScorecardMetadata>,
}

/// D-34 pinned scorecard metadata — every field is load-bearing for the
/// ROADMAP honesty requirement. Captured at scorecard-generation time via
/// [`ScorecardMetadata::capture`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScorecardMetadata {
    /// Terminal-Bench 2.0 harness version (e.g. `"terminal-bench-2.0"`).
    pub tb2_harness_version: String,
    /// Terminal-Bench 2.0 dataset version (e.g. `"tb2-dataset-v1"`).
    pub tb2_dataset_version: String,
    /// Scale SEAL standardized harness commit used for SWE-Bench Pro.
    pub seal_harness_commit: String,
    /// τ-Bench release version.
    pub tau_bench_version: String,
    /// GAIA benchmark release version.
    pub gaia_version: String,
    /// `rustc --version` output (compile-time `RUSTC_VERSION` env; `"unknown"` fallback).
    pub rustc_version: String,
    /// Cargo-package version of `helios-eval` at capture time.
    pub helios_version: String,
    /// `git rev-parse HEAD` at capture time (`"unknown"` when git unavailable).
    pub git_rev: String,
    /// ISO-8601 UTC timestamp at capture (via `chrono::Utc::now()`).
    pub captured_at: chrono::DateTime<chrono::Utc>,
}

impl ScorecardMetadata {
    /// Capture D-34 metadata at scorecard-generation time. All fields are
    /// best-effort — unknown upstream values fall back to `"unknown"` rather
    /// than panicking, matching the rest of the scorecard's honesty contract
    /// ("honestly absent beats misleading").
    #[must_use]
    pub fn capture() -> Self {
        Self {
            tb2_harness_version: option_env!("HELIOS_TB2_HARNESS_VERSION")
                .unwrap_or(TB2_HARNESS_VERSION_DEFAULT)
                .to_owned(),
            tb2_dataset_version: option_env!("HELIOS_TB2_DATASET_VERSION")
                .unwrap_or(TB2_DATASET_VERSION_DEFAULT)
                .to_owned(),
            seal_harness_commit: option_env!("SEAL_HARNESS_COMMIT")
                .unwrap_or(SEAL_HARNESS_COMMIT_DEFAULT)
                .to_owned(),
            tau_bench_version: option_env!("HELIOS_TAU_BENCH_VERSION")
                .unwrap_or(TAU_BENCH_VERSION_DEFAULT)
                .to_owned(),
            gaia_version: option_env!("HELIOS_GAIA_VERSION")
                .unwrap_or(GAIA_VERSION_DEFAULT)
                .to_owned(),
            rustc_version: option_env!("RUSTC_VERSION").unwrap_or("unknown").to_owned(),
            helios_version: env!("CARGO_PKG_VERSION").to_owned(),
            git_rev: git_rev_or_unknown(),
            captured_at: chrono::Utc::now(),
        }
    }
}

/// Best-effort `git rev-parse HEAD` shell-out. Returns `"unknown"` on any
/// failure (git absent, not a repo, non-zero exit, non-utf8 stdout) so the
/// metadata field is honestly absent rather than misleadingly specific.
fn git_rev_or_unknown() -> String {
    std::process::Command::new("git")
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown".to_owned())
}

impl AlphaShipGateReport {
    /// Map the final [`ShipGateVerdict`] to a structured CI exit code per
    /// D-33. Priority is encoded in the verdict itself — `decide_verdict`
    /// short-circuits in the order primary → perf → chaos → regression →
    /// green, so matching the verdict variant is sufficient.
    ///
    /// | Code | Verdict         | Meaning                                |
    /// |------|-----------------|----------------------------------------|
    /// | 0    | Green           | all gates passed; alpha ships          |
    /// | 10   | BlockedPrimary  | TB-2 < 58 % (BENCH-01)                 |
    /// | 11   | BlockedPerf     | any perf gate failed (BENCH-03)        |
    /// | 12   | BlockedChaos    | any chaos gate failed (BENCH-04)       |
    /// | 20   | Regression      | secondary suite regressed > 5 %        |
    #[must_use]
    pub fn exit_code(&self) -> i32 {
        match self.verdict {
            ShipGateVerdict::Green => 0,
            ShipGateVerdict::BlockedPrimary { .. } => 10,
            ShipGateVerdict::BlockedPerf { .. } => 11,
            ShipGateVerdict::BlockedChaos { .. } => 12,
            ShipGateVerdict::Regression { .. } => 20,
        }
    }

    /// Build a minimal synthetic report carrying a given verdict. Intended
    /// for `exit_code()` / verdict-mapping tests that don't need real
    /// suite + perf + chaos data — every auxiliary field is empty/zeroed.
    /// Not for production rendering.
    #[must_use]
    pub fn synthetic_for_verdict(verdict: ShipGateVerdict) -> Self {
        Self {
            timestamp: "1970-01-01T00:00:00Z".to_owned(),
            helios_git_sha: "synthetic".to_owned(),
            suites: BTreeMap::new(),
            perf_gates: PerfGateResults {
                loop_overhead_p50_ms: 0.0,
                loop_overhead_p99_ms: 0.0,
                recall_p99_ms: 0.0,
                consolidation_freshness_s: 0.0,
                sandbox_cold_start_p95_ms: 0.0,
                stale_benches: Vec::new(),
                missing_benches: Vec::new(),
            },
            chaos_gates: ChaosGateResults {
                watchdog_accuracy_percent: 100.0,
                subagent_isolation_accuracy_percent: 100.0,
                watchdog_skipped: false,
                subagent_skipped: false,
                missing_runs: Vec::new(),
            },
            per_gate_result: BTreeMap::new(),
            verdict,
            metadata: Some(ScorecardMetadata::capture()),
        }
    }
}

// ─── Verdict + per-gate-map assembly ────────────────────────────────────

/// Build the canonical `per_gate_result` map consumed by [`decide_verdict`]
/// and [`AlphaShipGateReport::render_markdown`].
///
/// Entries populated:
///
/// | Key                                         | Source                                |
/// |---------------------------------------------|---------------------------------------|
/// | `primary.tb2_pass_rate`                     | `suites["tb2"].aggregate.pass_rate`   |
/// | `secondary.swe_pro_pass_rate`               | `suites["swe-pro"].aggregate.pass_rate` (reporting-only) |
/// | `perf.loop_overhead_p50_ms`                 | `perf.loop_overhead_p50_ms`           |
/// | `perf.loop_overhead_p99_ms`                 | `perf.loop_overhead_p99_ms`           |
/// | `perf.recall_p99_ms`                        | `perf.recall_p99_ms`                  |
/// | `perf.consolidation_freshness_s`            | `perf.consolidation_freshness_s`      |
/// | `perf.sandbox_cold_start_p95_ms`            | `perf.sandbox_cold_start_p95_ms`      |
/// | `chaos.watchdog_accuracy_percent`           | `chaos.watchdog_accuracy_percent`     |
/// | `chaos.subagent_isolation_accuracy_percent` | `chaos.subagent_isolation_accuracy_percent` |
///
/// NaN perf values are treated as `passed: false` with `notes = Some("missing
/// or stale bench output")`. Skipped chaos gates (`*_skipped = true`) are
/// treated as `passed: true` with `notes = Some("skipped on <platform>")`.
#[must_use]
pub fn build_per_gate_map(
    suites: &BTreeMap<String, Scorecard>,
    perf: &PerfGateResults,
    chaos: &ChaosGateResults,
) -> BTreeMap<String, GateResult> {
    let mut out = BTreeMap::new();

    // primary.tb2_pass_rate
    let primary_target = format!("≥ {TB2_PRIMARY_MIN_PERCENT:.1}%");
    let (primary_actual, primary_passed, primary_notes) = match suites.get("tb2") {
        Some(sc) => {
            let pct = sc.aggregate.pass_rate * 100.0;
            (format!("{pct:.1}%"), pct >= TB2_PRIMARY_MIN_PERCENT, None)
        },
        None => (
            "missing".to_owned(),
            false,
            Some("tb2 suite did not run".to_owned()),
        ),
    };
    out.insert(
        "primary.tb2_pass_rate".to_owned(),
        GateResult {
            name: "primary.tb2_pass_rate".to_owned(),
            target: primary_target,
            actual: primary_actual,
            passed: primary_passed,
            notes: primary_notes,
        },
    );

    // secondary.swe_pro_pass_rate — reporting-only, non-blocking per D-26.
    let secondary_target = format!("≥ {SWE_PRO_SECONDARY_MIN_PERCENT:.1}% (reporting-only)");
    let (secondary_actual, secondary_passed, secondary_notes) = match suites.get("swe-pro") {
        Some(sc) => {
            let pct = sc.aggregate.pass_rate * 100.0;
            let passed = pct >= SWE_PRO_SECONDARY_MIN_PERCENT;
            let notes = if passed {
                None
            } else {
                Some("secondary: reporting-only per D-26 (does not block)".to_owned())
            };
            (format!("{pct:.1}%"), passed, notes)
        },
        None => (
            "missing".to_owned(),
            false,
            Some("swe-pro suite did not run (secondary: reporting-only)".to_owned()),
        ),
    };
    out.insert(
        "secondary.swe_pro_pass_rate".to_owned(),
        GateResult {
            name: "secondary.swe_pro_pass_rate".to_owned(),
            target: secondary_target,
            actual: secondary_actual,
            passed: secondary_passed,
            notes: secondary_notes,
        },
    );

    // Perf gates (order from D-08).
    insert_perf_max(
        &mut out,
        "perf.loop_overhead_p50_ms",
        perf.loop_overhead_p50_ms,
        LOOP_OVERHEAD_P50_MAX_MS,
        "ms",
        &perf.stale_benches,
        &perf.missing_benches,
        "helios-engine/loop_overhead",
    );
    insert_perf_max(
        &mut out,
        "perf.loop_overhead_p99_ms",
        perf.loop_overhead_p99_ms,
        LOOP_OVERHEAD_P99_MAX_MS,
        "ms",
        &perf.stale_benches,
        &perf.missing_benches,
        "helios-engine/loop_overhead",
    );
    insert_perf_max(
        &mut out,
        "perf.recall_p99_ms",
        perf.recall_p99_ms,
        RECALL_P99_MAX_MS,
        "ms",
        &perf.stale_benches,
        &perf.missing_benches,
        "helios-memory/recall_latency",
    );
    insert_perf_max(
        &mut out,
        "perf.consolidation_freshness_s",
        perf.consolidation_freshness_s,
        CONSOLIDATION_FRESHNESS_MAX_S,
        "s",
        &perf.stale_benches,
        &perf.missing_benches,
        "helios-memory/consolidation_freshness",
    );
    insert_perf_max(
        &mut out,
        "perf.sandbox_cold_start_p95_ms",
        perf.sandbox_cold_start_p95_ms,
        SANDBOX_COLD_START_P95_MAX_MS,
        "ms",
        &perf.stale_benches,
        &perf.missing_benches,
        "helios-sandbox/cold_start",
    );

    // Chaos gates.
    insert_chaos_min(
        &mut out,
        "chaos.watchdog_accuracy_percent",
        chaos.watchdog_accuracy_percent,
        WATCHDOG_CHAOS_MIN_PERCENT,
        chaos.watchdog_skipped,
        chaos.missing_runs.iter().any(|n| n == "stream_watchdog"),
    );
    insert_chaos_min(
        &mut out,
        "chaos.subagent_isolation_accuracy_percent",
        chaos.subagent_isolation_accuracy_percent,
        SUBAGENT_ISOLATION_MIN_PERCENT,
        chaos.subagent_skipped,
        chaos.missing_runs.iter().any(|n| n == "subagent_oom"),
    );

    out
}

/// "≤ threshold" perf gate with NaN → fail-with-note semantics.
#[allow(clippy::too_many_arguments)]
fn insert_perf_max(
    out: &mut BTreeMap<String, GateResult>,
    key: &str,
    value: f64,
    threshold: f64,
    unit: &str,
    stale: &[String],
    missing: &[String],
    bench_name: &str,
) {
    let target = format!("≤ {threshold:.1} {unit}");
    let (actual, passed, notes) = if value.is_nan() {
        let is_missing = missing.iter().any(|n| n == bench_name);
        let is_stale = stale.iter().any(|n| n == bench_name);
        let note = if is_missing {
            "missing bench output"
        } else if is_stale {
            "stale bench output (> 24 h)"
        } else {
            "missing or stale bench output"
        };
        ("NaN".to_owned(), false, Some(note.to_owned()))
    } else {
        let stale_note = stale
            .iter()
            .any(|n| n == bench_name)
            .then(|| "stale bench output (> 24 h)".to_owned());
        (format!("{value:.2} {unit}"), value <= threshold, stale_note)
    };
    out.insert(
        key.to_owned(),
        GateResult {
            name: key.to_owned(),
            target,
            actual,
            passed,
            notes,
        },
    );
}

/// "≥ threshold" chaos gate with skipped / missing handling.
fn insert_chaos_min(
    out: &mut BTreeMap<String, GateResult>,
    key: &str,
    value: f64,
    threshold: f64,
    skipped: bool,
    missing: bool,
) {
    let target = format!("≥ {threshold:.1}%");
    let (actual, passed, notes) = if missing {
        (
            "missing".to_owned(),
            false,
            Some("no chaos run report found in horizon".to_owned()),
        )
    } else if skipped {
        (
            format!("{value:.1}% (skipped)"),
            true,
            Some(format!("skipped on {}", std::env::consts::OS)),
        )
    } else if value.is_nan() {
        (
            "NaN".to_owned(),
            false,
            Some("missing or stale chaos output".to_owned()),
        )
    } else {
        (format!("{value:.1}%"), value >= threshold, None)
    };
    out.insert(
        key.to_owned(),
        GateResult {
            name: key.to_owned(),
            target,
            actual,
            passed,
            notes,
        },
    );
}

/// Decide the final [`ShipGateVerdict`] per D-26 priority.
///
/// Priority order (short-circuit on first hit):
/// 1. Primary: TB-2 ≥ 58 % (missing tb2 suite counts as fail).
/// 2. Perf: any `perf.*` gate with `passed == false`.
/// 3. Chaos: any `chaos.*` gate with `passed == false`.
/// 4. Otherwise → [`ShipGateVerdict::Green`].
///
/// The [`ShipGateVerdict::Regression`] variant is plumbed for Phase 9+ and
/// is never returned here.
#[must_use]
pub fn decide_verdict(
    suites: &BTreeMap<String, Scorecard>,
    _perf: &PerfGateResults,
    _chaos: &ChaosGateResults,
    per_gate: &BTreeMap<String, GateResult>,
) -> ShipGateVerdict {
    // 1. Primary — check via per_gate_result so the caller's computed
    //    actual string surfaces in the verdict unchanged.
    match suites.get("tb2") {
        Some(sc) => {
            let pct = sc.aggregate.pass_rate * 100.0;
            if pct < TB2_PRIMARY_MIN_PERCENT {
                return ShipGateVerdict::BlockedPrimary {
                    gate: "BENCH-01".to_owned(),
                    actual: format!("{pct:.1}%"),
                };
            }
        },
        None => {
            return ShipGateVerdict::BlockedPrimary {
                gate: "BENCH-01".to_owned(),
                actual: "missing (tb2 suite did not run)".to_owned(),
            };
        },
    }

    // 2. Perf.
    let failed_perf: Vec<String> = per_gate
        .iter()
        .filter(|(name, gr)| name.starts_with("perf.") && !gr.passed)
        .map(|(name, _)| name.clone())
        .collect();
    if !failed_perf.is_empty() {
        return ShipGateVerdict::BlockedPerf { gates: failed_perf };
    }

    // 3. Chaos.
    let failed_chaos: Vec<String> = per_gate
        .iter()
        .filter(|(name, gr)| name.starts_with("chaos.") && !gr.passed)
        .map(|(name, _)| name.clone())
        .collect();
    if !failed_chaos.is_empty() {
        return ShipGateVerdict::BlockedChaos {
            gates: failed_chaos,
        };
    }

    ShipGateVerdict::Green
}

// ─── Markdown renderer (D-25 / D-27) ────────────────────────────────────

/// Fixed suite render order per D-25.
const SUITE_ORDER: &[&str] = &["tb2", "swe-pro", "tau-retail", "tau-airline", "gaia-l1"];

/// Fixed perf-gate render order per D-25 / D-08.
const PERF_ORDER: &[&str] = &[
    "perf.loop_overhead_p50_ms",
    "perf.loop_overhead_p99_ms",
    "perf.recall_p99_ms",
    "perf.consolidation_freshness_s",
    "perf.sandbox_cold_start_p95_ms",
];

/// Fixed chaos-gate render order per D-25.
const CHAOS_ORDER: &[&str] = &[
    "chaos.watchdog_accuracy_percent",
    "chaos.subagent_isolation_accuracy_percent",
];

impl AlphaShipGateReport {
    /// Render the ship-gate scorecard as a single Markdown document per
    /// D-27 section order:
    ///
    /// 1. Title (`# Helios v0.1.0-alpha Ship-Gate Scorecard`)
    /// 2. `## Summary / Verdict`
    /// 3. `## Benchmark Suites` (tb2 first, then swe-pro, tau-retail, tau-airline, gaia-l1)
    /// 4. `## Performance Gates`
    /// 5. `## Chaos Gates`
    /// 6. `## Reproducibility`
    ///
    /// Section order is pinned by `insta` snapshot in
    /// `crates/helios-eval/tests/aggregator_snapshot.rs`.
    #[must_use]
    pub fn render_markdown(&self) -> String {
        let mut out = String::new();

        // 1. Title
        let _ = writeln!(out, "# Helios v0.1.0-alpha Ship-Gate Scorecard");
        let _ = writeln!(out);

        // 2. Summary / Verdict
        let _ = writeln!(out, "## Summary / Verdict");
        let _ = writeln!(out);
        let banner = match &self.verdict {
            ShipGateVerdict::Green => "**GREEN** — all gates passed".to_owned(),
            ShipGateVerdict::BlockedPrimary { gate, actual } => {
                format!("**BLOCKED-primary** — {gate} actual {actual}")
            },
            ShipGateVerdict::BlockedPerf { gates } => {
                format!("**BLOCKED-perf** — failing: {}", gates.join(", "))
            },
            ShipGateVerdict::BlockedChaos { gates } => {
                format!("**BLOCKED-chaos** — failing: {}", gates.join(", "))
            },
            ShipGateVerdict::Regression { gates } => {
                format!("**REGRESSION** — regressed: {}", gates.join(", "))
            },
        };
        let _ = writeln!(out, "{banner}");
        let _ = writeln!(out);
        let _ = writeln!(out, "- timestamp: {}", self.timestamp);
        let _ = writeln!(out, "- helios_git_sha: {}", self.helios_git_sha);
        let _ = writeln!(out);

        // 3. Benchmark Suites
        let _ = writeln!(out, "## Benchmark Suites");
        let _ = writeln!(out);
        let _ = writeln!(
            out,
            "| suite | pass_rate | total | passed | cost_usd | notes |"
        );
        let _ = writeln!(out, "|---|---|---|---|---|---|");
        for sid in SUITE_ORDER {
            if let Some(sc) = self.suites.get(*sid) {
                let cost = sc
                    .aggregate
                    .cost
                    .usd_total
                    .map_or_else(|| "unknown".to_owned(), |v| format!("${v:.4}"));
                // Pull suite-level notes: if any per_task row has a note via
                // contamination reason "suite failed: ..." surface it.
                let note = suite_note_from_scorecard(sc).unwrap_or_default();
                let _ = writeln!(
                    out,
                    "| {} | {:.3} | {} | {} | {} | {} |",
                    sid,
                    sc.aggregate.pass_rate,
                    sc.aggregate.total,
                    sc.aggregate.passed,
                    cost,
                    note,
                );
            }
        }
        let _ = writeln!(out);

        // 4. Performance Gates
        let _ = writeln!(out, "## Performance Gates");
        let _ = writeln!(out);
        let _ = writeln!(out, "| gate | target | actual | status | notes |");
        let _ = writeln!(out, "|---|---|---|---|---|");
        for key in PERF_ORDER {
            if let Some(gr) = self.per_gate_result.get(*key) {
                let _ = writeln!(
                    out,
                    "| {} | {} | {} | {} | {} |",
                    gr.name,
                    gr.target,
                    gr.actual,
                    status_glyph(gr),
                    gr.notes.clone().unwrap_or_default(),
                );
            }
        }
        let _ = writeln!(out);

        // 5. Chaos Gates
        let _ = writeln!(out, "## Chaos Gates");
        let _ = writeln!(out);
        let _ = writeln!(out, "| gate | target | actual | status | notes |");
        let _ = writeln!(out, "|---|---|---|---|---|");
        for key in CHAOS_ORDER {
            if let Some(gr) = self.per_gate_result.get(*key) {
                let _ = writeln!(
                    out,
                    "| {} | {} | {} | {} | {} |",
                    gr.name,
                    gr.target,
                    gr.actual,
                    status_glyph(gr),
                    gr.notes.clone().unwrap_or_default(),
                );
            }
        }
        let _ = writeln!(out);

        // 6. Reproducibility + D-34 metadata pinning.
        let _ = writeln!(out, "## Reproducibility");
        let _ = writeln!(out);
        if let Some(m) = &self.metadata {
            let _ = writeln!(out, "- tb2_harness_version: {}", m.tb2_harness_version);
            let _ = writeln!(out, "- tb2_dataset_version: {}", m.tb2_dataset_version);
            let _ = writeln!(out, "- seal_harness_commit: {}", m.seal_harness_commit);
            let _ = writeln!(out, "- tau_bench_version: {}", m.tau_bench_version);
            let _ = writeln!(out, "- gaia_version: {}", m.gaia_version);
            let _ = writeln!(out, "- rustc_version: {}", m.rustc_version);
            let _ = writeln!(out, "- helios_version: {}", m.helios_version);
            let _ = writeln!(out, "- git_rev: {}", m.git_rev);
            let _ = writeln!(out, "- captured_at: {}", m.captured_at.to_rfc3339());
        }
        // Prefer tb2's reproducibility for canonical model + seed info.
        if let Some(sc) = self.suites.get("tb2") {
            let _ = writeln!(out, "- seed: {}", sc.reproducibility.rng_seed);
            let _ = writeln!(out, "- model: {:?}", sc.reproducibility.model);
            let _ = writeln!(
                out,
                "- lunaris_fingerprint: {}",
                sc.reproducibility.lunaris_fingerprint
            );
            if let Some(ref sha) = sc.reproducibility.tb2_harness_sha {
                let _ = writeln!(out, "- tb2_harness_sha: {sha}");
            }
            if let Some(ref v) = sc.reproducibility.tb2_dataset_version {
                let _ = writeln!(out, "- tb2_dataset_version: {v}");
            }
        }
        let _ = writeln!(out, "- helios_git_sha: {}", self.helios_git_sha);

        out
    }
}

/// Status glyph for a GateResult: ✓ pass, ✗ fail, ⊘ skipped-is-pass with note.
fn status_glyph(gr: &GateResult) -> &'static str {
    if gr.passed {
        // Skipped chaos gate carries a note containing "skipped".
        if gr.notes.as_deref().is_some_and(|n| n.contains("skipped")) {
            "⊘"
        } else {
            "✓"
        }
    } else {
        "✗"
    }
}

/// Surface a suite-level note when the scorecard was produced by a failed
/// suite run (D-28 partial-scorecard path). Convention: the orchestrator
/// writes a single `TaskScore { task_id: "<suite>:failed", ... }` row whose
/// `contamination.reason` starts with `"suite failed:"`. If no such row is
/// present, returns `None`.
fn suite_note_from_scorecard(sc: &Scorecard) -> Option<String> {
    sc.per_task
        .iter()
        .find(|t| t.contamination.reason.starts_with("suite failed"))
        .map(|t| t.contamination.reason.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scorecard::{AggregateScore, CostBreakdown};
    use crate::{Contamination, Reproducibility};
    use helios_core::model::{ModelSpec, Provider};

    fn spec() -> ModelSpec {
        ModelSpec::Single {
            provider: Provider::Anthropic,
            name: "claude-opus-4-7".into(),
            version: None,
        }
    }

    fn scorecard(suite: &str, pr: f64) -> Scorecard {
        Scorecard {
            suite: suite.to_owned(),
            reproducibility: Reproducibility::new_for_test(42, spec()),
            aggregate: AggregateScore {
                total: 100,
                passed: (pr * 100.0) as u32,
                pass_rate: pr,
                cost: CostBreakdown::zero(),
            },
            per_task: Vec::new(),
        }
    }

    #[test]
    fn consts_match_ship_gate_spec() {
        assert!((TB2_PRIMARY_MIN_PERCENT - 58.0).abs() < f64::EPSILON);
        assert!((LOOP_OVERHEAD_P50_MAX_MS - 15.0).abs() < f64::EPSILON);
        assert!((RECALL_P99_MAX_MS - 200.0).abs() < f64::EPSILON);
        assert!((CONSOLIDATION_FRESHNESS_MAX_S - 60.0).abs() < f64::EPSILON);
        assert!((SANDBOX_COLD_START_P95_MAX_MS - 100.0).abs() < f64::EPSILON);
    }

    #[test]
    fn build_per_gate_map_populates_all_nine_keys() {
        let mut suites = BTreeMap::new();
        suites.insert("tb2".into(), scorecard("tb2", 0.62));
        suites.insert("swe-pro".into(), scorecard("swe-pro", 0.48));
        let perf = PerfGateResults {
            loop_overhead_p50_ms: 8.0,
            loop_overhead_p99_ms: 30.0,
            recall_p99_ms: 150.0,
            consolidation_freshness_s: 40.0,
            sandbox_cold_start_p95_ms: 80.0,
            stale_benches: Vec::new(),
            missing_benches: Vec::new(),
        };
        let chaos = ChaosGateResults {
            watchdog_accuracy_percent: 100.0,
            subagent_isolation_accuracy_percent: 100.0,
            watchdog_skipped: false,
            subagent_skipped: false,
            missing_runs: Vec::new(),
        };
        let m = build_per_gate_map(&suites, &perf, &chaos);
        assert_eq!(m.len(), 9, "expected 9 gates, got {}", m.len());
        assert!(m.contains_key("primary.tb2_pass_rate"));
        assert!(m.contains_key("secondary.swe_pro_pass_rate"));
        for k in PERF_ORDER {
            assert!(m.contains_key(*k), "missing {k}");
        }
        for k in CHAOS_ORDER {
            assert!(m.contains_key(*k), "missing {k}");
        }
    }

    #[test]
    fn suite_note_from_scorecard_detects_failed_marker() {
        use helios_core::id::{HlcStamp, SessionId};
        let mut sc = scorecard("swe-pro", 0.0);
        sc.per_task.push(crate::TaskScore {
            task_id: "swe-pro:failed".into(),
            sid: SessionId::new(),
            start_hlc: HlcStamp::ZERO,
            end_hlc: HlcStamp::ZERO,
            passed: false,
            cost: CostBreakdown::zero(),
            contamination: Contamination {
                risk: crate::Risk::Low,
                reason: "suite failed: simulated error".into(),
            },
            tb2_image_digest: None,
        });
        let note = suite_note_from_scorecard(&sc).expect("marker should surface");
        assert!(note.contains("suite failed"));
    }
}
