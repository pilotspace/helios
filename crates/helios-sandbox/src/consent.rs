//! Injectable consent surface asked before falling through to
//! [`crate::HostExecSandbox`].
//!
//! Three in-crate impls per CONTEXT D-19:
//! - [`AlwaysDeny`] — library-safe default.
//! - `AlwaysAllow` — test-only (cfg-gated on `test` or
//!   `dangerous-test-helpers` feature).
//! - [`StaticAllow`] — flag-driven (e.g., `helios eval --yes-bypass`)
//!   carrying a human-readable `reason` string for audit.
//!
//! `TerminalBypassConsent` (interactive prompt) lives in `helios-cli`
//! (Phase 8) — it's not in this crate because helios-sandbox must remain
//! IO-agnostic at the consent layer.

use async_trait::async_trait;

use crate::unavailable::SandboxUnavailable;

/// Ask the caller whether Helios should fall through to the bypass
/// `HostExecSandbox` when the preferred sandbox is unavailable.
///
/// Object-safe; the factory boundary (Phase 8 `helios-cli`) stores a
/// `Box<dyn BypassConsent>`. Hot-path callers stay generic.
#[async_trait]
pub trait BypassConsent: Send + Sync + 'static {
    /// Consult the consent sink. Return `true` to proceed with
    /// `HostExecSandbox`, `false` to surface
    /// [`crate::SandboxError::UserDeniedBypass`].
    async fn ask(&self, reason: &SandboxUnavailable) -> bool;
}

/// Library-safe default — denies every bypass.
#[derive(Clone, Copy, Debug, Default)]
pub struct AlwaysDeny;

#[async_trait]
impl BypassConsent for AlwaysDeny {
    async fn ask(&self, _reason: &SandboxUnavailable) -> bool {
        false
    }
}

/// Approves every bypass. **Test-only.** Cfg-gated on `test` OR the
/// `dangerous-test-helpers` feature so production builds cannot
/// accidentally construct it.
#[cfg(any(test, feature = "dangerous-test-helpers"))]
#[derive(Clone, Copy, Debug, Default)]
pub struct AlwaysAllow;

#[cfg(any(test, feature = "dangerous-test-helpers"))]
#[async_trait]
impl BypassConsent for AlwaysAllow {
    async fn ask(&self, _reason: &SandboxUnavailable) -> bool {
        true
    }
}

/// Non-interactive flag-driven approval (e.g., `helios eval --yes-bypass`).
/// Carries a human-readable `reason` string for audit logs.
#[derive(Clone, Debug)]
pub struct StaticAllow {
    reason: String,
}

impl StaticAllow {
    /// Construct a new `StaticAllow` carrying `reason` (e.g., the CLI flag
    /// text that triggered it).
    #[must_use]
    pub fn new(reason: impl Into<String>) -> Self {
        Self {
            reason: reason.into(),
        }
    }

    /// Inspect the reason text recorded at construction.
    #[must_use]
    pub fn reason(&self) -> &str {
        &self.reason
    }
}

#[async_trait]
impl BypassConsent for StaticAllow {
    async fn ask(&self, _reason: &SandboxUnavailable) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{AlwaysAllow, AlwaysDeny, BypassConsent, StaticAllow};
    use crate::unavailable::SandboxUnavailable;

    fn reason() -> SandboxUnavailable {
        SandboxUnavailable::new("kvm-unavailable", "linux-x86_64", Some(false))
    }

    #[tokio::test]
    async fn always_deny_returns_false() {
        let r = reason();
        assert!(!AlwaysDeny.ask(&r).await);
    }

    #[tokio::test]
    async fn always_allow_returns_true_in_test_config() {
        let r = reason();
        assert!(AlwaysAllow.ask(&r).await);
    }

    #[tokio::test]
    async fn static_allow_carries_reason() {
        let sa = StaticAllow::new("--yes-bypass");
        let r = reason();
        assert!(sa.ask(&r).await);
        assert_eq!(sa.reason(), "--yes-bypass");
    }

    #[test]
    fn trait_is_object_safe() {
        let _: Box<dyn BypassConsent> = Box::new(AlwaysDeny);
    }
}
