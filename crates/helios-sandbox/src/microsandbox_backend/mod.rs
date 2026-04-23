//! Microsandbox-backed [`Sandbox`](helios_core::Sandbox) impl.
//!
//! # SDK facts (probed against `microsandbox 0.3.14` source)
//!
//! - `microsandbox::Sandbox::builder(name) -> SandboxBuilder` (public via
//!   `microsandbox::sandbox::SandboxBuilder`; not re-exported at crate root
//!   but reachable through the `pub mod sandbox` module).
//! - `SandboxBuilder::cpus(count: u8)` — Helios `cpu_quota: Option<u32>` is
//!   clamped `(1..=255) as u8`.
//! - `SandboxBuilder::memory(impl Into<Mebibytes>)` — `u64` implements
//!   `Into<Mebibytes>` upstream (`microsandbox_utils::size::Mebibytes`).
//! - `SandboxBuilder::secret_env(env, value, host)`,
//!   `SandboxBuilder::network(|n| ...)`, and
//!   `SandboxBuilder::disable_network()` are gated on upstream feature
//!   `"net"`, which is **in default features** (v0.3.14 `Cargo.toml`).
//!   Helios does not override `default-features`; do not do so without
//!   re-auditing this module.
//! - `Sandbox::exec_stream_with(cmd, |e| e.args(..).timeout(Duration))` is
//!   the streaming entry point; `ExecOptionsBuilder::timeout(Duration)`
//!   satisfies D-31's SDK-native path — no `tokio::time::timeout` wrapper
//!   needed around the drain loop. See 06-01-03.
//! - `ExecEvent` has four variants in 0.3.14: `Started { pid }`,
//!   `Stdout(Bytes)`, `Stderr(Bytes)`, `Exited { code }`. Our translator
//!   synthesizes its own `SandboxEvent::Started` before drain (distinct
//!   from the SDK's `ExecEvent::Started` which falls into the `_ => {}`
//!   default arm per RESEARCH §3.5 gotcha #5).
//! - `Sandbox::stop_and_wait(&self) -> MicrosandboxResult<ExitStatus>` —
//!   `&self`. OK for Drop.
//! - `Sandbox::remove_persisted(self) -> MicrosandboxResult<()>` —
//!   **consumes `self` by value**. This is why `inner` is
//!   `Option<microsandbox::Sandbox>` (not `Arc<Sandbox>`): Drop `take`s the
//!   sandbox and moves it into a spawned task so `remove_persisted` can
//!   consume it after `stop_and_wait` resolves. Rule-3 deviation from the
//!   plan's `Arc<Sandbox>` pseudocode; preserves D-33 behavior exactly.
//! - `MicrosandboxError: std::error::Error + Send + Sync` (verified via
//!   `thiserror`-backed enum upstream) — safe to box into
//!   `SandboxError::MicrosandboxCreateFailed { source: Box<dyn ...> }`.
//!
//! Plan 06-01-01 lands the constructor + builder plumbing. 06-01-02..06
//! layer translator, streaming exec, cancel/timeout, network mapping,
//! `secret_env` seam, and Drop chain on top.

// Internal submodules — `pub` so the integration-tests binary (which is a
// separate crate target) can drive the translator seam without a real
// microVM. Consumers of the public `helios-sandbox` API should NOT depend on
// these paths — they are crate-internal plumbing.
#[doc(hidden)]
pub mod network;
#[doc(hidden)]
pub mod translate;

use helios_core::traits::SandboxEvent;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::config::MicrosandboxConfig;
use crate::error::SandboxError;

/// Synthesize `SandboxEvent::Started` — the upstream SDK emits its own
/// `ExecEvent::Started { pid }` but our canonical
/// [`helios_core::traits::SandboxEvent`] has no `pid` field, so 06-01-02
/// synthesizes the Helios `Started` BEFORE the drain task spawns. The
/// SDK's `Started` then falls into the translator's `_ => {}` default arm.
///
/// 06-01-03 replaces the standalone helper with inline synthesis inside
/// the `Sandbox::exec` trait impl; this helper exists so 06-01-02 can
/// ship the synthesis site without depending on 06-01-03's trait landing.
#[allow(dead_code)] // consumed by the `Sandbox` trait impl landing in 06-01-03.
pub(crate) async fn send_started(tx: &mpsc::Sender<SandboxEvent>) -> bool {
    // TODO(microsandbox-upstream-beta: 0.3): SDK emits ExecEvent::Started
    // { pid }; we synthesize SandboxEvent::Started (no pid) separately and
    // ignore the SDK variant in translate::drain_handle.
    tx.send(SandboxEvent::Started).await.is_ok()
}

