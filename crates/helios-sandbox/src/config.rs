//! Sandbox configuration structs.
//!
//! Per CONTEXT D-30/D-32: [`NetworkPolicy`] ships presets only
//! (`None` / `Full`) — microsandbox 0.3 has no per-host allow-list API, so
//! an `Allowlist` variant would misrepresent backend capability. Revisit in
//! v0.2.0 once upstream exposes allow-rules. [`MicrosandboxConfig`] reserves
//! `secret_env: Vec<SecretEnvBinding>` now so Plan 06-01 wires the 0.3 SDK
//! `.secret_env(name, value, host)` builder through without touching the
//! field list.

use serde::{Deserialize, Serialize};

/// Network egress policy.
///
/// v0.1.0-alpha preset set (D-30): `None` maps to microsandbox 0.3's
/// `NetworkPolicy::none()` (deny-all) and `Full` maps to
/// `NetworkPolicy::public_only()` (the most permissive preset the SDK
/// exposes — allows public egress, blocks host-loopback). Per-host
/// allow-lists are tracked for v0.2.0.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetworkPolicy {
    /// Deny-all egress.
    #[default]
    None,
    /// Full egress via microsandbox's `public_only` preset.
    Full,
}

/// Per-sandbox microsandbox configuration captured at `Sandbox::create` time.
///
/// `cpu_quota` is carried here, not on `helios_core::traits::SandboxLimits`
/// (which is per-exec). `secret_env` (D-32) reserves space for Plan 06-01 to
/// wire microsandbox 0.3's `.secret_env(name, value, host)` builder.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MicrosandboxConfig {
    /// Image reference, e.g. `"alpine"` / `"python:3.12"`.
    pub image: String,
    /// Memory cap in MiB. `0` means backend default.
    pub memory_mb: u64,
    /// Integer vCPUs. `None` means backend default.
    pub cpu_quota: Option<u32>,
    /// Environment overlay.
    pub env: Vec<(String, String)>,
    /// Network egress policy.
    pub network: NetworkPolicy,
    /// Wall-timeout used when `SandboxLimits::wall_timeout_ms == 0`.
    pub default_wall_timeout_ms: u64,
    /// Scoped-secret bindings (D-32).
    pub secret_env: Vec<SecretEnvBinding>,
}

/// microsandbox 0.3 scoped-secret binding — a `name` + `value` pair that is
/// only visible in the sandbox when the process dials `host`.
///
/// Propagated to the microVM via the
/// [`MicrosandboxBuilderLike::secret_env`](crate::microsandbox_backend::network::MicrosandboxBuilderLike::secret_env)
/// seam (Plan 06-01-05, D-32). The seam's `RecordingBuilder` unit test
/// (`micro_wrapper::secret_env_builds`) asserts each binding reaches the
/// builder with exact (name, value, host) bytes in insertion order.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SecretEnvBinding {
    /// Environment-variable name (e.g. `"OPENAI_API_KEY"`).
    pub name: String,
    /// Secret value. Treat as confidential; never log.
    pub value: String,
    /// Host the secret is bound to (e.g. `"api.openai.com"`).
    pub host: String,
}

/// `HostExecSandbox` configuration (D-15 / D-16).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HostExecConfig {
    /// Additional env-var names appended to the default allowlist (D-15).
    pub extra_allowlist: Vec<String>,
    /// Wall-clock timeout in ms. Default: `60_000`.
    pub wall_timeout_ms: u64,
}

impl Default for HostExecConfig {
    fn default() -> Self {
        Self {
            extra_allowlist: Vec::new(),
            wall_timeout_ms: 60_000,
        }
    }
}

/// Top-level selector consumed by `SandboxFactory::detect_with`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SandboxConfig {
    /// Config for the default microsandbox backend.
    pub microsandbox: MicrosandboxConfig,
    /// Config for the bypass `HostExecSandbox`.
    pub hostexec: HostExecConfig,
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
