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
    run_benchmark(suite, subset, seed, CliFlags::default()).await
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
    mut flags: CliFlags,
) -> HeliosResult<()> {
    flags.seed = seed;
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
    use helios_eval::suite::tb2::{TerminalBenchTwo, Tb2Flags};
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

/// Best-effort read of `tb --version` stdout. `None` on any failure so
/// the scorecard `reproducibility.tb2_harness_sha` is honestly absent
/// rather than a misleading "unknown" string.
fn capture_tb_harness_sha() -> Option<String> {
    let out = std::process::Command::new("tb").arg("--version").output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_owned())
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
