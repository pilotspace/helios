//! Backend service modules for Helios Studio.
//!
//! - [`keychain`]: OS-native secure credential storage wrapper.
//! - [`model_config`]: BYOK provider configuration store with model catalogs.

pub mod keychain;
pub mod model_config;
pub mod resilience;
