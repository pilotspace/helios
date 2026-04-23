//! `BypassConsent` trait + impl placeholders — populated by 06-00-03.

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
