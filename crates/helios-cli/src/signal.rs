//! Ctrl+C / SIGINT handler — Wave 2 (plan 08-01).
//!
//! Double-press escalation per RESEARCH §3:
//! - 1st Ctrl+C within the lifetime of the process: flips
//!   `cancel.cancel()` so the engine's cooperative cancellation propagates.
//! - 2nd Ctrl+C within 500 ms of the first: `std::process::exit(130)`
//!   (128 + SIGINT), bypassing cleanup.

use std::time::Duration;

use tokio_util::sync::CancellationToken;

/// Install the SIGINT handler. Returns immediately; the Watcher runs in
/// the background on the provided tokio runtime.
///
/// On non-unix targets (CI only; v0.1.0-alpha is Linux+macOS) this is a
/// best-effort single-shot `tokio::signal::ctrl_c()` watcher with no
/// double-press escalation path.
pub fn install_ctrlc(cancel: CancellationToken) {
    tokio::spawn(async move {
        #[cfg(unix)]
        {
            use tokio::signal::unix::{SignalKind, signal};

            let mut sig = match signal(SignalKind::interrupt()) {
                Ok(s) => s,
                Err(e) => {
                    tracing::warn!(error = %e, "install_ctrlc: failed to install SIGINT handler");
                    return;
                },
            };

            // First press — flip cancel.
            if sig.recv().await.is_none() {
                return;
            }
            cancel.cancel();
            eprintln!("helios: Ctrl+C received, cancelling…");

            // Wait up to 500 ms for a second press.
            let deadline = tokio::time::sleep(Duration::from_millis(500));
            tokio::pin!(deadline);

            tokio::select! {
                _ = &mut deadline => {
                    // No escalation — engine handles the cancel graciously.
                }
                second = sig.recv() => {
                    if second.is_some() {
                        eprintln!("helios: second Ctrl+C received, aborting");
                        std::process::exit(130);
                    }
                }
            }
        }

        #[cfg(not(unix))]
        {
            if tokio::signal::ctrl_c().await.is_ok() {
                cancel.cancel();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::install_ctrlc;
    use tokio_util::sync::CancellationToken;

    #[tokio::test]
    async fn install_does_not_cancel_without_signal() {
        // Installing the handler must be a no-op until an actual SIGINT
        // arrives. We give the watcher a tick to run and then assert the
        // token is still active.
        let cancel = CancellationToken::new();
        install_ctrlc(cancel.clone());
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        assert!(
            !cancel.is_cancelled(),
            "install_ctrlc must not flip cancel spontaneously"
        );
    }
}
