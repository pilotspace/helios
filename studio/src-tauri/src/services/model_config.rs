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

use helios_core::model::Provider;
use serde::{Deserialize, Serialize};

/// Cost tier for display in the model picker UI.
///
/// Maps to visual indicators (badges, colors) on the frontend.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum CostTier {
    /// Lightweight / cheap models (e.g., Haiku, GPT-4.1-mini).
    Light,
    /// Mid-range models (e.g., Sonnet, GPT-4.1).
    Medium,
    /// Expensive / frontier models (e.g., Opus, o3).
    Heavy,
}

/// Provider kind: cloud (API key required) or local (endpoint URL only).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum ProviderKind {
    /// Cloud provider requiring an API key.
    Cloud,
    /// Local inference server requiring only an endpoint URL.
    Local,
}

/// Provider status in the BYOK registry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum ProviderStatus {
    /// Provider is configured and operational.
    Active,
    /// Provider encountered an error (e.g., invalid key, unreachable endpoint).
    Error,
    /// Provider is intentionally disabled by the user.
    Disabled,
    /// Provider has not been configured yet (default state).
    Unconfigured,
}

/// Model metadata for the picker UI.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct ModelInfo {
    /// Unique model identifier (e.g., `"claude-opus-4"`).
    pub id: String,
    /// Human-readable display name (e.g., `"Claude Opus 4"`).
    pub name: String,
    /// Short descriptor (e.g., `"Powerful"`, `"Fast"`, `"Balanced"`).
    pub descriptor: String,
    /// Cost tier for visual badge display.
    pub cost_tier: CostTier,
    /// Context window size in tokens.
    pub context_window: u32,
    /// Whether the model supports vision/image input.
    pub supports_vision: bool,
    /// Whether the model supports tool use.
    pub supports_tools: bool,
}

/// Newtype wrapper around [`Provider`] that implements [`specta::Type`].
///
/// `helios-core` is a pure crate without specta dependency. This newtype
/// bridges the gap so [`ProviderEntry`] can derive `specta::Type` while
/// the core `Provider` enum stays specta-free.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct StudioProvider(pub Provider);

impl From<Provider> for StudioProvider {
    fn from(p: Provider) -> Self {
        Self(p)
    }
}

impl From<StudioProvider> for Provider {
    fn from(sp: StudioProvider) -> Self {
        sp.0
    }
}