/// Microsandbox-backed sandbox wrapper.
///
/// Wraps the upstream `microsandbox::Sandbox` (0.3). See module docs for the
/// SDK-fact probe that motivates the field shape — in particular, why
/// `inner` is `Option<Sandbox>` and not `Arc<Sandbox>`.
// Fields below carry `#[allow(dead_code)]` until 06-01-03/06 consume them —
// 06-01-03 reads `inner` / `default_timeout_ms` / `cancel` inside the
// `Sandbox` trait impl; 06-01-06 takes `inner` + reads `name` in `Drop`.
#[allow(dead_code)]
pub struct MicrosandboxSandbox {
    /// `Some` until `Drop` takes it; `take`n into a spawned task for the
    /// `stop_and_wait` + `remove_persisted` (consumes `self`) chain per
    /// CONTEXT D-33.
    pub(crate) inner: Option<microsandbox::Sandbox>,
    /// Per-exec wall-clock default when `SandboxLimits::wall_timeout_ms == 0`.
    /// Populated by 06-01-01; consumed by 06-01-03.
    pub(crate) default_timeout_ms: u64,
    /// Unique `helios-<uuid>` name (CONTEXT D-05).
    pub(crate) name: String,
    /// Cancel-token plumbing — committed per-revision-iter-2 signature. Used
    /// by the exec trait impl landing in 06-01-03.
    pub(crate) cancel: CancellationToken,
}

impl MicrosandboxSandbox {
    /// Construct a `MicrosandboxSandbox` with the caller-threaded
    /// cancellation token.
    ///
    /// This is the **primary constructor** (D-31, revision iter 2) used by
    /// `SandboxFactory` which threads a per-session token through every
    /// sandbox. Use [`Self::create`] for ad-hoc callers that want a fresh
    /// token.
    ///
    /// # Errors
    ///
    /// Returns [`SandboxError::MicrosandboxCreateFailed`] wrapping the
    /// upstream error on any construction failure (image pull, libkrun boot,
    /// capability gate). The caller holds the boxed source for diagnostics.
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
            // Clamp into `u8` range (1..=255) — lossless after clamp.
            let clamped = u8::try_from(c.clamp(1, u32::from(u8::MAX))).unwrap_or(u8::MAX);
            b = b.cpus(clamped);
        }
        if cfg.memory_mb > 0 {
            // TODO(microsandbox-upstream-beta: 0.3): `Mebibytes: From<u32>`
            // (not `u64`) in 0.3.14; clamp to `u32::MAX` MiB (~4 TiB) before
            // calling `.memory(..)`. Overflow is theoretical at host scale.
            let mib = u32::try_from(cfg.memory_mb).unwrap_or(u32::MAX);
            b = b.memory(mib);
        }
        for (k, v) in &cfg.env {
            b = b.env(k, v);
        }
        // D-32: scoped-secret bindings pulled forward into v1.
        for s in &cfg.secret_env {
            // TODO(microsandbox-upstream-beta: 0.3): .secret_env is
            // `#[cfg(feature = "net")]` — relies on default features.
            b = b.secret_env(&s.name, &s.value, &s.host);
        }
        // NetworkPolicy mapping lives in `network::apply` (06-01-04). Until
        // that task lands we default to SDK-default networking (public_only
        // via the builder's zero-config path). 06-01-04 replaces this with
        // the explicit preset mapping (D-30).

        // TODO(microsandbox-upstream-beta: 0.3): .create() is attached mode
        // — auto-stops on parent-process exit. Drop chain below is graceful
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
    /// Prefer [`Self::create_with_cancel`] in production paths so the
    /// session-scoped token cascades into the sandbox's cancel plumbing.
    ///
    /// # Errors
    ///
    /// Propagates [`SandboxError::MicrosandboxCreateFailed`] from
    /// [`Self::create_with_cancel`].
    pub async fn create(cfg: MicrosandboxConfig) -> Result<Self, SandboxError> {
        Self::create_with_cancel(cfg, CancellationToken::new()).await
    }
}

#[cfg(test)]
mod tests {
    use super::MicrosandboxSandbox;

    #[test]
    fn constructor_signatures_resolve() {
        // Compile-only assertion — proves the struct and constructor
        // signatures exist at the expected paths. Actual creation requires
        // a microVM host and lives in the gated integration test (06-01-07).
        fn assert_create_sig(_: impl Fn(
            crate::config::MicrosandboxConfig,
        )
            -> std::pin::Pin<
                Box<
                    dyn std::future::Future<
                            Output = Result<MicrosandboxSandbox, crate::error::SandboxError>,
                        >,
                >,
            >) {
        }
        assert_create_sig(|cfg| Box::pin(MicrosandboxSandbox::create(cfg)));
    }
}
