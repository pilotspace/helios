//! Microsandbox-backed [`Sandbox`](helios_core::Sandbox) impl.
//!
//! # SDK facts (probed against `microsandbox 0.3.14` source)
//!
//! - `microsandbox::Sandbox::builder(name) -> SandboxBuilder` (public via
//!   `microsandbox::sandbox::SandboxBuilder`; not re-exported at crate root
//!   but reachable through the `pub mod sandbox` module).
//! - `SandboxBuilder::cpus(count: u8)` — Helios `cpu_quota: Option<u32>` is
//!   clamped `(1..=255) as u8`.
//! - `SandboxBuilder::memory(impl Into<Mebibytes>)` — `u32` implements
//!   `Into<Mebibytes>` upstream (`microsandbox_utils::size::Mebibytes`).
//! - `SandboxBuilder::secret_env(env, value, host)`,
//!   `SandboxBuilder::network(|n| ...)`, and
//!   `SandboxBuilder::disable_network()` are gated on upstream feature
//!   `"net"`, which is **in default features** (v0.3.14 `Cargo.toml`).
//! - `Sandbox::exec_stream_with(cmd, |e| e.args(..).timeout(Duration))` is
//!   the streaming entry point; **HOWEVER**, `exec_stream_inner` in 0.3.14
//!   destructures `timeout: _` — the streaming path SILENTLY IGNORES the
//!   native `.timeout` setter. D-31's belt-and-suspenders posture is the
//!   correct reading: we set `.timeout` on the builder (future-proof) AND
//!   wrap the drain loop in `tokio::time::timeout` for actual enforcement.
//!   TODO tag flags the upstream bug so we can drop the wrapper once fixed.
//! - `ExecEvent` has four variants in 0.3.14: `Started { pid }`,
//!   `Stdout(Bytes)`, `Stderr(Bytes)`, `Exited { code }`.
//! - `Sandbox::stop_and_wait(&self) -> MicrosandboxResult<ExitStatus>`.
//! - `Sandbox::remove_persisted(self) -> MicrosandboxResult<()>` —
//!   **consumes `self` by value**. This is why `inner` is
//!   `Option<microsandbox::Sandbox>` (not `Arc<Sandbox>`): Drop `take`s the
//!   sandbox and moves it into a spawned task so `remove_persisted` can
//!   consume it after `stop_and_wait` resolves. Rule-3 deviation from the
//!   plan's `Arc<Sandbox>` pseudocode; preserves D-33 behavior exactly.
//!
//! Plan 06-01-01 lands the constructor + builder plumbing. 06-01-02..06
//! layer translator, streaming exec, cancel/timeout, network mapping,
//! `secret_env` seam, and Drop chain on top.

#[doc(hidden)]
pub mod lifecycle;
#[doc(hidden)]
pub mod network;
#[doc(hidden)]
pub mod translate;

pub use lifecycle::{SandboxLifecycleLike, drop_chain};

use std::time::Duration;

use async_trait::async_trait;
use futures::stream::BoxStream;
use helios_core::error::HeliosResult;
use helios_core::traits::{Sandbox, SandboxCommand, SandboxEvent, SandboxLimits, SnapshotHandle};
use tokio::sync::mpsc;
use tokio::time::Instant;
use tokio_stream::wrappers::ReceiverStream;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::config::MicrosandboxConfig;
use crate::error::SandboxError;
use crate::microsandbox_backend::network::MicrosandboxBuilderLike;
use crate::microsandbox_backend::translate::{DrainOutcome, HandleRx, drain_handle};

/// Fresh cancel-token factory used by the [`MicrosandboxSandbox::create`]
/// convenience shim. Extracted so unit tests can assert the shim produces
/// distinct un-cancelled tokens without booting a microVM.
#[doc(hidden)]
#[must_use]
pub fn fresh_cancel_token() -> CancellationToken {
    CancellationToken::new()
}

