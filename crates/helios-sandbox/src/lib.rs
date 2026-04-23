#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![deny(clippy::await_holding_lock)]
#![warn(clippy::pedantic)]
#![allow(clippy::module_name_repetitions)]

//! `helios-sandbox` — multi-backend sandbox crate for Helios.
//!
//! # Three-impl architecture
//!
//! - [`MicrosandboxSandbox`] — default production path. Thin wrapper over the
//!   upstream `microsandbox` Rust SDK (beta, pinned 0.3). Runs on Linux+KVM
//!   or macOS+Apple-Silicon only. Populated by Plan 06-01. See the upstream
//!   repo at <https://github.com/superradcompany/microsandbox>.
//! - [`HostExecSandbox`] — consent-gated bypass for macOS-Intel, Windows, and
//!   KVM-less Linux. Never a silent fallback: reached only after the injected
//!   [`BypassConsent`] returns `true`. Emits a LOUD `tracing::warn!` on
//!   construction and on every run. Populated by Plan 06-02.
//! - `CubeSandbox` — reserved for v0.2.0 behind the `cube-sandbox-experimental`
//!   feature (off by default). Not compiled in v0.1.0-alpha.
//!
//! # Factory + consent
//!
//! [`SandboxFactory::detect_with`] capability-probes the host (target triple,
//! `/dev/kvm`, microsandbox boot smoke) and falls through to
//! [`HostExecSandbox`] only after the injected [`BypassConsent`] approves.
//! Three in-crate impls ship: [`AlwaysDeny`] (library-safe default),
//! `AlwaysAllow` (`#[cfg]`-gated for tests + `dangerous-test-helpers`), and
//! [`StaticAllow`] for non-interactive CLI flags (`--yes-bypass`).
//!
//! # Design references
//!
//! See `.planning/phases/06-sandbox-cubesandbox-day-0/06-CONTEXT.md` for the
//! locked decision register (D-01..D-33) and `.planning/REQUIREMENTS.md`
//! SAND-01..05 for acceptance criteria.

// Foundation modules (populated by 06-00-02/03/04).
pub mod backend;
pub mod config;
pub mod consent;
pub mod error;
pub mod unavailable;

// Backend implementation modules. Stubs landed by 06-00-01 so sibling
// downstream tasks (06-01/06-02) never contend on `lib.rs` — see
// `.planning/phases/06-sandbox-cubesandbox-day-0/06-TASK-GRAPH.md` §5 and §7.
pub mod factory;
pub mod hostexec;
pub mod microsandbox_backend;

// Re-exports — crate root surface.
pub use backend::SandboxBackend;
pub use config::{HostExecConfig, MicrosandboxConfig, NetworkPolicy, SandboxConfig};
pub use consent::{AlwaysDeny, BypassConsent, StaticAllow};
pub use error::SandboxError;
pub use factory::SandboxFactory;
pub use hostexec::HostExecSandbox;
pub use microsandbox_backend::MicrosandboxSandbox;
pub use unavailable::SandboxUnavailable;

#[cfg(any(test, feature = "dangerous-test-helpers"))]
pub use consent::AlwaysAllow;

#[cfg(test)]
mod tests {
    use super::{AlwaysDeny, SandboxBackend};

    #[test]
    fn crate_compiles() {
        // Construct the default consent sentinel — proves the re-export chain
        // compiles from the crate root.
        let _deny = AlwaysDeny;
        // Discriminants are distinct so the enum is not a unit alias.
        assert_ne!(
            SandboxBackend::Microsandbox as u8,
            SandboxBackend::HostExec as u8
        );
    }
}
