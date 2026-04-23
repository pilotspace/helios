//! `helios eval <suite>` subcommand body.
//!
//! Wave-3 (plan 08-02) implementation: routes through
//! [`crate::runner::CliRunnerBuilder::build_eval_context`] to obtain a
//! `MockEvalRunner` + `VerifyTrackerSink`, loads the requested suite's
//! JSONL fixture (from `HELIOS_EVAL_FIXTURES` or the sibling
//! `../helios-eval/tests/fixtures` dir), slices the first `--subset` tasks,
//! runs the suite end-to-end, and emits a JSON scorecard on stdout.
//!
//! Wave-3 runs the mock-NoopMemory path only — live Lunaris / Anthropic
//! assembly lands in Phase 9 (see `08-02-SUMMARY.md §Drifts`).

use std::path::PathBuf;

use helios_core::error::{HeliosError, HeliosResult, ModelError};
use helios_eval::suite::{
    BenchmarkSuite, GaiaLevel1, SweBenchPro, TauBenchAirline, TauBenchRetail,
};

use crate::cli::OutputFormat;
use crate::runner::{CliFlags, CliRunnerBuilder};

/// Wave-1 stub signature preserved for the existing `main.rs` dispatch.
/// Delegates to [`run_benchmark`] with an empty [`CliFlags`] so direct
/// callers (tests, older dispatch) still work. Real flags flow through
/// [`run_benchmark`] from the Wave-3 main-dispatch arm.
pub async fn run(suite: String, subset: Option<u32>, seed: Option<u64>) -> HeliosResult<()> {
    run_benchmark(suite, subset, seed, None, CliFlags::default()).await
}

/// Wave-3 entrypoint. Composes the shared [`CliRunnerBuilder`] builder with
/// the caller's parsed flags and runs the named suite.
///
/// # Errors
///
/// - `HeliosError::Model("unknown suite: <name>")` when `suite_name` does
///   not match a bundled suite.
/// - Any error produced by [`CliRunnerBuilder::build_eval_context`].
/// - `HeliosError::Model` wrapping `EvalError::Io` / `EvalError::Engine` when
///   fixtures cannot be loaded or the mock runner's engine loop fails.
pub async fn run_benchmark(
    suite_name: String,
    subset: Option<u32>,
    seed: Option<u64>,
    output: Option<OutputFormat>,
    mut flags: CliFlags,
) -> HeliosResult<()> {
    flags.seed = seed;
    // Honor the per-subcommand `--output` flag when supplied; fall back to
    // the top-level `--output-format`.
    if output.is_some() {
        flags.output_format = output;
    }

    // `helios eval all` — alias into the ship-gate aggregator per plan
    // 08-5-04 D-28. Matches the Commands::All top-level variant's acceptance
    // criteria while keeping the user-visible `helios eval all` syntax.
    if suite_name == "all" {
        return run_all_benchmarks(
            subset,
            seed,
            flags.output_format,
            flags.model.clone(),
            true,
            flags,
        )
        .await;
    }

    let (runner, _tracker) = CliRunnerBuilder::build_eval_context(flags.clone()).await?;
    let fixtures = resolve_fixtures_root();

    let scorecard = match suite_name.as_str() {
        "swe-pro" => run_suite_named(&runner, &SweBenchPro, &fixtures, subset).await?,
        "tau-retail" => run_suite_named(&runner, &TauBenchRetail, &fixtures, subset).await?,
        "tau-airline" => run_suite_named(&runner, &TauBenchAirline, &fixtures, subset).await?,
        "gaia-l1" => run_suite_named(&runner, &GaiaLevel1, &fixtures, subset).await?,
        other => {
            return Err(HeliosError::Model(ModelError(format!(
                "unknown suite: {other}"
            ))));
        },
    };

    emit_scorecard(
        &scorecard,
        flags.output_format.unwrap_or(OutputFormat::Json),
    )?;
    Ok(())
}

async fn run_suite_named<S: BenchmarkSuite>(
    runner: &helios_eval::runner::MockEvalRunner,
    suite: &S,
    fixtures_root: &std::path::Path,
    subset: Option<u32>,
) -> HeliosResult<helios_eval::Scorecard> {
    let subset_usize = subset.map(|n| n as usize);
    let tasks = suite
        .load_tasks(fixtures_root, subset_usize)
        .await
        .map_err(|e| HeliosError::Model(ModelError(format!("load_tasks: {e}"))))?;
    runner
        .run_suite(suite, &tasks)
        .await
        .map_err(|e| HeliosError::Model(ModelError(format!("run_suite: {e}"))))
}