/// Microsandbox-backed sandbox wrapper.
pub struct MicrosandboxSandbox {
    /// `Some` until `Drop` takes it (06-01-06).
    #[allow(dead_code)]
    pub(crate) inner: Option<microsandbox::Sandbox>,
    /// Per-exec wall-clock default when `SandboxLimits::wall_timeout_ms == 0`.
    pub(crate) default_timeout_ms: u64,
    /// Unique `helios-<uuid>` name (CONTEXT D-05). 06-01-06 reads this in `Drop`.
    #[allow(dead_code)]
    pub(crate) name: String,
    /// Cancel-token plumbing — committed per-revision-iter-2 signature.
    pub(crate) cancel: CancellationToken,
}

impl MicrosandboxSandbox {
    /// Construct a `MicrosandboxSandbox` with the caller-threaded
    /// cancellation token.
    ///
    /// # Errors
    ///
    /// Returns [`SandboxError::MicrosandboxCreateFailed`] wrapping the
    /// upstream error on any construction failure.
    pub async fn create_with_cancel(
        cfg: MicrosandboxConfig,
        cancel: CancellationToken,
    ) -> Result<Self, SandboxError> {
        let name = format!("helios-{}", Uuid::new_v4());

        // TODO(microsandbox-upstream-beta: 0.3): builder surface verified
        // against 0.3.14 source; bump check required on every dep bump.
        let mut b = microsandbox::Sandbox::builder(&name).image(cfg.image.as_str());

        if let Some(c) = cfg.cpu_quota {
            // TODO(microsandbox-upstream-beta: 0.3): SDK takes `u8`; Helios
            // config carries `u32` for forward-compat. Clamp to `[1, 255]`.
            let clamped = u8::try_from(c.clamp(1, u32::from(u8::MAX))).unwrap_or(u8::MAX);
            b = b.cpus(clamped);
        }
        if cfg.memory_mb > 0 {
            // TODO(microsandbox-upstream-beta: 0.3): `Mebibytes: From<u32>`
            // (not `u64`) in 0.3.14; clamp to `u32::MAX` MiB before calling.
            let mib = u32::try_from(cfg.memory_mb).unwrap_or(u32::MAX);
            b = b.memory(mib);
        }
        for (k, v) in &cfg.env {
            b = b.env(k, v);
        }
        // D-32: scoped-secret bindings pulled forward into v1. Routed
        // through the `MicrosandboxBuilderLike` seam so unit tests can
        // intercept call order + exact arg bytes without booting a microVM.
        for s in &cfg.secret_env {
            // TODO(microsandbox-upstream-beta: 0.3): .secret_env is
            // `#[cfg(feature = "net")]` — relies on default features.
            b = MicrosandboxBuilderLike::secret_env(b, &s.name, &s.value, &s.host);
        }
        // D-30: NetworkPolicy mapping via the seam — presets only.
        b = self::network::apply(b, &cfg.network);

        // TODO(microsandbox-upstream-beta: 0.3): .create() is attached mode
        // — auto-stops on parent-process exit. Drop chain is graceful
        // shutdown, not leak prevention (D-33).
        let sb = b
            .create()
            .await
            .map_err(|e| SandboxError::MicrosandboxCreateFailed {
                source: Box::new(e),
            })?;

        let default_timeout_ms = if cfg.default_wall_timeout_ms == 0 {
            60_000
        } else {
            cfg.default_wall_timeout_ms
        };

        Ok(Self {
            inner: Some(sb),
            default_timeout_ms,
            name,
            cancel,
        })
    }

    /// Convenience constructor — uses a fresh [`CancellationToken`].
    ///
    /// # Errors
    ///
    /// Propagates [`SandboxError::MicrosandboxCreateFailed`] from
    /// [`Self::create_with_cancel`].
    pub async fn create(cfg: MicrosandboxConfig) -> Result<Self, SandboxError> {
        Self::create_with_cancel(cfg, tokio_util::sync::CancellationToken::new()).await
    }
}

