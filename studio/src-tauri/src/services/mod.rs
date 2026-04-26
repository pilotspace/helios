//! Backend service modules for Helios Studio.
//!
//! - [`agent`]: Agent services (checkpoints, permissions, cost tracking, spend cap).
//! - [`keychain`]: OS-native secure credential storage wrapper.
//! - [`memory`]: Project-scoped memory service with bi-temporal entries.
//! - [`model_config`]: BYOK provider configuration store with model catalogs.

pub mod agent;
pub mod keychain;
pub mod memory;
pub mod model_config;
pub mod resilience;
