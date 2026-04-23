//! `SandboxBackend` — multi-backend selector enum.
//!
//! Per CONTEXT D-01: v0.1.0-alpha ships `Microsandbox` (default) + `HostExec`
//! (bypass). `CubeSandbox`, `Firecracker`, `Docker`, and `E2BCloud` variants
//! are declared behind off-by-default features so the enum surface is stable
//! across the v0.2.0 backend rollout without downstream breakage.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Which sandbox implementation the factory constructed (or should construct).
///
/// # Feature gates
///
/// The reserved variants (`CubeSandbox`, `Firecracker`, `Docker`, `E2BCloud`)
/// are compiled out under default features — enabling them today only
/// future-proofs the enum shape; the corresponding `Sandbox` impls land in
/// v0.2.0+. See `.planning/phases/06-sandbox-cubesandbox-day-0/06-CONTEXT.md`
/// D-01.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SandboxBackend {
    /// Default production backend — microsandbox 0.3 SDK, libkrun-backed
    /// microVM. Linux+KVM or macOS+Apple-Silicon only.
    Microsandbox,
    /// Consent-gated bypass — direct `tokio::process::Command` exec, NO
    /// isolation. Reached only after [`crate::BypassConsent::ask`] approves.
    HostExec,
    /// Reserved for v0.2.0 `CubeSandbox` HTTP-client backend.
    #[cfg(feature = "cube-sandbox-experimental")]
    CubeSandbox,
    /// Reserved for v0.2.0+ Firecracker backend.
    #[cfg(feature = "firecracker")]
    Firecracker,
    /// Reserved for v0.2.0+ Docker backend.
    #[cfg(feature = "docker-backend")]
    Docker,
    /// Reserved for v0.2.0+ E2B-cloud backend.
    #[cfg(feature = "e2b-cloud")]
    E2BCloud,
}

impl fmt::Display for SandboxBackend {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            SandboxBackend::Microsandbox => "microsandbox",
            SandboxBackend::HostExec => "host-exec",
            #[cfg(feature = "cube-sandbox-experimental")]
            SandboxBackend::CubeSandbox => "cube-sandbox",
            #[cfg(feature = "firecracker")]
            SandboxBackend::Firecracker => "firecracker",
            #[cfg(feature = "docker-backend")]
            SandboxBackend::Docker => "docker",
            #[cfg(feature = "e2b-cloud")]
            SandboxBackend::E2BCloud => "e2b-cloud",
        };
        f.write_str(s)
    }
}

#[cfg(test)]
mod tests {
    use super::SandboxBackend;

    #[test]
    fn variants_live_under_default_features() {
        assert!(matches!(
            SandboxBackend::Microsandbox,
            SandboxBackend::Microsandbox
        ));
        assert!(matches!(SandboxBackend::HostExec, SandboxBackend::HostExec));
    }

    #[cfg(feature = "cube-sandbox-experimental")]
    #[test]
    fn reserved_variants_compile_behind_flags() {
        let v = SandboxBackend::CubeSandbox;
        assert!(matches!(v, SandboxBackend::CubeSandbox));
    }

    #[test]
    fn backend_is_display_debug_serde() {
        // Display renders kebab-case.
        assert_eq!(format!("{}", SandboxBackend::Microsandbox), "microsandbox");
        assert_eq!(format!("{}", SandboxBackend::HostExec), "host-exec");
        // Debug is derived and non-empty.
        assert!(!format!("{:?}", SandboxBackend::Microsandbox).is_empty());
        // Serde serializes snake_case and round-trips.
        let s =
            serde_json::to_string(&SandboxBackend::Microsandbox).expect("serialize Microsandbox");
        assert_eq!(s, "\"microsandbox\"");
        let back: SandboxBackend = serde_json::from_str(&s).expect("deserialize Microsandbox");
        assert_eq!(back, SandboxBackend::Microsandbox);

        let s2 = serde_json::to_string(&SandboxBackend::HostExec).expect("serialize HostExec");
        assert_eq!(s2, "\"host_exec\"");
        let back2: SandboxBackend = serde_json::from_str(&s2).expect("deserialize HostExec");
        assert_eq!(back2, SandboxBackend::HostExec);
    }
}
