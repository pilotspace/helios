//! `SandboxBackend` enum placeholder — tests-first RED for 06-00-02.
//!
//! The impl block below is intentionally absent; the `tests::` module below
//! exercises the final API (serde snake_case, Display, feature-gated
//! variants) so the RED commit fails to compile until 06-00-02 GREEN lands.

/// Placeholder — populated in 06-00-02.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SandboxBackend {
    /// Default production backend (microsandbox 0.3 SDK).
    Microsandbox,
    /// Consent-gated bypass.
    HostExec,
}

#[cfg(test)]
mod tests {
    use super::SandboxBackend;

    #[test]
    fn variants_live_under_default_features() {
        assert!(matches!(SandboxBackend::Microsandbox, SandboxBackend::Microsandbox));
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
        // Serde serializes snake_case and round-trips.
        let s = serde_json::to_string(&SandboxBackend::Microsandbox)
            .expect("serialize Microsandbox");
        assert_eq!(s, "\"microsandbox\"");
        let back: SandboxBackend =
            serde_json::from_str(&s).expect("deserialize Microsandbox");
        assert_eq!(back, SandboxBackend::Microsandbox);

        let s2 = serde_json::to_string(&SandboxBackend::HostExec).expect("serialize HostExec");
        assert_eq!(s2, "\"host_exec\"");
        let back2: SandboxBackend = serde_json::from_str(&s2).expect("deserialize HostExec");
        assert_eq!(back2, SandboxBackend::HostExec);
    }
}
