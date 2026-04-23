//! [`SandboxFactory::detect_with`] — capability probe + consent flow
//! (CONTEXT D-02 / D-03 / D-21 / D-22).
//!
//! The factory prefers the default [`MicrosandboxSandbox`](crate::MicrosandboxSandbox);
//! if the capability probe fails, the caller-injected [`BypassConsent`]
//! decides whether to fall through to [`HostExecSandbox`](crate::HostExecSandbox)
//! or return [`SandboxError::UserDeniedBypass`].
//!
//! Detection is cached process-lifetime in a `parking_lot::RwLock<Option<...>>`
//! so warm calls are sub-millisecond. The cache guard is never held across
//! `.await` (clippy `await_holding_lock = "deny"`).

use std::future::Future;
use std::time::Duration;

use futures::future::BoxFuture;
use helios_core::traits::Sandbox;
use parking_lot::RwLock;
use tokio_util::sync::CancellationToken;

use crate::config::{MicrosandboxConfig, SandboxConfig};
use crate::consent::BypassConsent;
use crate::error::SandboxError;
use crate::hostexec::HostExecSandbox;
use crate::microsandbox_backend::MicrosandboxSandbox;
use crate::unavailable::{SandboxUnavailable, reason};

/// Process-lifetime cache of the capability probe (D-22).
///
/// `RwLock<Option<...>>` (not `OnceCell`) because the test-only
/// [`reset_detect_cache`] needs to clear it between runs without an
/// `unsafe` knob.
static DETECT_CACHE: RwLock<Option<Result<(), SandboxUnavailable>>> = RwLock::new(None);

/// Capability-probe + consent-gated factory.
pub struct SandboxFactory;

impl SandboxFactory {
    /// Probe host capability. On success return [`MicrosandboxSandbox`];
    /// on failure consult `consent` — approve to construct
    /// [`HostExecSandbox`], deny to surface
    /// [`SandboxError::UserDeniedBypass`].
    ///
    /// `detect_cancel_token` is threaded into
    /// [`MicrosandboxSandbox::create_with_cancel`] so a caller-initiated
    /// cancel aborts the happy-path boot.
    ///
    /// # Errors
    ///
    /// - [`SandboxError::UserDeniedBypass`] when consent returns `false`.
    /// - [`SandboxError::MicrosandboxCreateFailed`] when the happy-path
    ///   boot fails after a successful probe.
    pub async fn detect_with<C: BypassConsent>(
        consent: &C,
        cfg: SandboxConfig,
        detect_cancel_token: CancellationToken,
    ) -> Result<Box<dyn Sandbox>, SandboxError> {
        let probe_result = probe_cached().await;
        match probe_result {
            Ok(()) => {
                let sb =
                    MicrosandboxSandbox::create_with_cancel(cfg.microsandbox, detect_cancel_token)
                        .await?;
                Ok(Box::new(sb))
            },
            Err(unavailable) => {
                if consent.ask(&unavailable).await {
                    let hs = HostExecSandbox::new(cfg.hostexec, unavailable.reason.clone())?;
                    Ok(Box::new(hs))
                } else {
                    Err(SandboxError::UserDeniedBypass)
                }
            },
        }
    }

    /// Test seam used by `factory_detect` integration tests. `probe` is a
    /// closure that returns a fresh future on each call so the cache test
    /// can assert the probe is polled at most once across two
    /// `detect_with_probe` invocations.
    ///
    /// `ms_ctor_fut` / `hostexec_ctor_fut` let tests swap the concrete
    /// constructors — the 06-02-06 test injects a `TaggedSandbox` that
    /// emits a sentinel event, and 06-02-08 injects a counter-incrementing
    /// ctor that MUST NOT fire on denial.
    #[cfg(any(test, feature = "dangerous-test-helpers"))]
    #[doc(hidden)]
    pub async fn detect_with_probe<C, PF, MF, HF>(
        consent: &C,
        probe: impl FnOnce() -> PF + Send,
        ms_ctor: impl FnOnce() -> MF + Send,
        hostexec_ctor: impl FnOnce(SandboxUnavailable) -> HF + Send,
    ) -> Result<Box<dyn Sandbox>, SandboxError>
    where
        C: BypassConsent,
        PF: Future<Output = Result<(), SandboxUnavailable>> + Send + 'static,
        MF: Future<Output = Result<Box<dyn Sandbox>, SandboxError>> + Send,
        HF: Future<Output = Result<Box<dyn Sandbox>, SandboxError>> + Send,
    {
        let probe_result = probe_cached_with(move || -> BoxFuture<'static, Result<(), SandboxUnavailable>> {
            Box::pin(probe())
        })
        .await;
        match probe_result {
            Ok(()) => ms_ctor().await,
            Err(unavailable) => {
                if consent.ask(&unavailable).await {
                    hostexec_ctor(unavailable).await
                } else {
                    Err(SandboxError::UserDeniedBypass)
                }
            },
        }
    }

    /// Clear the process-lifetime detection cache. Test-only; used by
    /// `factory::detect_cache_short_circuits` to establish a clean slate.
    #[cfg(any(test, feature = "dangerous-test-helpers"))]
    #[doc(hidden)]
    pub fn reset_detect_cache() {
        *DETECT_CACHE.write() = None;
    }
}

