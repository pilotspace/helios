//! `SandboxError` — sandbox-layer error taxonomy.
//!
//! Every leaf carries a grep-able reason tag so downstream metrics / log
//! filters can count e.g. "user-denied-bypass" occurrences without parsing
//! free-form strings. `impl From<SandboxError> for helios_core::HeliosError`
//! maps into the existing `HeliosError::Sandbox(SandboxError(String))`
//! variant that helios-core declared in Phase 1.

use std::error::Error as StdError;

use helios_core::error::SandboxError as CoreSandboxError;
use thiserror::Error;

/// Sandbox-layer error taxonomy. See CONTEXT D-20 for reason tags.
#[derive(Debug, Error)]
pub enum SandboxError {
    /// Sandbox capability probe / detection failed — caller should consult
    /// [`crate::BypassConsent`] before proceeding.
    #[error("sandbox unavailable: {reason}")]
    Unavailable {
        /// Kebab-case reason prefix (see [`crate::unavailable::reason`]).
        reason: String,
    },
    /// Injected consent denied the bypass.
    #[error("user denied bypass consent")]
    UserDeniedBypass,
    /// `microsandbox::Sandbox::create` or `builder(...).build()` failed.
    #[error("microsandbox create failed: {source}")]
    MicrosandboxCreateFailed {
        /// Upstream error (boxed to avoid leaking the SDK type across the
        /// public surface).
        #[source]
        source: Box<dyn StdError + Send + Sync>,
    },
    /// `microsandbox` exec stream failed mid-run.
    #[error("microsandbox exec failed: {source}")]
    MicrosandboxExecFailed {
        /// Upstream error.
        #[source]
        source: Box<dyn StdError + Send + Sync>,
    },
    /// Wall-clock timeout exceeded during exec.
    #[error("exec wall-clock timeout ({timeout_ms} ms)")]
    Timeout {
        /// Configured timeout.
        timeout_ms: u64,
    },
    /// Exec was cancelled via [`tokio_util::sync::CancellationToken`].
    #[error("sandbox exec cancelled")]
    Cancelled,
    /// Path normalization rejected the cwd / arg as escaping the sandbox.
    #[error("path escape: {0}")]
    PathEscape(String),
    /// Backend does not support snapshot/restore (e.g., `CubeSandbox` v1,
    /// microsandbox v0.3).
    #[error("snapshot not supported by this backend")]
    SnapshotUnsupported,
    /// Capability smoke probe exceeded the 3 s budget.
    #[error("capability probe timed out")]
    CapabilityProbeTimeout,
}

impl From<SandboxError> for helios_core::HeliosError {
    fn from(e: SandboxError) -> Self {
        let tag = match &e {
            SandboxError::UserDeniedBypass => "user-denied-bypass",
            SandboxError::Timeout { .. } => "timeout",
            SandboxError::Cancelled => "cancelled",
            SandboxError::Unavailable { .. } => "unavailable",
            SandboxError::SnapshotUnsupported => "snapshot-unsupported",
            SandboxError::PathEscape(_) => "path-escape",
            SandboxError::CapabilityProbeTimeout => "capability-probe-timeout",
            SandboxError::MicrosandboxCreateFailed { .. } => "microsandbox-create-failed",
            SandboxError::MicrosandboxExecFailed { .. } => "microsandbox-exec-failed",
        };
        // helios_core::HeliosError::Sandbox wraps a struct
        // helios_core::error::SandboxError(pub String). Construct that
        // directly to preserve the reason tag + Display of the source error.
        helios_core::HeliosError::Sandbox(CoreSandboxError(format!("{tag}: {e}")))
    }
}

#[cfg(test)]
mod tests {
    use super::SandboxError;

    #[test]
    fn sandbox_error_into_helios_error() {
        let e: helios_core::HeliosError = SandboxError::UserDeniedBypass.into();
        // Maps to the Sandbox variant.
        assert!(matches!(e, helios_core::HeliosError::Sandbox(_)));
        let msg = e.to_string();
        assert!(
            msg.contains("user-denied-bypass"),
            "expected grep-tag in: {msg}"
        );
    }

    #[test]
    fn timeout_tag_preserved() {
        let e: helios_core::HeliosError = SandboxError::Timeout { timeout_ms: 5_000 }.into();
        let msg = e.to_string();
        assert!(msg.contains("timeout"), "expected timeout tag in: {msg}");
    }

    #[test]
    fn unavailable_tag_preserved() {
        let e: helios_core::HeliosError = SandboxError::Unavailable {
            reason: "kvm-unavailable".into(),
        }
        .into();
        let msg = e.to_string();
        assert!(
            msg.contains("unavailable"),
            "expected unavailable tag in: {msg}"
        );
    }
}
