#![forbid(unsafe_code)]
#![warn(missing_docs)]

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

use clap::Parser;
use helios_cli::cli::{self, Cli, Commands};
use helios_cli::exit::{VerifyTrackerSnapshot, from_helios_error};
use helios_core::error::{HeliosError, HeliosResult, ModelError};

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();

    let result = dispatch(cli).await;
    let snapshot = VerifyTrackerSnapshot::default();

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("helios: {err}");
            let code = from_helios_error(&err, &snapshot);
            // `ExitCode::from` accepts u8; exit codes 0-5 fit.
            #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
            ExitCode::from(code as u8)
        },
    }
}

async fn dispatch(cli: Cli) -> HeliosResult<()> {
    if cli.debug_helios_md {
        return Err(HeliosError::Model(ModelError(
            "--debug-helios-md not yet wired — Wave 2 (plan 08-01)".into(),
        )));
    }

    if cli.prompt.is_some() {
        return Err(HeliosError::Model(ModelError(
            "-p/--prompt not yet wired — Wave 2 (plan 08-01)".into(),
        )));
    }

    match cli.command {
        Some(Commands::Eval {
            suite,
            subset,
            seed,
        }) => cli::eval::run(suite, subset, seed).await,
        Some(Commands::Replay { session, as_of }) => cli::replay::run(session, as_of).await,
        Some(Commands::Session { action }) => cli::session::run(action).await,
        Some(Commands::Completion { shell: _ }) => Err(HeliosError::Model(ModelError(
            "completion emission not yet wired — Wave 3 (plan 08-02)".into(),
        ))),
        None => {
            // Neither -p nor a subcommand was provided. Print help to
            // stderr and return a typed error so main() maps to exit 1.
            use clap::CommandFactory;
            let mut cmd = Cli::command();
            let _ = cmd.print_help();
            eprintln!();
            Err(HeliosError::Model(ModelError(
                "no prompt or subcommand supplied; see `helios --help`".into(),
            )))
        },
    }
}
