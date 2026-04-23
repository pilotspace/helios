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
