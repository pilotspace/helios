//! `SandboxConfig` + `NetworkPolicy` + `HostExecConfig` + `MicrosandboxConfig`
//! placeholders — populated by 06-00-04.

/// Placeholder — populated in 06-00-04.
#[derive(Clone, Debug, Default)]
pub struct SandboxConfig {
    _private: (),
}

/// Placeholder — populated in 06-00-04.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum NetworkPolicy {
    /// Deny-all egress.
    #[default]
    None,
    /// Full egress (public-only preset).
    Full,
}

/// Placeholder — populated in 06-00-04.
#[derive(Clone, Debug, Default)]
pub struct HostExecConfig {
    _private: (),
}

/// Placeholder — populated in 06-00-04.
#[derive(Clone, Debug, Default)]
pub struct MicrosandboxConfig {
    _private: (),
}
