//! `BypassConsent` placeholder — RED tests for 06-00-03.

use async_trait::async_trait;

use crate::unavailable::SandboxUnavailable;

/// Placeholder — populated in 06-00-03.
#[async_trait]
pub trait BypassConsent: Send + Sync + 'static {
    /// Ask whether to proceed with the bypass path given `reason`.
    async fn ask(&self, reason: &SandboxUnavailable) -> bool;
}

/// Placeholder — populated in 06-00-03.
#[derive(Clone, Copy, Debug, Default)]
pub struct AlwaysDeny;

#[async_trait]
impl BypassConsent for AlwaysDeny {
    async fn ask(&self, _reason: &SandboxUnavailable) -> bool {
        false
    }
}

/// Placeholder — populated in 06-00-03.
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

/// Placeholder — populated in 06-00-03.
#[derive(Clone, Debug, Default)]
pub struct StaticAllow {
    _private: (),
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
