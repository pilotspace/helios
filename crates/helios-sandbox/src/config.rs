//! `SandboxConfig` + `NetworkPolicy` + `HostExecConfig` + `MicrosandboxConfig`
//! placeholders — RED tests for 06-00-04.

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

#[cfg(test)]
mod tests {
    use super::{HostExecConfig, MicrosandboxConfig, NetworkPolicy, SecretEnvBinding};

    #[test]
    fn network_policy_presets_only() {
        // Exhaustive match — adding `Allowlist` would fail compile (D-30).
        let p = NetworkPolicy::default();
        let tag = match p {
            NetworkPolicy::None => "none",
            NetworkPolicy::Full => "full",
        };
        assert_eq!(tag, "none");
        let j_none = serde_json::to_string(&NetworkPolicy::None).expect("ser none");
        let j_full = serde_json::to_string(&NetworkPolicy::Full).expect("ser full");
        assert_eq!(j_none, "\"none\"");
        assert_eq!(j_full, "\"full\"");
    }

    #[test]
    fn host_exec_config_defaults() {
        let c = HostExecConfig::default();
        assert!(c.extra_allowlist.is_empty());
        assert_eq!(c.wall_timeout_ms, 60_000);
    }

    #[test]
    fn microsandbox_config_secret_env_shape() {
        let c = MicrosandboxConfig::default();
        assert!(c.secret_env.is_empty());
        let b = SecretEnvBinding {
            name: "OPENAI_API_KEY".into(),
            value: "sk-test".into(),
            host: "api.openai.com".into(),
        };
        let j = serde_json::to_string(&b).expect("serialize SecretEnvBinding");
        let back: SecretEnvBinding = serde_json::from_str(&j).expect("deserialize");
        assert_eq!(back.name, "OPENAI_API_KEY");
        assert_eq!(back.value, "sk-test");
        assert_eq!(back.host, "api.openai.com");
    }
}
