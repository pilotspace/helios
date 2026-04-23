//! `SandboxUnavailable` — taxonomy consumed by [`crate::BypassConsent::ask`].
//!
//! The [`reason`] module exposes kebab-case `&'static str` constants for the
//! six stable prefixes enumerated in CONTEXT D-20. Keep these literals in
//! sync with CONTEXT; downstream metrics / log filters grep on the exact
//! prefix strings.

use std::time::Instant;

use serde::{Deserialize, Serialize};

/// Grep-able kebab-case reason prefixes. See CONTEXT D-20.
pub mod reason {
    /// Host is not Linux and not macOS+Apple-Silicon — microsandbox cannot run.
    pub const NOT_LINUX_OR_APPLE_SILICON: &str = "not-linux-or-apple-silicon";
    /// Linux host lacks `/dev/kvm` readable access.
    pub const KVM_UNAVAILABLE: &str = "kvm-unavailable";
    /// `microsandbox::Sandbox::builder(...).create().await` failed.
    pub const MICROSANDBOX_CREATE_FAILED: &str = "microsandbox-create-failed";
    /// Image pull step inside microsandbox failed (network / registry).
    pub const MICROSANDBOX_IMAGE_PULL_FAILED: &str = "microsandbox-image-pull-failed";
    /// The 3 s capability-probe budget was exceeded.
    pub const CAPABILITY_PROBE_TIMEOUT: &str = "capability-probe-timeout";
    /// The build has microsandbox compiled out (e.g., `--no-default-features`
    /// with `cube-sandbox-experimental` also off).
    pub const FEATURE_DISABLED: &str = "feature-disabled";
}

/// Structured diagnostics for a failed sandbox capability probe.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SandboxUnavailable {
    /// Kebab-case reason. Must start with one of the [`reason`] prefixes.
    pub reason: String,
    /// Host descriptor, e.g. `"linux-x86_64"`, `"macos-aarch64"`, `"windows"`.
    pub platform: String,
    /// `Some(true)`/`Some(false)` on Linux after probing `/dev/kvm`; `None`
    /// on macOS / Windows where the probe is not meaningful.
    pub kvm_available: Option<bool>,
    /// When the probe was recorded. Not serialized (wall-clock Instant is
    /// not `Serialize`); deserialization restores `Instant::now()`.
    #[serde(skip, default = "Instant::now")]
    pub probed_at: Instant,
}

impl SandboxUnavailable {
    /// Construct a new diagnostic. `reason` is typically one of the
    /// [`reason`] constants (or a suffixed `"microsandbox-create-failed: <err>"`
    /// per D-20).
    #[must_use]
    pub fn new(
        reason: impl Into<String>,
        platform: impl Into<String>,
        kvm_available: Option<bool>,
    ) -> Self {
        Self {
            reason: reason.into(),
            platform: platform.into(),
            kvm_available,
            probed_at: Instant::now(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{SandboxUnavailable, reason};

    #[test]
    fn reason_taxonomy_prefixes_stable() {
        assert_eq!(
            reason::NOT_LINUX_OR_APPLE_SILICON,
            "not-linux-or-apple-silicon"
        );
        assert_eq!(reason::KVM_UNAVAILABLE, "kvm-unavailable");
        assert_eq!(
            reason::MICROSANDBOX_CREATE_FAILED,
            "microsandbox-create-failed"
        );
        assert_eq!(
            reason::MICROSANDBOX_IMAGE_PULL_FAILED,
            "microsandbox-image-pull-failed"
        );
        assert_eq!(reason::CAPABILITY_PROBE_TIMEOUT, "capability-probe-timeout");
        assert_eq!(reason::FEATURE_DISABLED, "feature-disabled");
    }

    #[test]
    fn round_trip_serde() {
        let u = SandboxUnavailable::new("kvm-unavailable", "linux-x86_64", Some(false));
        let j = serde_json::to_string(&u).expect("serialize");
        let back: SandboxUnavailable = serde_json::from_str(&j).expect("deserialize");
        assert_eq!(back.reason, "kvm-unavailable");
        assert_eq!(back.platform, "linux-x86_64");
        assert_eq!(back.kvm_available, Some(false));
    }
}
