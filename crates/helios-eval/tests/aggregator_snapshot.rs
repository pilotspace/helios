//! Insta snapshot of `AlphaShipGateReport::render_markdown` (Plan 08-5-04
//! Task 2 — pins the D-27 section order + table layout).
//!
//! The `green_scorecard` fixture builds a synthetic report with:
//!   - TB-2 pass_rate = 0.62 (62 %) → Green verdict
//!   - SWE-Pro pass_rate = 0.48 (just above 45 % secondary threshold)
//!   - τ-Retail, τ-Airline, GAIA-L1 filled for section-order verification
//!   - All perf numbers within thresholds
//!   - Both chaos gates at 100 %
//!
//! The snapshot lives at `tests/snapshots/aggregator_snapshot__green_scorecard.snap`;
//! layout drift in `render_markdown` will fail CI loudly.

use std::collections::BTreeMap;

use helios_core::model::{ModelSpec, Provider};
use helios_eval::aggregator::{AlphaShipGateReport, build_per_gate_map, decide_verdict};
use helios_eval::scorecard::{AggregateScore, CostBreakdown, Scorecard};
use helios_eval::{ChaosGateResults, PerfGateResults, Reproducibility};

fn spec() -> ModelSpec {
    ModelSpec::Single {
        provider: Provider::Anthropic,
        name: "claude-opus-4-7".into(),
        version: None,
    }
}

fn sc(suite: &str, pr: f64, total: u32) -> Scorecard {
    Scorecard {
        suite: suite.to_owned(),
        reproducibility: Reproducibility::new_for_test(1729, spec()),
        aggregate: AggregateScore {
            total,
            passed: (pr * f64::from(total)) as u32,
            pass_rate: pr,
            cost: CostBreakdown::zero(),
        },
        per_task: Vec::new(),
    }
}

fn green_report() -> AlphaShipGateReport {
    let mut suites = BTreeMap::new();
    suites.insert("tb2".into(), sc("tb2", 0.62, 89));
    suites.insert("swe-pro".into(), sc("swe-pro", 0.48, 100));
    suites.insert("tau-retail".into(), sc("tau-retail", 0.55, 20));
    suites.insert("tau-airline".into(), sc("tau-airline", 0.55, 20));
    suites.insert("gaia-l1".into(), sc("gaia-l1", 0.70, 20));

    let perf = PerfGateResults {
        loop_overhead_p50_ms: 8.00,
        loop_overhead_p99_ms: 30.00,
        recall_p99_ms: 150.00,
        consolidation_freshness_s: 40.00,
        sandbox_cold_start_p95_ms: 80.00,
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
    let per_gate_result = build_per_gate_map(&suites, &perf, &chaos);
    let verdict = decide_verdict(&suites, &perf, &chaos, &per_gate_result);

    AlphaShipGateReport {
        timestamp: "2026-04-23T12:00:00Z".to_owned(),
        helios_git_sha: "deadbeef".to_owned(),
        suites,
        perf_gates: perf,
        chaos_gates: chaos,
        per_gate_result,
        verdict,
        // `metadata: None` so the insta-snapshot stays stable — the
        // D-34 metadata block only renders when `Some(_)` (Phase 9-06).
        metadata: None,
    }
}

#[test]
fn green_scorecard() {
    let report = green_report();
    let md = report.render_markdown();
    insta::assert_snapshot!(md);
}

/// Pin the fixed suite order: tb2 before swe-pro in the rendered output.
#[test]
fn benchmark_suites_table_orders_tb2_before_swe_pro() {
    let md = green_report().render_markdown();
    let tb2_pos = md.find("| tb2 |").expect("tb2 row present");
    let swe_pos = md.find("| swe-pro |").expect("swe-pro row present");
    assert!(tb2_pos < swe_pos, "tb2 must appear before swe-pro in MD");
}

/// Pin the fixed section order.
#[test]
fn sections_emitted_in_d27_order() {
    let md = green_report().render_markdown();
    let indices = [
        md.find("# Helios v0.1.0-alpha Ship-Gate Scorecard")
            .expect("title"),
        md.find("## Summary / Verdict").expect("summary"),
        md.find("## Benchmark Suites").expect("suites"),
        md.find("## Performance Gates").expect("perf"),
        md.find("## Chaos Gates").expect("chaos"),
        md.find("## Reproducibility").expect("repro"),
    ];
    for w in indices.windows(2) {
        assert!(
            w[0] < w[1],
            "section order violated: {} must precede {}",
            w[0],
            w[1]
        );
    }
}