fn emit_scorecard(sc: &helios_eval::Scorecard, fmt: OutputFormat) -> HeliosResult<()> {
    match fmt {
        OutputFormat::Text => {
            println!("{}", sc.render_markdown());
            Ok(())
        },
        _ => {
            let json = sc
                .to_json()
                .map_err(|e| HeliosError::Model(ModelError(format!("scorecard json: {e}"))))?;
            println!("{json}");
            Ok(())
        },
    }
}

/// Resolve the fixtures root dir:
/// 1. `HELIOS_EVAL_FIXTURES` env var (set by tests), if present.
/// 2. Otherwise fall back to the sibling crate path
///    `<cwd>/crates/helios-eval/tests/fixtures` — users running `helios eval`
///    from the workspace root get the bundled datasets for free.
fn resolve_fixtures_root() -> PathBuf {
    if let Ok(p) = std::env::var("HELIOS_EVAL_FIXTURES") {
        return PathBuf::from(p);
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    cwd.join("crates/helios-eval/tests/fixtures")
}

/// Dispatch `helios eval tb2` (plan 08-5-02, D-16).
///
/// Assembles [`helios_eval::suite::tb2::Tb2Flags`] from the parsed CLI
/// flags, runs the `tb run` subprocess, parses the results directory,
/// and emits a [`helios_eval::Scorecard`] carrying the TB-2 harness SHA
/// + dataset version + per-task Docker image digests (D-15).
///
/// # Errors
///
/// - [`HeliosError::Model`] wrapping
///   [`helios_eval::EvalError::TB2ForbiddenOverride`] when a CLI flag
///   outside the D-18 whitelist is supplied.
/// - [`HeliosError::Model`] wrapping
///   [`helios_eval::EvalError::TB2Subprocess`] when `tb run` fails to
///   spawn or exits non-zero.
/// - [`HeliosError::Model`] wrapping
///   [`helios_eval::EvalError::TB2SchemaDrift`] when the results
///   directory contains a malformed `result.json`.
pub async fn run_tb2(
    subset: Option<u32>,
    model: Option<String>,
    output: Option<OutputFormat>,
    two_tier: bool,
    single_model: bool,
    _shared: crate::runner::CliFlags,
) -> HeliosResult<()> {
    use helios_core::id::{HlcStamp, SessionId};
    use helios_core::model::{ModelSpec, Provider};
    use helios_eval::Reproducibility;
    use helios_eval::scorecard::{AggregateScore, CostBreakdown, Scorecard};
    use helios_eval::suite::tb2::{Tb2Flags, TerminalBenchTwo};
    use helios_eval::task::TaskScore;
    use helios_eval::{Contamination, Risk};

    let suite = TerminalBenchTwo::new();

    // Parse `--model planner:executor` or `--model single` per D-16.
    let (planner_executor, single) = match model.as_deref() {
        Some(m) if single_model => (None, Some(m.to_owned())),
        Some(m) if two_tier => {
            if let Some((p, e)) = m.split_once(':') {
                (Some((p.to_owned(), e.to_owned())), None)
            } else {
                return Err(HeliosError::Model(ModelError(format!(
                    "--model in --two-tier mode must be planner:executor, got {m:?}"
                ))));
            }
        },
        Some(m) => (None, Some(m.to_owned())),
        None => (None, None),
    };

    // Results-dir tempdir so the parser has a stable, per-process root.
    let tmp = std::env::temp_dir().join(format!("helios-tb2-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).map_err(HeliosError::from)?;

    let flags = Tb2Flags {
        subset,
        results_dir: Some(tmp.clone()),
        planner_executor,
        single_model: single,
        forbidden: Vec::new(),
    };

    let status = suite
        .run_subprocess(&flags)
        .await
        .map_err(|e| HeliosError::Model(ModelError(format!("tb run: {e}"))))?;

    let task_results = suite
        .parse_results(&tmp)
        .map_err(|e| HeliosError::Model(ModelError(format!("parse_results: {e}"))))?;

    // Build scorecard rows from parsed per-task results (D-15 — tb2_image_digest).
    let mut per_task = Vec::with_capacity(task_results.len());
    let contamination = Contamination {
        risk: Risk::Low,
        reason: "TB-2 dataset post-dates major model cutoffs".to_owned(),
    };
    let mut passed_count: u32 = 0;
    for r in &task_results {
        if r.passed {
            passed_count = passed_count.saturating_add(1);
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
        f64::from(passed_count) / f64::from(total)
    };

    // Capture reproducibility + populate TB-2 harness SHA / dataset version.
    let spec = ModelSpec::Single {
        provider: Provider::Anthropic,
        name: "tb2-shim".to_owned(),
        version: None,
    };
    let mut repro = Reproducibility::capture(None, spec);
    repro.tb2_harness_sha = capture_tb_harness_sha();
    repro.tb2_dataset_version = capture_tb_dataset_version();

    let scorecard = Scorecard {
        suite: "tb2".to_owned(),
        reproducibility: repro,
        aggregate: AggregateScore {
            total,
            passed: passed_count,
            pass_rate,
            cost: CostBreakdown::zero(),
        },
        per_task,
    };

    emit_scorecard(&scorecard, output.unwrap_or(OutputFormat::Json))?;

    if !status.success() {
        return Err(HeliosError::Model(ModelError(format!(
            "tb run exited {status}"
        ))));
    }
    Ok(())
}

/// Render wall-clock "now" as an ISO-8601 UTC timestamp (second
/// precision) without pulling in `chrono` as a new helios-cli dep.
fn iso8601_now() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let d = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let secs = d.as_secs();
    // Day-of-year conversion: good enough for human-readable logs; this is
    // NOT canonical timestamp storage (scorecard consumers treat the field
    // as opaque). Delegate to `humantime` shape via manual math.
    let (y, mo, d, h, mi, se) = epoch_to_ymdhms(secs);
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{se:02}Z")
}

/// Convert seconds-since-epoch → (year, month, day, hour, minute, second)
/// in UTC. Handles leap years. Used only by [`iso8601_now`].
fn epoch_to_ymdhms(secs: u64) -> (u64, u64, u64, u64, u64, u64) {
    const SECS_PER_DAY: u64 = 86_400;
    let days = secs / SECS_PER_DAY;
    let time_of_day = secs % SECS_PER_DAY;
    let h = time_of_day / 3600;
    let mi = (time_of_day % 3600) / 60;
    let se = time_of_day % 60;

    // Zeller-ish: civil_from_days algorithm (Howard Hinnant, date.h).
    let z = days as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y_i = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y_i + 1 } else { y_i };
    (y as u64, m, d, h, mi, se)
}

/// Best-effort read of `tb --version` stdout. `None` on any failure so
/// the scorecard `reproducibility.tb2_harness_sha` is honestly absent
/// rather than a misleading "unknown" string.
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

/// Dispatch `helios eval all` (plan 08-5-04, D-28). Runs every benchmark
/// suite in sequence (D-29), loads perf + chaos collectors from their
/// respective on-disk roots, and emits a single
/// [`helios_eval::AlphaShipGateReport`] as markdown (default) or JSON.
///
/// ## Dry-run scaffold
///
/// Under `HELIOS_EVAL_DRY_RUN=1`, every suite runner returns a synthetic
/// Scorecard with a fixed 2-task fixture list (1 pass + 1 fail for each of
/// SWE-Pro / τ-Retail / τ-Airline / GAIA-L1, 62 % for TB-2 to clear the
/// primary gate). This is a test-only path — keeps the CLI smoke test out
/// of live subprocess / Anthropic calls.
///
/// The companion `HELIOS_EVAL_FAIL_SUITE=<id>` env var forces the named
/// suite's dry-run runner to return `Err(...)` instead of a Scorecard; the
/// orchestrator catches the error, surfaces it in `per_gate_result` with
/// `passed: false + notes = "suite failed: ..."`, and continues with the
/// remaining suites (D-28 partial-scorecard-on-failure path).
///
/// # Errors
///
/// Infrastructure failures (perf/chaos collector I/O) bubble up. Suite
/// failures are caught and surfaced as GateResult notes per D-28.
#[allow(clippy::too_many_lines)]
pub async fn run_all_benchmarks(
    subset: Option<u32>,
    seed: Option<u64>,
    output: Option<OutputFormat>,
    _model: Option<String>,
    _two_tier: bool,
    shared: crate::runner::CliFlags,
) -> HeliosResult<()> {
    use std::collections::BTreeMap;
    use std::path::Path;

    use helios_eval::aggregator::{AlphaShipGateReport, build_per_gate_map, decide_verdict};
    use helios_eval::{ChaosCollector, PerfCollector, Scorecard, ShipGateVerdict};

    let mut flags = shared;
    flags.seed = seed;

    let dry_run = std::env::var("HELIOS_EVAL_DRY_RUN")
        .map(|v| v == "1" || v == "true")
        .unwrap_or(false);
    let fail_suite = std::env::var("HELIOS_EVAL_FAIL_SUITE").ok();

    // Canonical suite id list (D-25 order).
    let suite_ids: [&str; 5] = ["tb2", "swe-pro", "tau-retail", "tau-airline", "gaia-l1"];

    let mut suites: BTreeMap<String, Scorecard> = BTreeMap::new();
    // suite_id → failure reason (populated only when a run returned Err).
    let mut suite_failures: BTreeMap<String, String> = BTreeMap::new();

    for sid in suite_ids {
        let forced_fail = fail_suite.as_deref() == Some(sid);
        let result: HeliosResult<Scorecard> = if dry_run {
            if forced_fail {
                Err(HeliosError::Model(ModelError(format!(
                    "dry-run forced failure: {sid}"
                ))))
            } else {
                Ok(synthesize_dry_run_scorecard(sid))
            }
        } else {
            run_one_suite(sid, subset, flags.clone()).await
        };

        match result {
            Ok(sc) => {
                suites.insert(sid.to_owned(), sc);
            },
            Err(e) => {
                // D-28: partial scorecard on failure — surface via a stub
                // Scorecard + per_gate_result notes. Do NOT propagate.
                let reason = format!("suite failed: {e}");
                suite_failures.insert(sid.to_owned(), reason.clone());
                suites.insert(sid.to_owned(), synthesize_failed_scorecard(sid, &reason));
            },
        }
    }

    // Perf + chaos collectors (D-28 steps 4-5).
    let criterion_dir = std::env::var("HELIOS_EVAL_CRITERION_DIR")
        .unwrap_or_else(|_| "target/criterion".to_owned());
    let chaos_dir =
        std::env::var("HELIOS_EVAL_CHAOS_DIR").unwrap_or_else(|_| "target/helios-chaos".to_owned());
    let perf = PerfCollector::load(Path::new(&criterion_dir))
        .map_err(|e| HeliosError::Model(ModelError(format!("perf collector: {e}"))))?;
    let chaos = ChaosCollector::load(Path::new(&chaos_dir))
        .map_err(|e| HeliosError::Model(ModelError(format!("chaos collector: {e}"))))?;

    // Per-gate map + verdict.
    let mut per_gate = build_per_gate_map(&suites, &perf, &chaos);
    // Overlay suite-failure notes onto primary/secondary gate rows so they
    // surface in the markdown even when decide_verdict short-circuits on
    // primary.
    for (sid, reason) in &suite_failures {
        let key: &str = match sid.as_str() {
            "tb2" => "primary.tb2_pass_rate",
            "swe-pro" => "secondary.swe_pro_pass_rate",
            _ => continue, // other suites surface via their Scorecard row
        };
        if let Some(gr) = per_gate.get_mut(key) {
            gr.passed = false;
            gr.notes = Some(reason.clone());
        }
    }
    let verdict = decide_verdict(&suites, &perf, &chaos, &per_gate);

    // Helios git SHA — compile-time env var or fallback.
    let helios_git_sha = option_env!("HELIOS_GIT_SHA")
        .unwrap_or("unknown")
        .to_owned();
    let timestamp = iso8601_now();

    let report = AlphaShipGateReport {
        timestamp,
        helios_git_sha,
        suites,
        perf_gates: perf,
        chaos_gates: chaos,
        per_gate_result: per_gate,
        verdict: verdict.clone(),
    };

    // Emit per flags.output (default: md).
    let fmt = output.unwrap_or(OutputFormat::Text);
    match fmt {
        OutputFormat::Text => println!("{}", report.render_markdown()),
        _ => {
            let j = serde_json::to_string_pretty(&report)
                .map_err(|e| HeliosError::Model(ModelError(format!("report json: {e}"))))?;
            println!("{j}");
        },
    }

    // Exit code: map Blocked* to a non-zero exit via HeliosError so the
    // main()→from_helios_error path produces a meaningful code.
    match verdict {
        ShipGateVerdict::Green => Ok(()),
        ShipGateVerdict::BlockedPrimary { gate, actual } => Err(HeliosError::Model(ModelError(
            format!("ship-gate blocked (primary): {gate} = {actual}"),
        ))),
        ShipGateVerdict::BlockedPerf { gates } => Err(HeliosError::Model(ModelError(format!(
            "ship-gate blocked (perf): {}",
            gates.join(", ")
        )))),
        ShipGateVerdict::BlockedChaos { gates } => Err(HeliosError::Model(ModelError(format!(
            "ship-gate blocked (chaos): {}",
            gates.join(", ")
        )))),
        ShipGateVerdict::Regression { gates } => Err(HeliosError::Model(ModelError(format!(
            "ship-gate blocked (regression): {}",
            gates.join(", ")
        )))),
    }
}

/// Run one named suite via the mock runner path — same dispatch as
/// `run_benchmark` but returns the Scorecard rather than emitting it.
async fn run_one_suite(
    sid: &str,
    subset: Option<u32>,
    flags: crate::runner::CliFlags,
) -> HeliosResult<helios_eval::Scorecard> {
    use helios_eval::suite::{GaiaLevel1, SweBenchPro, TauBenchAirline, TauBenchRetail};
    let (runner, _tracker) = CliRunnerBuilder::build_eval_context(flags).await?;
    let fixtures = resolve_fixtures_root();
    match sid {
        "swe-pro" => run_suite_named(&runner, &SweBenchPro, &fixtures, subset).await,
        "tau-retail" => run_suite_named(&runner, &TauBenchRetail, &fixtures, subset).await,
        "tau-airline" => run_suite_named(&runner, &TauBenchAirline, &fixtures, subset).await,
        "gaia-l1" => run_suite_named(&runner, &GaiaLevel1, &fixtures, subset).await,
        "tb2" => {
            // Live TB-2 requires `tb run` subprocess — out of scope for the
            // non-dry-run default; caller should use `helios eval tb2`
            // directly. We synthesize an empty scorecard so the D-26 primary
            // gate surfaces as missing rather than mid-run panic.
            Err(HeliosError::Model(ModelError(
                "live tb2 run from `eval all` requires HELIOS_EVAL_DRY_RUN=1 or the \
                 dedicated `helios eval tb2` subcommand"
                    .into(),
            )))
        },
        other => Err(HeliosError::Model(ModelError(format!(
            "unknown suite: {other}"
        )))),
    }
}

/// Build a synthetic Scorecard for the dry-run path. 2 tasks per non-TB-2
/// suite (1 pass + 1 fail); TB-2 gets 62 % over 50 tasks so the primary
/// gate passes by default.
fn synthesize_dry_run_scorecard(sid: &str) -> helios_eval::Scorecard {
    use helios_core::id::{HlcStamp, SessionId};
    use helios_core::model::{ModelSpec, Provider};
    use helios_eval::scorecard::{AggregateScore, CostBreakdown, Scorecard};
    use helios_eval::task::TaskScore;
    use helios_eval::{Contamination, Reproducibility};

    let spec = ModelSpec::Single {
        provider: Provider::Anthropic,
        name: "dry-run".into(),
        version: None,
    };
    let (total, passed, pr) = if sid == "tb2" {
        (50, 31, 0.62)
    } else {
        (2, 1, 0.5)
    };

    let mut per_task = Vec::new();
    for i in 0..total {
        per_task.push(TaskScore {
            task_id: format!("{sid}-dry-{i}"),
            sid: SessionId::new(),
            start_hlc: HlcStamp::ZERO,
            end_hlc: HlcStamp::ZERO,
            passed: i < passed,
            cost: CostBreakdown::zero(),
            contamination: Contamination::low("dry-run fixture"),
            tb2_image_digest: None,
        });
    }

    Scorecard {
        suite: sid.to_owned(),
        reproducibility: Reproducibility::new_for_test(7, spec),
        aggregate: AggregateScore {
            total,
            passed,
            pass_rate: pr,
            cost: CostBreakdown::zero(),
        },
        per_task,
    }
}

/// Build a stub Scorecard that carries the failure marker so
/// `aggregator::suite_note_from_scorecard` surfaces it in the markdown.
fn synthesize_failed_scorecard(sid: &str, reason: &str) -> helios_eval::Scorecard {
    use helios_core::id::{HlcStamp, SessionId};
    use helios_core::model::{ModelSpec, Provider};
    use helios_eval::scorecard::{AggregateScore, CostBreakdown, Scorecard};
    use helios_eval::task::TaskScore;
    use helios_eval::{Contamination, Reproducibility, Risk};

    let spec = ModelSpec::Single {
        provider: Provider::Anthropic,
        name: "failed".into(),
        version: None,
    };
    Scorecard {
        suite: sid.to_owned(),
        reproducibility: Reproducibility::new_for_test(0, spec),
        aggregate: AggregateScore {
            total: 0,
            passed: 0,
            pass_rate: 0.0,
            cost: CostBreakdown::zero(),
        },
        per_task: vec![TaskScore {
            task_id: format!("{sid}:failed"),
            sid: SessionId::new(),
            start_hlc: HlcStamp::ZERO,
            end_hlc: HlcStamp::ZERO,
            passed: false,
            cost: CostBreakdown::zero(),
            contamination: Contamination {
                risk: Risk::Low,
                reason: reason.to_owned(),
            },
            tb2_image_digest: None,
        }],
    }
}

/// Best-effort read of the TB-2 dataset version via
/// `pip show terminal-bench` — returns the package `Version:` line.
/// `None` on any failure.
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
