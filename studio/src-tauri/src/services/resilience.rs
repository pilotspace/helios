//! Resilience layer re-exported from `helios-provider`.
//!
//! All types have moved to `helios_provider::resilience`. This shim keeps
//! existing `crate::services::resilience::*` import paths working without any
//! call-site changes in studio.

pub use helios_provider::resilience::*;