impl specta::Type for StudioProvider {
    fn inline(
        _type_map: &mut specta::TypeCollection,
        _generics: specta::Generics,
    ) -> specta::datatype::DataType {
        // Expose as a simple string enum to TypeScript.
        // The variants match Provider's serde rename_all = "lowercase".
        specta::datatype::DataType::Enum(specta::datatype::EnumType {
            name: std::borrow::Cow::Borrowed("StudioProvider"),
            sid: None,
            repr: specta::datatype::EnumRepr::External,
            skip_bigint_checks: false,
            variants: vec![
                (
                    std::borrow::Cow::Borrowed("anthropic"),
                    specta::datatype::EnumVariant {
                        skip: false,
                        docs: std::borrow::Cow::Borrowed(""),
                        deprecated: None,
                        inner: specta::datatype::EnumVariants::Unit,
                    },
                ),
                (
                    std::borrow::Cow::Borrowed("openai"),
                    specta::datatype::EnumVariant {
                        skip: false,
                        docs: std::borrow::Cow::Borrowed(""),
                        deprecated: None,
                        inner: specta::datatype::EnumVariants::Unit,
                    },
                ),
                (
                    std::borrow::Cow::Borrowed("gemini"),
                    specta::datatype::EnumVariant {
                        skip: false,
                        docs: std::borrow::Cow::Borrowed(""),
                        deprecated: None,
                        inner: specta::datatype::EnumVariants::Unit,
                    },
                ),
                (
                    std::borrow::Cow::Borrowed("azure_openai"),
                    specta::datatype::EnumVariant {
                        skip: false,
                        docs: std::borrow::Cow::Borrowed(""),
                        deprecated: None,
                        inner: specta::datatype::EnumVariants::Unit,
                    },
                ),
                (
                    std::borrow::Cow::Borrowed("bedrock"),
                    specta::datatype::EnumVariant {
                        skip: false,
                        docs: std::borrow::Cow::Borrowed(""),
                        deprecated: None,
                        inner: specta::datatype::EnumVariants::Unit,
                    },
                ),
                (
                    std::borrow::Cow::Borrowed("ollama"),
                    specta::datatype::EnumVariant {
                        skip: false,
                        docs: std::borrow::Cow::Borrowed(""),
                        deprecated: None,
                        inner: specta::datatype::EnumVariants::Unit,
                    },
                ),
                (
                    std::borrow::Cow::Borrowed("vllm"),
                    specta::datatype::EnumVariant {
                        skip: false,
                        docs: std::borrow::Cow::Borrowed(""),
                        deprecated: None,
                        inner: specta::datatype::EnumVariants::Unit,
                    },
                ),
                (
                    std::borrow::Cow::Borrowed("lmstudio"),
                    specta::datatype::EnumVariant {
                        skip: false,
                        docs: std::borrow::Cow::Borrowed(""),
                        deprecated: None,
                        inner: specta::datatype::EnumVariants::Unit,
                    },
                ),
                (
                    std::borrow::Cow::Borrowed("mock"),
                    specta::datatype::EnumVariant {
                        skip: false,
                        docs: std::borrow::Cow::Borrowed(""),
                        deprecated: None,
                        inner: specta::datatype::EnumVariants::Unit,
                    },
                ),
                (
                    std::borrow::Cow::Borrowed("custom"),
                    specta::datatype::EnumVariant {
                        skip: false,
                        docs: std::borrow::Cow::Borrowed(""),
                        deprecated: None,
                        inner: specta::datatype::EnumVariants::Unit,
                    },
                ),
            ],
            generics: vec![],
        })
    }
}

/// A registered provider with its models and status.
///
/// The `has_key` field is a boolean flag -- the actual key material
/// lives exclusively in [`super::keychain::KeychainService`] and never
/// crosses IPC to the frontend (threat T-05-04).
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct ProviderEntry {
    /// Unique identifier (e.g., `"anthropic"`, `"ollama"`).
    pub id: String,
    /// Human-readable display name (e.g., `"Anthropic"`, `"Ollama"`).
    pub name: String,
    /// Underlying provider identity.
    pub provider: StudioProvider,
    /// Cloud vs. local classification.
    pub kind: ProviderKind,
    /// Current operational status.
    pub status: ProviderStatus,
    /// Optional endpoint URL (required for local providers, optional override for cloud).
    pub endpoint: Option<String>,
    /// Known models available from this provider.
    pub models: Vec<ModelInfo>,
    /// Whether the OS keychain has a key stored for this provider.
    /// Never the actual key itself (threat T-05-04).
    pub has_key: bool,
}

/// BYOK provider configuration store.
///
/// Manages provider entries and their metadata. API keys live in
/// [`super::keychain::KeychainService`] only -- this store holds
/// a boolean `has_key` flag, never the key material itself.
///
/// This is intentionally separate from `helios_provider::ProviderRegistry`,
/// which is the engine-level factory-by-Provider lookup. This store manages
/// user-facing BYOK configuration that feeds into building `ProviderRegistry`
/// instances.
#[derive(Debug)]
pub struct ProviderConfigStore {
    entries: Vec<ProviderEntry>,
}

// Implementation intentionally empty for TDD RED phase.
// Tests below define the expected behavior; implementation follows in GREEN.

#[cfg(test)]
mod tests {
    use super::*;
    use helios_core::model::Provider;

    #[test]
    fn test_default_providers_has_8_entries() {
        let store = ProviderConfigStore::new();
        assert_eq!(
            store.list().len(),
            8,
            "default store must have exactly 8 providers (5 cloud + 3 local)"
        );
    }

