//! Drop-chain seam (D-33).
//!
//! Microsandbox 0.3.14 lifecycle:
//!
//! - [`microsandbox::Sandbox::stop_and_wait`] — `&self`, returns
//!   `MicrosandboxResult<ExitStatus>`. Graceful shutdown, not leak
//!   prevention (the attached-mode VM auto-stops on parent exit — D-33).
//! - [`microsandbox::Sandbox::remove_persisted`] — **consumes `self` by
//!   value**, returns `MicrosandboxResult<()>`. Clears the SDK's DB record
//!   for the unique `helios-<uuid>` name.
//!
//! # Drop chain (D-33)
//!
//! ```text
//! stop_and_wait()
//!     Ok(_)           → remove_persisted()
//!                         Ok(_)  → done
//!                         Err(e) → WARN "remove_persisted failed"
//!     Err(e)          → WARN "stop_and_wait failed"; remove_persisted NOT called
//!     timeout (5s)    → WARN "stop_and_wait exceeded 5s — leaving to parent-exit handler"
//! ```
//!
//! [`MicrosandboxSandbox::drop`](super::MicrosandboxSandbox::drop) takes
//! its inner `Option<microsandbox::Sandbox>` and `tokio::spawn`s this
//! helper so Drop returns immediately (never blocks the caller).
//!
//! # Seam design
//!
//! [`SandboxLifecycleLike`] abstracts the `(stop_and_wait, remove_persisted)`
//! pair. Production ships a blanket impl on `microsandbox::Sandbox`; unit
//! tests drive a `MockLifecycle` recorder that counts invocations + chooses
//! error / ok outcomes per sub-case. This matches plan 06-01-06 option (b):
//! free helper tested directly, production `Drop` delegates.

use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

/// The 5-second budget `drop_chain` gives to `stop_and_wait` before logging
/// a timeout WARN and leaving the rest to the parent-exit handler.
pub const DROP_STOP_TIMEOUT: Duration = Duration::from_secs(5);

/// Seam over `(stop_and_wait, remove_persisted)`.
///
/// `async fn in trait` would force a separate "Fn" spelling at use sites; we
/// return boxed futures so the trait stays object-safe-adjacent and the test
/// recorder compiles with a stable signature.
pub trait SandboxLifecycleLike: Send + Sized + 'static {
    /// Graceful shutdown. `&self` — the sandbox must survive this call so
    /// `remove_persisted` can consume it afterwards.
    fn stop_and_wait(
        &self,
    ) -> Pin<Box<dyn Future<Output = Result<(), String>> + Send + '_>>;

    /// DB-record cleanup. **Consumes `self`**.
    fn remove_persisted(
        self,
    ) -> Pin<Box<dyn Future<Output = Result<(), String>> + Send>>;
}

// Production blanket impl on the real SDK sandbox. Errors are `Display`-ed
// into owned strings so the seam stays free of upstream error types.
impl SandboxLifecycleLike for microsandbox::Sandbox {
    fn stop_and_wait(
        &self,
    ) -> Pin<Box<dyn Future<Output = Result<(), String>> + Send + '_>> {
        Box::pin(async move {
            // TODO(microsandbox-upstream-beta: 0.3): returns
            // `MicrosandboxResult<ExitStatus>` in 0.3.14 — we discard the
            // exit status (graceful shutdown is signalled by `Ok(_)`).
            match microsandbox::Sandbox::stop_and_wait(self).await {
                Ok(_) => Ok(()),
                Err(e) => Err(e.to_string()),
            }
        })
    }

    fn remove_persisted(
        self,
    ) -> Pin<Box<dyn Future<Output = Result<(), String>> + Send>> {
        Box::pin(async move {
            // TODO(microsandbox-upstream-beta: 0.3): consumes `self` by
            // value in 0.3.14. This is why `MicrosandboxSandbox::inner` is
            // `Option<Sandbox>` — Drop `.take()`s it and hands it here.
            match microsandbox::Sandbox::remove_persisted(self).await {
                Ok(()) => Ok(()),
                Err(e) => Err(e.to_string()),
            }
        })
    }
}

/// D-33 drop chain.
///
/// Runs `stop_and_wait` (with a 5-second budget); on success runs
/// `remove_persisted`; WARN on any error. Never panics. Callers are expected
/// to spawn this on a tokio runtime so `Drop` itself returns immediately.
pub async fn drop_chain<S: SandboxLifecycleLike>(inner: S, name: String) {
    match tokio::time::timeout(DROP_STOP_TIMEOUT, inner.stop_and_wait()).await {
        Ok(Ok(())) => {
            if let Err(e) = inner.remove_persisted().await {
                tracing::warn!(name = %name, error = %e, "remove_persisted failed");
            }
        },
        Ok(Err(e)) => {
            tracing::warn!(name = %name, error = %e, "stop_and_wait failed");
            // Do NOT call remove_persisted — stop failure typically means
            // the VM state is unknown; attempting DB cleanup could race.
        },
        Err(_elapsed) => {
            tracing::warn!(
                name = %name,
                "stop_and_wait exceeded 5s — leaving to parent-exit handler"
            );
        },
    }
}
