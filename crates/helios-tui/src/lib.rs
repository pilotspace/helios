#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![allow(deprecated)] // ADR-0003a: MemoryPort deprecated bridges — removed in v1.0-beta
#![deny(clippy::await_holding_lock)]
#![warn(clippy::pedantic)]
#![allow(clippy::module_name_repetitions)]

//! Helios interactive TUI — ratatui five-pane harness.
//!
//! Plan 09-01 lands the crate skeleton: terminal init/restore + panic-hook
//! safety triple (D-16, D-17, D-18). Pane widgets, event loop, modal, sink,
//! and the scripted `run_interactive` entry point are landed by plans
//! 09-02..09-04.

mod terminal;

pub mod app;
pub mod commands;
pub mod event;
pub mod keymap;
pub mod modal;
pub mod motion;
pub mod panes;
pub mod render;
pub mod sink;
pub mod theme;

/// Configuration bundle plumbed in from the CLI — selects motion mode,
/// contrast, colorblind palette, and "cozy" extra-padding layout. The
/// struct is intentionally small so future flags slot in without churn.
#[derive(Debug, Clone, Copy, Default)]
pub struct TuiConfig {
    /// Motion mode (full vs reduced).
    pub motion: motion::MotionMode,
    /// High contrast toggle.
    pub contrast: theme::ContrastMode,
    /// Colorblind-safe palette.
    pub colorblind: bool,
    /// Cozy density — extra padding for marathon sessions.
    pub cozy: bool,
}

/// Alias kept at the crate root as the single choke point for the
/// `helios_core::ApprovalResponse` swap (plan 09-04 landed the D-37
/// widening; the alias now points at the canonical helios-core type).
pub use helios_core::traits::ApprovalResponse;
pub use sink::TuiSink;

pub use terminal::{TerminalGuard, init_terminal, install_panic_hook, restore_terminal};

use std::sync::Arc;

use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

/// Enters the interactive TUI — wired in plan 09-04.
///
/// Installs the crash-safe panic hook, initializes the alternate screen +
/// raw mode, constructs the App state machine, spawns an engine-driver
/// task (currently a no-op awaiting cancel — plan 09-05/06 will wire
/// `helios_engine::run`), and runs the App event loop until quit /
/// shutdown / panic. The [`TerminalGuard`] restores the terminal on
/// every exit path.
///
/// # Errors
/// Returns the first IO error from terminal init / App run. The caller
/// maps into an exit code via `helios-cli::exit`.
pub async fn run_interactive() -> helios_core::HeliosResult<()> {
    run_interactive_with(TuiConfig::default()).await
}

/// Entrypoint accepting an explicit [`TuiConfig`] — the CLI uses this so
/// `--motion` / `--contrast` / `--cozy` / `--colorblind` flow through.
///
/// The App currently consumes [`TuiConfig`] only for configuration
/// storage — pane wiring to the new Theme / Motion widgets is incremental
/// and will follow (tracked in `DEFERRED.md`). The flag surface is
/// locked here so downstream code can depend on it.
///
/// # Errors
/// Propagates terminal init / App run errors, same as [`run_interactive`].
pub async fn run_interactive_with(config: TuiConfig) -> helios_core::HeliosResult<()> {
    install_panic_hook();
    let terminal = init_terminal().map_err(helios_core::HeliosError::Io)?;
    let mut guard = TerminalGuard::new(terminal);

    let (event_tx, event_rx) = mpsc::unbounded_channel();
    let (ui_cmd_tx, ui_cmd_rx) = mpsc::unbounded_channel();
    let sink = Arc::new(sink::TuiSink::new(event_tx, ui_cmd_tx));
    let cancel = CancellationToken::new();

    // Engine driver task — 09-05/06 wires `helios_engine::run` here. For
    // the alpha integration the task awaits cancel so the TUI loop drives
    // the full lifecycle while keeping the TuiSink + channel wiring
    // exercised end-to-end.
    let engine_handle = {
        let _sink = Arc::clone(&sink);
        let cancel = cancel.child_token();
        tokio::spawn(async move {
            cancel.cancelled().await;
            Ok::<_, helios_core::error::HeliosError>(())
        })
    };

    let mut app = app::App::with_config(config);
    // Suppress the unused_rx warning: 09-05 will drive ui_cmd_rx in the
    // App state machine alongside the existing engine_rx arm. Keep it
    // in scope so the channel endpoints stay alive for the TuiSink.
    let _ = &ui_cmd_rx;
    let run_result = {
        let term = guard.terminal_mut();
        let mut events = ratatui::crossterm::event::EventStream::new();
        app::run(term, &mut app, &mut events, event_rx, cancel.clone()).await
    };

    cancel.cancel();
    let _ = engine_handle.await;
    // guard drops → restore_terminal() automatically.
    run_result.map_err(|e| helios_core::HeliosError::Io(std::io::Error::other(format!("{e}"))))
}
