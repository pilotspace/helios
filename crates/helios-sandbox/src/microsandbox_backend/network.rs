//! `NetworkPolicy` → microsandbox preset mapping (D-30).
//!
//! v0.1.0-alpha ships only two presets (see [`crate::config::NetworkPolicy`]):
//!
//! - [`NetworkPolicy::None`]       → [`MicrosandboxBuilderLike::disable_network`]
//!   (maps to microsandbox's `NetworkPolicy::none()` — deny-all egress).
//! - [`NetworkPolicy::Full`]       → [`MicrosandboxBuilderLike::network_public_only`]
//!   (maps to microsandbox's `NetworkPolicy::public_only()` preset — the most
//!   permissive upstream exposes: allows public egress, blocks host loopback).
//!
//! **`Allowlist` is intentionally absent from the public API** (D-30):
//! microsandbox 0.3 exposes preset constructors + block-lists only; per-host
//! allow-rules are tracked for v0.2.0. Our exhaustive `match` in [`apply`]
//! would fail to compile if a third variant were added, surfacing the gap at
//! the type level.
//!
//! # Seam design
//!
//! [`MicrosandboxBuilderLike`] abstracts the slice of `microsandbox::SandboxBuilder`
//! we depend on (network presets + `secret_env`). Production wires the blanket
//! impl on `microsandbox::SandboxBuilder`; unit tests in
//! `tests/microsandbox_unit.rs` drive a `RecordingBuilder` that captures call
//! order and argument bytes.
//!
//! TODO(microsandbox-upstream-beta: 0.3): surface verified against 0.3.14
//! `sandbox/builder.rs`; revisit on each dep bump.

use crate::config::NetworkPolicy;

/// Abstract slice of the microsandbox `SandboxBuilder` surface we depend on.
///
/// Exposed at `pub(crate)` so unit tests in the sibling `tests/` directory
/// can implement it on a recorder without widening the crate's public API.
pub trait MicrosandboxBuilderLike: Sized {
    /// Apply the deny-all preset — maps to `NetworkPolicy::none()` upstream.
    #[must_use]
    fn disable_network(self) -> Self;
    /// Apply the `public_only` preset — allows public egress, blocks loopback.
    #[must_use]
    fn network_public_only(self) -> Self;
    /// Scoped-secret binding (D-32) — name/value pair visible only when the
    /// process dials `host`.
    #[must_use]
    fn secret_env(self, name: &str, value: &str, host: &str) -> Self;
}

/// Apply a Helios [`NetworkPolicy`] to a builder-like.
///
/// Exhaustive match — adding a variant would fail to compile, forcing the
/// planner to revisit D-30 before expanding the public API.
pub fn apply<B: MicrosandboxBuilderLike>(builder: B, policy: &NetworkPolicy) -> B {
    match policy {
        NetworkPolicy::None => builder.disable_network(),
        NetworkPolicy::Full => builder.network_public_only(),
    }
}

// Production blanket impl on the real SDK builder.
//
// TODO(microsandbox-upstream-beta: 0.3): `SandboxBuilder` lives at
// `microsandbox::sandbox::SandboxBuilder`; crate root does not re-export it.
// `NetworkBuilder` sits at `microsandbox::sandbox::NetworkBuilder`.
impl MicrosandboxBuilderLike for microsandbox::sandbox::SandboxBuilder {
    fn disable_network(self) -> Self {
        // TODO(microsandbox-upstream-beta: 0.3): verified against 0.3.14.
        microsandbox::sandbox::SandboxBuilder::disable_network(self)
    }

    fn network_public_only(self) -> Self {
        // TODO(microsandbox-upstream-beta: 0.3): verified against 0.3.14 —
        // `NetworkBuilder::policy` takes a `NetworkPolicy` by value. The
        // closure's parameter type (microsandbox_network::builder::NetworkBuilder)
        // is not re-exported at the `microsandbox` crate root; inference
        // picks it up from the `SandboxBuilder::network` bound.
        self.network(|n| n.policy(microsandbox::NetworkPolicy::public_only()))
    }

    fn secret_env(self, name: &str, value: &str, host: &str) -> Self {
        // TODO(microsandbox-upstream-beta: 0.3): verified against 0.3.14;
        // `.secret_env` is gated on upstream feature `net` (default-on).
        microsandbox::sandbox::SandboxBuilder::secret_env(self, name, value, host)
    }
}

#[cfg(test)]
mod tests {
    use super::{MicrosandboxBuilderLike, NetworkPolicy, apply};

    /// In-module exhaustive variant check — proves at compile time that the
    /// public API contains only `None` and `Full` (D-30).
    #[test]
    fn exhaustive_variant_list_is_none_plus_full() {
        let p = NetworkPolicy::default();
        let tag = match p {
            NetworkPolicy::None => "none",
            NetworkPolicy::Full => "full",
        };
        assert_eq!(tag, "none");
    }

    /// Minimal recorder impl so the mapping logic is testable at the unit
    /// level without pulling in the external `tests/` seam.
    #[derive(Default)]
    struct Rec {
        calls: Vec<&'static str>,
    }
    impl MicrosandboxBuilderLike for Rec {
        fn disable_network(mut self) -> Self {
            self.calls.push("disable_network");
            self
        }
        fn network_public_only(mut self) -> Self {
            self.calls.push("network_public_only");
            self
        }
        fn secret_env(mut self, _name: &str, _value: &str, _host: &str) -> Self {
            self.calls.push("secret_env");
            self
        }
    }

    #[test]
    fn apply_none_maps_to_disable_network() {
        let r = apply(Rec::default(), &NetworkPolicy::None);
        assert_eq!(r.calls, vec!["disable_network"]);
    }

    #[test]
    fn apply_full_maps_to_public_only() {
        let r = apply(Rec::default(), &NetworkPolicy::Full);
        assert_eq!(r.calls, vec!["network_public_only"]);
    }
}
