//! `SandboxUnavailable` taxonomy placeholder — RED tests for 06-00-04.

/// Placeholder — populated in 06-00-04.
#[derive(Clone, Debug)]
pub struct SandboxUnavailable {
    _private: (),
}

#[cfg(test)]
mod tests {
    use super::reason;
    use super::SandboxUnavailable;

    #[test]
    fn reason_taxonomy_prefixes_stable() {
        assert_eq!(reason::NOT_LINUX_OR_APPLE_SILICON, "not-linux-or-apple-silicon");
        assert_eq!(reason::KVM_UNAVAILABLE, "kvm-unavailable");
        assert_eq!(reason::MICROSANDBOX_CREATE_FAILED, "microsandbox-create-failed");
        assert_eq!(reason::MICROSANDBOX_IMAGE_PULL_FAILED, "microsandbox-image-pull-failed");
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
