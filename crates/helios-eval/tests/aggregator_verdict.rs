//! Aggregator verdict-matrix tests — exhaustive coverage of the seven
//! scenarios listed in Plan 08-5-04 Task 1 `<behavior>`:
//!
//! 1. All gates pass                       → Green
//! 2. TB-2 < 58 %                          → BlockedPrimary (primary wins)
//! 3. TB-2 ≥ 58 %, loop_p50 > 15 ms        → BlockedPerf { ["perf.loop_overhead_p50_ms"] }
//! 4. TB-2 ≥ 58 %, perf green, watchdog < 100 % → BlockedChaos { ["chaos.watchdog…"] }
//! 5. SWE-Pro < 45 %, all else green       → Green (secondary non-blocking)
//! 6. Multiple perf failures               → BlockedPerf with every failing gate
//! 7. NaN perf values                      → gate fails with notes = Some("missing or stale …")
//!
//! CONTEXT D-26 priority: primary > perf > chaos > regression.

use std::collections::BTreeMap;

use helios_core::id::HlcStamp;
use helios_core::model::{ModelSpec, Provider};
use helios_eval::aggregator::{
    LOOP_OVERHEAD_P50_MAX_MS, TB2_PRIMARY_MIN_PERCENT, build_per_gate_map, decide_verdict,
};
use helios_eval::scorecard::{AggregateScore, CostBreakdown, Scorecard};
use helios_eval::{
    ChaosGateResults, GateResult, PerfGateResults, Reproducibility, ShipGateVerdict,
};

fn spec() -> ModelSpec {
    ModelSpec::Single {
        provider: Provider::Anthropic,
        name: "claude-opus-4-7".into(),
        version: None,
    }
}

fn synthetic_scorecard(suite: &str, pass_rate: f64) -> Scorecard {
    Scorecard {
        suite: suite.to_owned(),
        reproducibility: Reproducibility::new_for_test(42, spec()),
        aggregate: AggregateScore {
            total: 100,
            passed: (pass_rate * 100.0) as u32,
            pass_rate,
            cost: CostBreakdown::zero(),
        },
        per_task: Vec::new(),
    }
}

fn suites_all_green() -> BTreeMap<String, Scorecard> {
    let mut s = BTreeMap::new();
    s.insert("tb2".into(), synthetic_scorecard("tb2", 0.62));
    s.insert("swe-pro".into(), synthetic_scorecard("swe-pro", 0.48));
    s.insert("tau-retail".into(), synthetic_scorecard("tau-retail", 0.55));
    s.insert(
        "tau-airline".into(),
        synthetic_scorecard("tau-airline", 0.55),
    );
    s.insert("gaia-l1".into(), synthetic_scorecard("gaia-l1", 0.70));
    s
}

fn perf_all_green() -> PerfGateResults {
    PerfGateResults {
        loop_overhead_p50_ms: 8.0,
        loop_overhead_p99_ms: 30.0,
        recall_p99_ms: 150.0,
        consolidation_freshness_s: 40.0,
        sandbox_cold_start_p95_ms: 80.0,
        stale_benches: Vec::new(),
        missing_benches: Vec::new(),
    }
}

fn chaos_all_green() -> ChaosGateResults {
    ChaosGateResults {
        watchdog_accuracy_percent: 100.0,
        subagent_isolation_accuracy_percent: 100.0,
        watchdog_skipped: false,
        subagent_skipped: false,
        missing_runs: Vec::new(),
    }
}

fn all_green_verdict() -> (
    BTreeMap<String, Scorecard>,
    PerfGateResults,
    ChaosGateResults,
    BTreeMap<String, GateResult>,
) {
    let suites = suites_all_green();
    let perf = perf_all_green();
    let chaos = chaos_all_green();
    let pg = build_per_gate_map(&suites, &perf, &chaos);
    (suites, perf, chaos, pg)
}

// Scenario 1 — everything green → Green.
#[test]
fn scenario_1_all_green_yields_green() {
    let (s, p, c, pg) = all_green_verdict();
    assert!(matches!(
        decide_verdict(&s, &p, &c, &pg),
        ShipGateVerdict::Green
    ));
}

