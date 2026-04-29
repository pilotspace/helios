#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![allow(deprecated)] // ADR-0003a: MemoryPort deprecated bridges — removed in v1.0-beta

//! `helios` binary entry point.
//!
//! Wave 1 (plan 08-00): parses the CLI derive tree, dispatches into
//! per-subcommand `run()` stubs, maps any returned [`HeliosError`] into
//! the CLI-04 exit-code table via
//! [`helios_cli::exit::from_helios_error`], and returns [`ExitCode`].
//!
//! Waves 2 and 3 append dispatch arms for `-p` (08-01) and `eval` /
//! `replay` / `session` bodies (08-02). Module declarations remain
//! locked in `lib.rs`.

use std::process::ExitCode;
use std::sync::Arc;

use clap::Parser;
use helios_cli::cli::{self, Cli, Commands, ContrastFlag, MotionFlag};
use helios_cli::exit::from_helios_error;
use helios_cli::runner::{CliFlags, CliRunnerBuilder};
use helios_cli::verify_tracker::VerifyTrackerSink;
use helios_core::error::{HeliosError, HeliosResult, ModelError};

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();

    // Holder for the verify-tracker produced by `-p` dispatch (if any) so
    // the exit-code mapper can disambiguate `MaxTurns` → 4 vs. 5.
    let tracker_slot: std::sync::Mutex<Option<Arc<VerifyTrackerSink>>> =
        std::sync::Mutex::new(None);
    let result = dispatch(cli, &tracker_slot).await;

    let snapshot = tracker_slot
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|t| t.snapshot()))
        .unwrap_or_default();

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("helios: {err}");
            let code = from_helios_error(&err, &snapshot);
            #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
            ExitCode::from(code as u8)
        },
    }
}

async fn dispatch(
    cli: Cli,
    tracker_slot: &std::sync::Mutex<Option<Arc<VerifyTrackerSink>>>,
) -> HeliosResult<()> {
    if cli.debug_helios_md {
        let cwd = std::env::current_dir().map_err(HeliosError::from)?;
        let home = dirs::home_dir().unwrap_or_else(|| cwd.clone());
        let md = helios_engine::helios_md::HeliosMd::default();
        let composed = md.compose(&cwd, &home)?;
        println!("{composed}");
        return Ok(());
    }

    if let Some(prompt) = cli.prompt.clone() {
        let flags = CliFlags {
            model: cli.model.clone(),
            planner: cli.planner.clone(),
            executor: cli.executor.clone(),
            output_format: cli.output_format,
            bare: cli.bare,
            dangerously_skip_permissions: cli.dangerously_skip_permissions,
            max_turns: None,
            permission_mode: None,
            cwd: None,
            seed: None,
        };
        let run = CliRunnerBuilder::build_and_run_prompt(prompt, flags).await?;
        if let Ok(mut g) = tracker_slot.lock() {
            *g = Some(run.verify_tracker);
        }
        let _ = run.session; // drop
        return Ok(());
    }

    // Shared `CliFlags` derived from the top-level `Cli` struct — forwarded
    // to every Wave-3 subcommand body so `--model` / `--bare` /
    // `--dangerously-skip-permissions` / etc. take effect uniformly
    // regardless of which subcommand was dispatched.
    let shared_flags = CliFlags {
        model: cli.model.clone(),
        planner: cli.planner.clone(),
        executor: cli.executor.clone(),
        output_format: cli.output_format,
        bare: cli.bare,
        dangerously_skip_permissions: cli.dangerously_skip_permissions,
        max_turns: None,
        permission_mode: None,
        cwd: None,
        seed: None,
    };

    match cli.command {
        Some(Commands::Eval {
            suite,
            subset,
            seed,
            output,
        }) => cli::eval::run_benchmark(suite, subset, seed, output, shared_flags).await,
        Some(Commands::Replay { session, as_of }) => {
            cli::replay::run_replay(session, as_of, shared_flags).await
        },
        Some(Commands::Session { action }) => cli::session::run_action(action, shared_flags).await,
        Some(Commands::Mcp { action }) => cli::mcp::run_action(action).await,
        Some(Commands::Completion { shell: _ }) => Err(HeliosError::Model(ModelError(
            "completion emission not yet wired — Wave 3 (plan 08-02)".into(),
        ))),
        Some(Commands::Tb2 {
            subset,
            model,
            output,
            two_tier,
            single_model,
        }) => cli::eval::run_tb2(subset, model, output, two_tier, single_model, shared_flags).await,
        Some(Commands::All {
            subset,
            seed,
            output,
            model,
            two_tier,
        }) => {
            cli::eval::run_all_benchmarks(subset, seed, output, model, two_tier, shared_flags).await
        },
        None => {
            // No prompt and no subcommand → interactive TUI.
            // Build a TuiConfig from the design-brief flags and hand it
            // off; `shared_flags` remains captured for later engine wiring.
            let _ = &shared_flags;
            let motion = match cli.motion {
                Some(MotionFlag::Reduced) => helios_tui::motion::MotionMode::Reduced,
                _ => helios_tui::motion::MotionMode::Full,
            };
            let contrast = match cli.contrast {
                Some(ContrastFlag::High) => helios_tui::theme::ContrastMode::High,
                _ => helios_tui::theme::ContrastMode::Normal,
            };
            let tui_config = helios_tui::TuiConfig {
                motion,
                contrast,
                colorblind: cli.colorblind,
                cozy: cli.cozy,
            };
            helios_tui::run_interactive_with(tui_config).await
        },
    }
}
