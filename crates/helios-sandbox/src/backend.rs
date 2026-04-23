//! `SandboxBackend` enum placeholder — populated by 06-00-02.

/// Placeholder — populated in 06-00-02.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SandboxBackend {
    /// Default production backend (microsandbox 0.3 SDK).
    Microsandbox,
    /// Consent-gated bypass.
    HostExec,
}