// --- Cache layer -----------------------------------------------------------

/// Production probe path — calls [`run_probe`] and caches the result.
///
/// Invariant: the `parking_lot` guard is never held across `.await`. Read
/// and write are scoped with explicit braces; probe runs lock-free.
async fn probe_cached() -> Result<(), SandboxUnavailable> {
    probe_cached_with(|| Box::pin(run_probe())).await
}

/// Inner cache layer generic over the probe future producer — shared
/// between the production `probe_cached` and the test-seam
/// `detect_with_probe` so both code paths hit the same cache semantics.
async fn probe_cached_with<F>(produce_probe: F) -> Result<(), SandboxUnavailable>
where
    F: FnOnce() -> BoxFuture<'static, Result<(), SandboxUnavailable>>,
{
    // Read path — guard scope is narrowed with `{ }` so the guard drops
    // BEFORE any `.await`. Satisfies `clippy::await_holding_lock`.
    let cached = { DETECT_CACHE.read().clone() };
    if let Some(r) = cached {
        return r;
    }

    // Cache miss — compute WITHOUT holding a lock.
    let fut = produce_probe();
    let r = fut.await;

    // Write path — narrow guard scope again.
    {
        *DETECT_CACHE.write() = Some(r.clone());
    }
    r
}

/// Actual host-capability probe (D-21).
///
/// Short-circuits on the first failure. Returns `Ok(())` only if the
/// target triple is supported, `/dev/kvm` is readable on Linux, and the
/// microsandbox capability smoke completes within 3 s.
async fn run_probe() -> Result<(), SandboxUnavailable> {
    // 1. Target-triple gate.
    if !(cfg!(target_os = "linux")
        || cfg!(all(target_os = "macos", target_arch = "aarch64")))
    {
        return Err(SandboxUnavailable::new(
            reason::NOT_LINUX_OR_APPLE_SILICON,
            format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
            None,
        ));
    }

    // 2. Linux KVM check.
    #[cfg(target_os = "linux")]
    {
        if std::fs::metadata("/dev/kvm").is_err() {
            return Err(SandboxUnavailable::new(
                reason::KVM_UNAVAILABLE,
                format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
                Some(false),
            ));
        }
    }

    // 3. Capability smoke — 3 s budget.
    // TODO(microsandbox-upstream-beta: 0.3): probe builds a minimal
    // sandbox + tears it down. Wrapped in tokio::time::timeout until
    // upstream exposes a boot-timeout knob on the builder.
    let cfg = MicrosandboxConfig {
        image: "alpine".into(),
        ..MicrosandboxConfig::default()
    };
    let probe_fut = async move {
        let cancel = CancellationToken::new();
        match MicrosandboxSandbox::create_with_cancel(cfg, cancel).await {
            Ok(sb) => {
                // Drop immediately — the Drop impl's `stop_and_wait` +
                // `remove_persisted` chain handles cleanup on its own
                // spawned task.
                drop(sb);
                Ok(())
            },
            Err(e) => Err(format!("{}:{e}", reason::MICROSANDBOX_CREATE_FAILED)),
        }
    };
    match tokio::time::timeout(Duration::from_secs(3), probe_fut).await {
        Ok(Ok(())) => Ok(()),
        Ok(Err(msg)) => Err(SandboxUnavailable::new(
            msg,
            format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
            None,
        )),
        Err(_elapsed) => Err(SandboxUnavailable::new(
            reason::CAPABILITY_PROBE_TIMEOUT,
            format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
            None,
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::{DETECT_CACHE, SandboxFactory};

    #[test]
    fn reset_detect_cache_clears_state() {
        // Prime -> reset -> confirm empty. Narrow guards — no await held.
        {
            *DETECT_CACHE.write() = Some(Ok(()));
        }
        SandboxFactory::reset_detect_cache();
        let cur = { DETECT_CACHE.read().clone() };
        assert!(cur.is_none(), "cache not cleared");
    }
}