// --- Stream-exec orchestrator ------------------------------------------------
//
// Extracted into a free `pub(crate)` function so unit tests can drive the
// timeout + cancel + drain cascade against a `FakeHandle: HandleRx` without
// booting a real microVM. The `Sandbox::exec` trait impl below is a thin
// adapter that constructs a real `ExecHandle` via `exec_stream_with` and
// forwards into this helper.
//
// # Cancel cascade (D-08)
//
// `handle` is taken **by value** so that when this function returns, it
// drops — and dropping `microsandbox::ExecHandle` cascades into aborting the
// child process inside the microVM. Tests verify this by attaching a `Drop`
// counter to `FakeHandle`.

/// Drive `handle` to completion, emitting translated events on `tx`.
///
/// Returns when any of:
/// - `handle` yields `Exited` — `Finished` already emitted by `drain_handle`.
/// - `cancel` is cancelled — handle drops; no synthetic terminator.
/// - `timeout` elapses — emits synthetic `Finished { exit_code: -1,
///   wall_ms: timeout_ms }` terminator.
///
/// The `biased` select modifier guarantees cancellation wins over a
/// racing new event from the handle.
#[doc(hidden)]
pub async fn run_stream_exec<H>(
    mut handle: H,
    tx: mpsc::Sender<SandboxEvent>,
    cancel: CancellationToken,
    timeout: Duration,
) where
    H: HandleRx + Send,
{
    let start = Instant::now();

    // Scope the drain future so its `&mut handle` borrow is released
    // before we move `handle` below.
    let outcome_opt = {
        let drain = drain_handle(&mut handle, &tx, start);
        tokio::pin!(drain);
        // biased: cancellation is always checked first so a spammy exec
        // stream cannot starve a cancel signal.
        tokio::select! {
            biased;
            () = cancel.cancelled() => None,
            wrapped = tokio::time::timeout(timeout, &mut drain) => Some(wrapped),
        }
    };

    match outcome_opt {
        None => {
            // Cancelled — explicit drop for clarity (function-return drop
            // would do the same). D-08: handle drop aborts the microVM child.
            drop(handle);
        },
        Some(Ok(DrainOutcome::Exited)) => {
            // Finished already emitted by drain_handle.
            drop(handle);
        },
        Some(Ok(DrainOutcome::StreamEnded)) => {
            let wall_ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
            let _ = tx
                .send(SandboxEvent::Finished {
                    exit_code: -1,
                    wall_ms,
                })
                .await;
            drop(handle);
        },
        Some(Ok(DrainOutcome::ChannelClosed)) => {
            // Receiver dropped mid-drain — nothing to emit.
            drop(handle);
        },
        Some(Err(_elapsed)) => {
            // Wrapper timeout elapsed — native `.timeout` on
            // exec_stream_with is ignored in 0.3.14, so this is the real
            // enforcement path. Synthesize a -1 terminator with the
            // configured timeout_ms as wall_ms.
            let timeout_ms = u64::try_from(timeout.as_millis()).unwrap_or(u64::MAX);
            let _ = tx
                .send(SandboxEvent::Finished {
                    exit_code: -1,
                    wall_ms: timeout_ms,
                })
                .await;
            drop(handle);
        },
    }
}

#[async_trait]
impl Sandbox for MicrosandboxSandbox {
    async fn exec(
        &self,
        cmd: SandboxCommand,
        limits: SandboxLimits,
    ) -> HeliosResult<BoxStream<'static, SandboxEvent>> {
        let timeout_ms = if limits.wall_timeout_ms > 0 {
            limits.wall_timeout_ms
        } else {
            self.default_timeout_ms
        };
        let timeout = Duration::from_millis(timeout_ms);

        let (tx, rx) = mpsc::channel::<SandboxEvent>(256);

        // Synthesize Started BEFORE spawning drain — RESEARCH §3.5 gotcha #6.
        if tx.send(SandboxEvent::Started).await.is_err() {
            return Ok(Box::pin(ReceiverStream::new(rx)));
        }

