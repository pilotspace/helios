//! Terminal init/restore + panic-hook safety triple.
//!
//! Canonical recipe per `.planning/phases/09-tui-alpha-ship-gate/09-TRACE-ratatui-api.md`
//! §6 and §9 (pitfalls #2, #5). The three entrypoints are:
//!
//! - [`init_terminal`] — enable raw mode, enter alternate screen, enable
//!   bracketed paste (in that order per D-16).
//! - [`restore_terminal`] — reverse of init; best-effort and idempotent, so
//!   the panic hook and the RAII [`TerminalGuard`] can both call it safely.
//! - [`install_panic_hook`] — chain a TUI-aware hook in front of the prior
//!   hook so a panic inside the render loop restores the tty before the
//!   backtrace prints.
//!
//! Mouse capture is deliberately NOT enabled (D-17 / REQUIREMENTS TUI-04).

use std::io::{self, Stdout, stdout};
use std::panic;

use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::cursor::Show;
use ratatui::crossterm::event::{DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste};
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};

#[cfg(test)]
use std::sync::atomic::{AtomicUsize, Ordering};

/// Observable restore counter — only compiled in tests. The real
/// [`restore_terminal`] increments this so panic-hook delegation and Drop
/// ordering can be verified without a live terminal.
#[cfg(test)]
pub(crate) static RESTORE_CALLS: AtomicUsize = AtomicUsize::new(0);

/// Initialise the terminal for TUI mode.
///
/// Order is load-bearing (D-16 / TRACE §9 pitfall #5):
/// 1. `enable_raw_mode()`
/// 2. `EnterAlternateScreen`
/// 3. `EnableBracketedPaste` (after alt-screen so the terminal reports
///    paste events while we own its buffer).
///
/// Mouse capture is deliberately NOT enabled (D-17).
///
/// # Errors
/// Propagates any I/O error from crossterm or ratatui's backend construction.
pub fn init_terminal() -> io::Result<Terminal<CrosstermBackend<Stdout>>> {
    enable_raw_mode()?;
    execute!(stdout(), EnterAlternateScreen, EnableBracketedPaste)?;
    let backend = CrosstermBackend::new(stdout());
    Terminal::new(backend)
}

/// Restore the terminal to its pre-TUI state.
///
/// Reverses [`init_terminal`]. Best-effort and idempotent — safe to call
/// twice (the second call is a no-op on clean state; the final
/// `disable_raw_mode` is the only fallible step whose error is surfaced).
/// `DisableMouseCapture` is issued defensively in case a future plan opts
/// into mouse mode; today it is a no-op per D-17.
///
/// # Errors
/// Returns any I/O error from `disable_raw_mode`. The intermediate
/// `execute!` chain is best-effort (its error is swallowed) because we
/// cannot usefully recover from a partial restore — callers are usually
/// mid-panic or mid-drop.
pub fn restore_terminal() -> io::Result<()> {
    #[cfg(test)]
    RESTORE_CALLS.fetch_add(1, Ordering::SeqCst);
    // Order reverses init_terminal(): paste → mouse → alt-screen → cursor.
    let _ = execute!(
        stdout(),
        DisableBracketedPaste,
        DisableMouseCapture,
        LeaveAlternateScreen,
        Show
    );
    disable_raw_mode()
}

/// Install a panic hook that restores the terminal before delegating to the
/// prior hook.
///
/// Chains in front of whatever hook was previously registered
/// (e.g. `color-eyre`'s) so backtraces still render correctly after the tty
/// is returned to cooked mode. Safe to call multiple times — each call
/// chains onto the previous, matching `ratatui`'s canonical recipe.
pub fn install_panic_hook() {
    let original = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        let _ = restore_terminal();
        original(info);
    }));
}

/// RAII guard: restores the terminal on drop (non-panic shutdown path).
///
/// Pair with [`init_terminal`] to guarantee cleanup even when the caller
/// returns `?` through the event loop. Drop ignores errors from
/// [`restore_terminal`] — during unwind there is nowhere useful to surface
/// them.
pub struct TerminalGuard {
    term: Option<Terminal<CrosstermBackend<Stdout>>>,
}

impl TerminalGuard {
    /// Wrap a live terminal so it will be restored on drop.
    #[must_use]
    pub fn new(term: Terminal<CrosstermBackend<Stdout>>) -> Self {
        Self { term: Some(term) }
    }

    /// Mutable access to the wrapped terminal for draw loops.
    ///
    /// # Panics
    /// Panics if called after [`Self::take`] has drained the inner terminal.
    /// The guard never drains itself outside `Drop`, so this only fires on
    /// programmer error.
    pub fn terminal_mut(&mut self) -> &mut Terminal<CrosstermBackend<Stdout>> {
        self.term
            .as_mut()
            .expect("TerminalGuard drained before drop")
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = restore_terminal();
        // Terminal backend dropped after restore — order matters so the
        // backend's own Drop does not race crossterm's state reset.
        self.term.take();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::panic;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn install_panic_hook_calls_restore_then_delegates() {
        let counter = Arc::new(AtomicUsize::new(0));
        let c2 = counter.clone();

        // Install a sentinel original hook the TUI hook must delegate to.
        let original = panic::take_hook();
        panic::set_hook(Box::new(move |_info| {
            c2.fetch_add(1, Ordering::SeqCst);
        }));

        let before_restore = RESTORE_CALLS.load(Ordering::SeqCst);
        install_panic_hook();

        // Trigger a panic via catch_unwind so the test process survives.
        let _ = panic::catch_unwind(|| panic!("test panic"));

        // Restore original hook for subsequent tests regardless of outcome.
        panic::set_hook(original);

        let after_restore = RESTORE_CALLS.load(Ordering::SeqCst);
        assert!(
            after_restore > before_restore,
            "restore_terminal must be invoked by the TUI panic hook (before={before_restore} after={after_restore})"
        );
        assert_eq!(
            counter.load(Ordering::SeqCst),
            1,
            "original hook must run after TUI restore"
        );
    }

    #[test]
    fn restore_terminal_is_idempotent() {
        // Repeated invocation must not panic, even when the terminal is not
        // in raw mode (e.g., running under `cargo test`).
        let _ = restore_terminal();
        let _ = restore_terminal();
    }

    #[test]
    fn terminal_guard_drop_restores_terminal() {
        // TerminalGuard::new requires a real Terminal<CrosstermBackend<Stdout>>,
        // which would attach to the test process's tty. Instead, exercise the
        // Drop invariant directly: construct a guard with `term: None` via the
        // private constructor path and assert restore fires.
        let before = RESTORE_CALLS.load(Ordering::SeqCst);
        {
            let _guard = TerminalGuard { term: None };
        }
        let after = RESTORE_CALLS.load(Ordering::SeqCst);
        assert!(
            after > before,
            "TerminalGuard::drop must call restore_terminal (before={before} after={after})"
        );
    }
}
