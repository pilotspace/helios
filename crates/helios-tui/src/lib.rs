#![forbid(unsafe_code)]
#![warn(missing_docs)]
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
pub mod panes;
pub mod render;

/// Alias kept at the crate root as the single choke point for the
/// `helios_core::ApprovalResponse` swap (plan 09-04).
pub use modal::ApprovalResponse;

pub use terminal::{TerminalGuard, init_terminal, install_panic_hook, restore_terminal};

/// Enters the interactive TUI. Wired in plan 09-04; this stub keeps the
/// public API shape stable for downstream `helios-cli` no-args dispatch.
///
/// The `async` signature is load-bearing — plan 09-04 awaits the ratatui
/// event loop inside this body, and `helios-cli`'s no-args arm calls it
/// with `.await`. Suppress `clippy::unused_async` until then.
#[doc(hidden)]
#[allow(clippy::unused_async)]
pub async fn run_interactive() -> helios_core::HeliosResult<()> {
    Err(helios_core::HeliosError::Model(
        helios_core::error::ModelError("run_interactive not wired until plan 09-04".into()),
    ))
}