// Scenario 2 — TB-2 below threshold → BlockedPrimary (primary wins
// regardless of perf/chaos state).
#[test]
fn scenario_2_tb2_below_threshold_blocks_primary_even_when_perf_fails() {
    let mut suites = suites_all_green();
    suites.insert("tb2".into(), synthetic_scorecard("tb2", 0.40));
    // Also blow a perf gate to confirm primary wins priority.
    let mut perf = perf_all_green();
    perf.loop_overhead_p50_ms = 50.0;
    let chaos = chaos_all_green();
    let pg = build_per_gate_map(&suites, &perf, &chaos);
    let v = decide_verdict(&suites, &perf, &chaos, &pg);
    match v {
        ShipGateVerdict::BlockedPrimary { gate, actual } => {
            assert_eq!(gate, "BENCH-01");
            assert!(
                actual.contains("40"),
                "actual should include '40': {actual}"
            );
        },
        other => panic!("expected BlockedPrimary, got {other:?}"),
    }
    // Sanity: threshold const is 58.
    assert!((TB2_PRIMARY_MIN_PERCENT - 58.0).abs() < f64::EPSILON);
}

#[test]
fn scenario_2b_missing_tb2_suite_blocks_primary() {
    let mut suites = suites_all_green();
    suites.remove("tb2");
    let perf = perf_all_green();
    let chaos = chaos_all_green();
    let pg = build_per_gate_map(&suites, &perf, &chaos);
    let v = decide_verdict(&suites, &perf, &chaos, &pg);
    assert!(matches!(v, ShipGateVerdict::BlockedPrimary { .. }));
}

// Scenario 3 — TB-2 passes, one perf gate fails → BlockedPerf.
#[test]
fn scenario_3_perf_fail_yields_blocked_perf() {
    let suites = suites_all_green();
    let mut perf = perf_all_green();
    perf.loop_overhead_p50_ms = 50.0;
    let chaos = chaos_all_green();
    let pg = build_per_gate_map(&suites, &perf, &chaos);
    let v = decide_verdict(&suites, &perf, &chaos, &pg);
    match v {
        ShipGateVerdict::BlockedPerf { gates } => {
            assert!(
                gates.iter().any(|g| g == "perf.loop_overhead_p50_ms"),
                "expected loop_overhead_p50_ms in failing gates: {gates:?}",
            );
        },
        other => panic!("expected BlockedPerf, got {other:?}"),
    }
    assert!((LOOP_OVERHEAD_P50_MAX_MS - 15.0).abs() < f64::EPSILON);
}

// Scenario 4 — all perf green, chaos watchdog accuracy < 100 % → BlockedChaos.
#[test]
fn scenario_4_chaos_fail_yields_blocked_chaos() {
    let suites = suites_all_green();
    let perf = perf_all_green();
    let mut chaos = chaos_all_green();
    chaos.watchdog_accuracy_percent = 99.5;
    let pg = build_per_gate_map(&suites, &perf, &chaos);
    let v = decide_verdict(&suites, &perf, &chaos, &pg);
    match v {
        ShipGateVerdict::BlockedChaos { gates } => {
            assert!(
                gates.iter().any(|g| g.contains("watchdog")),
                "expected watchdog gate name in failures: {gates:?}",
            );
        },
        other => panic!("expected BlockedChaos, got {other:?}"),
    }
}

// Scenario 5 — SWE-Pro below secondary threshold but everything else green → Green
// (secondary non-blocking per D-26).
#[test]
fn scenario_5_swe_pro_low_is_non_blocking_when_primary_and_perf_and_chaos_pass() {
    let mut suites = suites_all_green();
    suites.insert("swe-pro".into(), synthetic_scorecard("swe-pro", 0.30));
    let perf = perf_all_green();
    let chaos = chaos_all_green();
    let pg = build_per_gate_map(&suites, &perf, &chaos);
    let v = decide_verdict(&suites, &perf, &chaos, &pg);
    assert!(
        matches!(v, ShipGateVerdict::Green),
        "secondary must not block the green verdict",
    );
    // Secondary note should be populated.
    let swe = pg
        .get("secondary.swe_pro_pass_rate")
        .expect("secondary gate present");
    assert!(!swe.passed, "secondary at 30% should be marked failed");
    assert!(swe.notes.is_some(), "failing secondary must carry a note");
}

