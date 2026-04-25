//! BYOK provider configuration store.
//!
//! Manages provider entries and their metadata. API keys live in
//! [`super::keychain::KeychainService`] only -- this store holds
//! a boolean `has_key` flag, never the key material itself.
//!
//! This is intentionally separate from `helios_provider::ProviderRegistry`,
//! which is the engine-level factory-by-Provider lookup. This store manages
//! user-facing BYOK configuration that feeds into building `ProviderRegistry`
//! instances.

// Task 2 implements the full ProviderConfigStore with TDD.