    #[test]
    fn test_all_cloud_providers_have_known_models() {
        let store = ProviderConfigStore::new();
        let cloud_providers: Vec<&ProviderEntry> = store
            .list()
            .iter()
            .filter(|e| e.kind == ProviderKind::Cloud)
            .collect();

        assert_eq!(cloud_providers.len(), 5, "expected 5 cloud providers");
        for entry in &cloud_providers {
            assert!(
                !entry.models.is_empty(),
                "cloud provider '{}' must have pre-populated models",
                entry.id
            );
            // Each model must have a valid cost tier
            for model in &entry.models {
                assert!(
                    matches!(model.cost_tier, CostTier::Light | CostTier::Medium | CostTier::Heavy),
                    "model '{}' in provider '{}' has invalid cost tier",
                    model.id,
                    entry.id
                );
            }
        }
    }

    #[test]
    fn test_local_providers_start_with_empty_models_and_unconfigured() {
        let store = ProviderConfigStore::new();
        let local_providers: Vec<&ProviderEntry> = store
            .list()
            .iter()
            .filter(|e| e.kind == ProviderKind::Local)
            .collect();

        assert_eq!(local_providers.len(), 3, "expected 3 local providers");
        for entry in &local_providers {
            assert!(
                entry.models.is_empty(),
                "local provider '{}' must start with empty models list",
                entry.id
            );
            assert_eq!(
                entry.status,
                ProviderStatus::Unconfigured,
                "local provider '{}' must start Unconfigured",
                entry.id
            );
        }
    }

    #[test]
    fn test_update_status_changes_entry() {
        let mut store = ProviderConfigStore::new();
        store.update_status("anthropic", ProviderStatus::Active);
        let entry = store.get("anthropic").expect("anthropic must exist");
        assert_eq!(entry.status, ProviderStatus::Active);

        store.update_status("anthropic", ProviderStatus::Error);
        let entry = store.get("anthropic").expect("anthropic must exist");
        assert_eq!(entry.status, ProviderStatus::Error);
    }

    #[test]
    fn test_all_active_models_returns_only_from_active_providers() {
        let mut store = ProviderConfigStore::new();
        // Initially all Unconfigured -- no active models
        let active = store.all_active_models();
        assert!(
            active.is_empty(),
            "no active models when all providers are Unconfigured"
        );

        // Activate anthropic
        store.update_status("anthropic", ProviderStatus::Active);
        let active = store.all_active_models();
        assert!(
            !active.is_empty(),
            "anthropic is Active and has models; should return them"
        );
        for (provider_id, _model) in &active {
            assert_eq!(
                provider_id, "anthropic",
                "only anthropic is Active"
            );
        }
    }

    #[test]
    fn test_set_has_key_updates_flag() {
        let mut store = ProviderConfigStore::new();
        // Initially no key
        let entry = store.get("openai").expect("openai must exist");
        assert!(!entry.has_key, "initially has_key must be false");

        store.set_has_key("openai", true);
        let entry = store.get("openai").expect("openai must exist");
        assert!(entry.has_key, "has_key must be true after set_has_key(true)");

        store.set_has_key("openai", false);
        let entry = store.get("openai").expect("openai must exist");
        assert!(!entry.has_key, "has_key must be false after set_has_key(false)");
    }

    #[test]
    fn test_set_endpoint_updates_entry() {
        let mut store = ProviderConfigStore::new();
        let entry = store.get("ollama").expect("ollama must exist");
        assert!(entry.endpoint.is_none(), "initially endpoint should be None");

        store.set_endpoint("ollama", "http://localhost:11434".to_string());
        let entry = store.get("ollama").expect("ollama must exist");
        assert_eq!(
            entry.endpoint.as_deref(),
            Some("http://localhost:11434"),
            "endpoint must be set after set_endpoint"
        );
    }

    #[test]
    fn test_provider_entries_have_correct_provider_mapping() {
        let store = ProviderConfigStore::new();
        // Verify specific providers are present with correct Provider enum mapping
        let anthropic = store.get("anthropic").expect("anthropic must exist");
        assert_eq!(anthropic.provider.0, Provider::Anthropic);
        assert_eq!(anthropic.kind, ProviderKind::Cloud);

        let ollama = store.get("ollama").expect("ollama must exist");
        assert_eq!(ollama.provider.0, Provider::Ollama);
        assert_eq!(ollama.kind, ProviderKind::Local);
    }
}