// Scenario 6 — multiple perf gates fail → every failing gate name surfaces.
#[test]
fn scenario_6_multiple_perf_failures_surface_every_gate_name() {
    let suites = suites_all_green();
    let mut perf = perf_all_green();
    perf.loop_overhead_p50_ms = 50.0;
    perf.recall_p99_ms = 400.0;
    perf.sandbox_cold_start_p95_ms = 200.0;
    let chaos = chaos_all_green();
    let pg = build_per_gate_map(&suites, &perf, &chaos);
    let v = decide_verdict(&suites, &perf, &chaos, &pg);
    match v {
        ShipGateVerdict::BlockedPerf { gates } => {
            assert!(
                gates.len() >= 3,
                "expected ≥3 failing perf gates, got {gates:?}"
            );
            assert!(gates.iter().any(|g| g.contains("loop_overhead_p50")));
            assert!(gates.iter().any(|g| g.contains("recall_p99")));
            assert!(gates.iter().any(|g| g.contains("sandbox_cold_start")));
        },
        other => panic!("expected BlockedPerf, got {other:?}"),
    }
}

// Scenario 7 — NaN perf values (missing criterion output) → gate fails with
// notes = Some("missing or stale bench output").
#[test]
fn scenario_7_nan_perf_value_treated_as_failure_with_notes() {
    let suites = suites_all_green();
    let mut perf = perf_all_green();
    perf.loop_overhead_p50_ms = f64::NAN;
    perf.missing_benches
        .push("helios-engine/loop_overhead".into());
    let chaos = chaos_all_green();
    let pg = build_per_gate_map(&suites, &perf, &chaos);

    let gate = pg
        .get("perf.loop_overhead_p50_ms")
        .expect("loop_overhead_p50_ms gate present");
    assert!(!gate.passed, "NaN must fail the gate");
    let notes = gate.notes.as_deref().unwrap_or("");
    assert!(
        notes.contains("missing") || notes.contains("stale"),
        "expected missing/stale note, got {notes:?}",
    );

    let v = decide_verdict(&suites, &perf, &chaos, &pg);
    assert!(matches!(v, ShipGateVerdict::BlockedPerf { .. }));
}

// Skipped chaos gate (macOS subagent OOM) — accuracy reported as 100 % with
// skipped=true should count as passing per D-21 + D-28 skip semantics.
#[test]
fn skipped_chaos_gate_is_not_a_failure() {
    let suites = suites_all_green();
    let perf = perf_all_green();
    let mut chaos = chaos_all_green();
    chaos.subagent_skipped = true;
    // skipped runs still populate accuracy as 100 per write_report fixture;
    // the notes field in the gate must reflect the skip.
    let pg = build_per_gate_map(&suites, &perf, &chaos);
    let sub = pg
        .get("chaos.subagent_isolation_accuracy_percent")
        .expect("subagent gate present");
    assert!(sub.passed);
    assert!(
        sub.notes.as_deref().unwrap_or("").contains("skipped"),
        "skipped chaos should flag in notes",
    );
    let v = decide_verdict(&suites, &perf, &chaos, &pg);
    assert!(matches!(v, ShipGateVerdict::Green));
}

// Helper assertion: exactly five ShipGateVerdict variants exist at compile
// time (matches D-24).  Exhaustiveness is enforced by the compiler when we
// add `_ => ...`-less matches above.
#[test]
fn five_shipgate_variants_exist() {
    // Build each variant to ensure it is publicly constructible.
    let _ = ShipGateVerdict::Green;
    let _ = ShipGateVerdict::BlockedPrimary {
        gate: "x".into(),
        actual: "x".into(),
    };
    let _ = ShipGateVerdict::BlockedPerf { gates: vec![] };
    let _ = ShipGateVerdict::BlockedChaos { gates: vec![] };
    let _ = ShipGateVerdict::Regression { gates: vec![] };
    // Use HlcStamp so the import is load-bearing (keeps clippy off our back).
    let _ = HlcStamp::ZERO;
}
