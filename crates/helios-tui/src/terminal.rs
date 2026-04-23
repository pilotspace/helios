//! Terminal init/restore + panic-hook safety triple. STUB — implementation
//! lands in the GREEN gate commit. RED tests below MUST fail against this
//! stub: `install_panic_hook` does not actually install a hook yet, so
//! `RESTORE_CALLS` is never incremented when a panic fires.

use std::io;

#[cfg(test)]
use std::sync::atomic::{AtomicUsize, Ordering};

/// Observable restore counter — only compiled in tests. The real
/// `restore_terminal()` increments this so panic-hook delegation can be
/// verified without a live terminal.
#[cfg(test)]
pub(crate) static RESTORE_CALLS: AtomicUsize = AtomicUsize::new(0);

/// STUB — does nothing. GREEN gate will install a hook that restores the
/// terminal before delegating to the prior hook.
pub fn install_panic_hook() {
    // intentionally empty for the RED gate
}

/// STUB — does nothing. GREEN gate will disable bracketed paste, leave the
/// alternate screen, disable raw mode, and show the cursor.
pub fn restore_terminal() -> io::Result<()> {
    // intentionally a no-op for the RED gate
    Ok(())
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
        // Drop path instantiation must compile and execute restore on drop.
        let before = RESTORE_CALLS.load(Ordering::SeqCst);
        {
            let _guard = TerminalGuard::new_for_test();
        }
        let after = RESTORE_CALLS.load(Ordering::SeqCst);
        assert!(
            after > before,
            "TerminalGuard::drop must call restore_terminal (before={before} after={after})"
        );
    }
}

#[cfg(test)]
pub(crate) struct TerminalGuard;

#[cfg(test)]
impl TerminalGuard {
    pub(crate) fn new_for_test() -> Self {
        Self
    }
}

#[cfg(test)]
impl Drop for TerminalGuard {
    fn drop(&mut self) {
        // STUB — GREEN gate will call restore_terminal() here.
    }
}