        // Construct the exec handle via the streaming builder variant.
        // TODO(microsandbox-upstream-beta: 0.3): migrate to native .timeout
        // on exec_stream_with once upstream honors it in the streaming path
        // (currently verified: exec_with YES / exec_stream_with NO — the
        // inner destructure drops the field). Wrapper tokio::time::timeout
        // in `run_stream_exec` is the enforcement path until then.
        let Some(inner) = self.inner.as_ref() else {
            let _ = tx
                .send(SandboxEvent::Finished {
                    exit_code: -1,
                    wall_ms: 0,
                })
                .await;
            return Ok(Box::pin(ReceiverStream::new(rx)));
        };
        let args: Vec<String> = cmd.args.clone();
        let env: Vec<(String, String)> = cmd.env.clone();
        let cwd = cmd.cwd.clone();
        let cmd_str = cmd.cmd.clone();

        let handle_res = inner
            .exec_stream_with(cmd_str, |mut e| {
                e = e.args(args.iter().map(String::as_str));
                for (k, v) in &env {
                    e = e.env(k, v);
                }
                if let Some(p) = &cwd
                    && let Some(s) = p.to_str()
                {
                    e = e.cwd(s);
                }
                e.timeout(timeout)
            })
            .await;

        let handle = match handle_res {
            Ok(h) => h,
            Err(e) => {
                tracing::warn!(error = %e, "microsandbox exec_stream_with failed");
                let _ = tx
                    .send(SandboxEvent::Finished {
                        exit_code: -1,
                        wall_ms: 0,
                    })
                    .await;
                return Ok(Box::pin(ReceiverStream::new(rx)));
            },
        };

        let cancel = self.cancel.clone();
        tokio::spawn(run_stream_exec(handle, tx, cancel, timeout));

        Ok(Box::pin(ReceiverStream::new(rx)))
    }

    async fn snapshot(&self) -> HeliosResult<SnapshotHandle> {
        Err(SandboxError::SnapshotUnsupported.into())
    }

    async fn restore(&self, _handle: &SnapshotHandle) -> HeliosResult<()> {
        Err(SandboxError::SnapshotUnsupported.into())
    }
}

impl Drop for MicrosandboxSandbox {
    /// D-33 graceful-shutdown drop chain.
    ///
    /// `.create()` is attached mode — the VM is already torn down on
    /// parent-process exit, so this is about clean exit codes + DB-record
    /// cleanup, not leak prevention. We `take()` the inner sandbox out of
    /// the `Option` and hand it to [`lifecycle::drop_chain`] on a spawned
    /// task so `Drop` never blocks the caller and never panics.
    fn drop(&mut self) {
        if let Some(inner) = self.inner.take() {
            let name = self.name.clone();
            // Spawn only if a tokio runtime is available; silently skip if
            // the sandbox is being dropped outside a runtime (test cleanup,
            // panic unwind). The attached-mode auto-stop is our safety net.
            if let Ok(handle) = tokio::runtime::Handle::try_current() {
                handle.spawn(lifecycle::drop_chain(inner, name));
            } else {
                tracing::debug!(
                    name = %name,
                    "Drop outside tokio runtime — relying on attached-mode auto-stop"
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{MicrosandboxSandbox, fresh_cancel_token};

    #[test]
    fn constructor_signatures_resolve() {
        // Compile-only assertion — proves the struct and constructor
        // signatures exist at the expected paths. Actual creation requires
        // a microVM host and lives in the gated integration test (06-01-07).
        fn assert_create_sig(
            _: impl Fn(
                crate::config::MicrosandboxConfig,
            ) -> std::pin::Pin<
                Box<
                    dyn std::future::Future<
                            Output = Result<MicrosandboxSandbox, crate::error::SandboxError>,
                        >,
                >,
            >,
        ) {
        }
        assert_create_sig(|cfg| Box::pin(MicrosandboxSandbox::create(cfg)));
    }

    #[test]
    fn fresh_cancel_token_returns_uncancelled() {
        let a = fresh_cancel_token();
        let b = fresh_cancel_token();
        assert!(!a.is_cancelled());
        assert!(!b.is_cancelled());
        a.cancel();
        assert!(a.is_cancelled());
        assert!(!b.is_cancelled());
    }
}
