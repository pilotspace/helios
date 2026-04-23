//! Plan 08-5-02 Task 3 — HELIOS_TB2_INTEGRATION gated end-to-end smoke.
//!
//! Compiles in every `cargo test` run so the orchestration surface stays
//! on the CI surface, but only RUNS when `HELIOS_TB2_INTEGRATION=1` is set
//! (D-17). Outside that env the test short-circuits with a SKIP message so
//! unrelated contributors don't need the `tb` CLI + local Docker on PATH.
//!
//! When gated on, the test asserts:
//! - `Scorecard.aggregate.total == 3` (subset=3 end-to-end)
//! - `Scorecard.reproducibility.tb2_harness_sha.is_some()` (D-15)
//! - `Scorecard.reproducibility.tb2_dataset_version.is_some()` (D-15)
//! - Every per_task row carries `tb2_image_digest.is_some()` (D-15)

use std::path::PathBuf;

use helios_core::id::{HlcStamp, SessionId};
use helios_core::model::{ModelSpec, Provider};
use helios_eval::Reproducibility;
use helios_eval::scorecard::{AggregateScore, CostBreakdown, Scorecard};
use helios_eval::suite::tb2::{Tb2Flags, TerminalBenchTwo};
use helios_eval::task::TaskScore;
use helios_eval::{Contamination, Risk};

fn gated() -> bool {
    std::env::var("HELIOS_TB2_INTEGRATION").ok().as_deref() == Some("1")
}

/// Best-effort read of `tb --version` stdout. Mirrors the helios-cli
/// dispatcher so the smoke test exercises the same capture flow.
fn capture_tb_harness_sha() -> Option<String> {
    let out = std::process::Command::new("tb")
        .arg("--version")
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

/// Best-effort read of `pip show terminal-bench` Version: line.
fn capture_tb_dataset_version() -> Option<String> {
    let out = std::process::Command::new("pip")
        .args(["show", "terminal-bench"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("Version:") {
            return Some(rest.trim().to_owned());
        }
    }
    None
}

fn fixtures_run_sample() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tb2/results/run-sample")
}

#[tokio::test]
async fn tb2_smoke_subset_three() {
    if !gated() {
        eprintln!(
            "SKIP tb2_smoke_subset_three: HELIOS_TB2_INTEGRATION!=1 (needs `tb` CLI + Docker)"
        );
        return;
    }

    // End-to-end: build the same Tb2Flags the CLI dispatcher would, spawn
    // `tb run` via TerminalBenchTwo, parse the results dir. Failure here is
    // a real regression — the integration runner is expected to have `tb`
    // + Docker available.
    let suite = TerminalBenchTwo::new();
    let tmp = tempfile::tempdir().expect("tempdir");
    let flags = Tb2Flags {
        subset: Some(3),
        results_dir: Some(tmp.path().to_path_buf()),
        planner_executor: Some(("opus-4.7".to_owned(), "haiku-4.5".to_owned())),
        single_model: None,
        forbidden: Vec::new(),
    };
    let status = suite
        .run_subprocess(&flags)
        .await
        .expect("tb run must spawn when HELIOS_TB2_INTEGRATION=1");
    assert!(status.success(), "tb run must exit 0, got {status}");

    let task_results = suite
        .parse_results(tmp.path())
        .expect("parse_results must succeed on real tb run output");
    let scorecard = build_scorecard_from_results(&task_results);

    assert_eq!(scorecard.aggregate.total, 3);
    assert!(scorecard.reproducibility.tb2_harness_sha.is_some());
    assert!(scorecard.reproducibility.tb2_dataset_version.is_some());
    for row in &scorecard.per_task {
        assert!(
            row.tb2_image_digest.is_some(),
            "row {} must carry tb2_image_digest",
            row.task_id
        );
    }
}

/// Compile-only smoke that exercises the same Scorecard assembly path
/// against the checked-in fixture `result.json` bundle. Runs unconditionally
/// so CI catches struct-shape regressions even when the env gate is unset.
#[test]
fn tb2_scorecard_fixture_assembly_compiles() {
    let suite = TerminalBenchTwo::new();
    let parsed = suite
        .parse_results(&fixtures_run_sample())
        .expect("fixture parse");
    let sc = build_scorecard_from_results(&parsed);
    // Happy-path fixture has 2 passed + 1 failed (task-b failed), per
    // tb2_parser_fixture::test_tb2_parse_results_happy_path.
    assert_eq!(sc.aggregate.total, 3);
    assert_eq!(sc.aggregate.passed, 2);
    // Fixture scorecard has no harness SHA (not running `tb --version`
    // here); the env-gated variant above asserts Some(...) under a real
    // runner.
}

/// Mirror the CLI dispatcher's scorecard assembly so the smoke test
/// verifies the exact production flow. Kept in-crate to avoid coupling the
/// integration test to `helios-cli`'s private helpers.
fn build_scorecard_from_results(
    task_results: &[helios_eval::suite::tb2::Tb2TaskResult],
) -> Scorecard {
    let contamination = Contamination {
        risk: Risk::Low,
        reason: "TB-2 dataset post-dates major model cutoffs".to_owned(),
    };
    let mut per_task = Vec::with_capacity(task_results.len());
    let mut passed: u32 = 0;
    for r in task_results {
        if r.passed {
            passed = passed.saturating_add(1);
        }
        per_task.push(TaskScore {
            task_id: r.task_id.clone(),
            sid: SessionId::new(),
            start_hlc: HlcStamp::ZERO,
            end_hlc: HlcStamp::ZERO,
            passed: r.passed,
            cost: CostBreakdown::zero(),
            contamination: contamination.clone(),
            tb2_image_digest: r.image_digest.clone(),
        });
    }
    let total = u32::try_from(task_results.len()).unwrap_or(u32::MAX);
    let pass_rate = if total == 0 {
        0.0
    } else {
        f64::from(passed) / f64::from(total)
    };
    let spec = ModelSpec::Single {
        provider: Provider::Anthropic,
        name: "tb2-shim".to_owned(),
        version: None,
    };
    // Under HELIOS_TB2_INTEGRATION=1 a real run captures these from
    // `tb --version` / `pip show terminal-bench` — exactly the production
    // flow in helios-cli/src/cli/eval.rs::run_tb2. The unit variant leaves
    // them None.
    let mut repro = Reproducibility::capture(Some(42), spec);
    if std::env::var("HELIOS_TB2_INTEGRATION").ok().as_deref() == Some("1") {
        repro.tb2_harness_sha = capture_tb_harness_sha();
        repro.tb2_dataset_version = capture_tb_dataset_version();
    }
    Scorecard {
        suite: "tb2".to_owned(),
        reproducibility: repro,
        aggregate: AggregateScore {
            total,
            passed,
            pass_rate,
            cost: CostBreakdown::zero(),
        },
        per_task,
    }
}
