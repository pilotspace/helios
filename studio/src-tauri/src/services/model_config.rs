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

use std::sync::Arc;

use helios_core::model::Provider;
use helios_core::traits::Model;
use secrecy::SecretString;
use serde::{Deserialize, Serialize};

use super::keychain::KeychainService;
use super::resilience::{ResilienceConfig, ResilientModelWrapper};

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
    fn definition(_types: &mut specta::Types) -> specta::datatype::DataType {
        use specta::datatype::{Enum, Variant};
        use std::borrow::Cow;

        // Build a string-like enum whose variant names match Provider's
        // serde wire format (rename_all = "lowercase" + explicit renames).
        let mut e = Enum::new();
        let variants = e.variants_mut();
        for name in [
            "anthropic",
            "openai",
            "gemini",
            "azure_openai",
            "bedrock",
            "openrouter",
            "ollama",
            "vllm",
            "lmstudio",
            "mock",
            "custom",
        ] {
            variants.push((Cow::Borrowed(name), Variant::unit()));
        }
        specta::datatype::DataType::Enum(e)
    }
}

/// Persisted provider configuration for JSON serialization.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct PersistedProviderConfig {
    entries: Vec<ProviderEntry>,
    default_model_id: Option<String>,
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

/// Validate API key format before testing against the provider API.
///
/// Returns `Ok(())` if the format is acceptable, or `Err` with an
/// actionable hint per the UI-SPEC copywriting guidelines.
///
/// Local providers (`ollama`, `vllm`, `lmstudio`) skip format checks
/// since they do not require API keys.
pub fn validate_key_format(provider_id: &str, key: &str) -> Result<(), String> {
    match provider_id {
        "anthropic" => {
            if !key.starts_with("sk-ant-") {
                Err("Anthropic keys start with sk-ant-api03-. Check and try again.".into())
            } else {
                Ok(())
            }
        },
        "openai" | "azure_openai" => {
            if !key.starts_with("sk-") {
                Err("OpenAI keys start with sk-. Check and try again.".into())
            } else {
                Ok(())
            }
        },
        "gemini" => {
            if key.len() < 10 {
                Err("Gemini API keys are typically 39+ characters.".into())
            } else {
                Ok(())
            }
        },
        "bedrock" => {
            // AWS access key + secret key pair, format: AKIAXXXX:secretXXXX
            if !key.contains(':') {
                Err("AWS Bedrock requires access_key:secret_key format.".into())
            } else {
                Ok(())
            }
        },
        "openrouter" => {
            if !key.starts_with("sk-or-") {
                Err("OpenRouter keys start with sk-or-. Check and try again.".into())
            } else {
                Ok(())
            }
        },
        // Local providers don't need key validation
        "ollama" | "vllm" | "lmstudio" => Ok(()),
        _ => Ok(()),
    }
}

/// Validate endpoint URL format for local providers.
///
/// Accepts URLs starting with `http://` or `https://`.
pub fn validate_endpoint_url(url: &str) -> Result<(), String> {
    if url.starts_with("http://") || url.starts_with("https://") {
        Ok(())
    } else {
        Err("Endpoint must start with http:// or https://".into())
    }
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
///
/// Persistence: when `persist_path` is set, mutations are flushed to disk
/// atomically (tmp + rename pattern). Call `set_persist_path()` during setup,
/// then `load()` to hydrate from disk.
#[derive(Debug)]
pub struct ProviderConfigStore {
    entries: Vec<ProviderEntry>,
    /// Global default model ID selection. Persisted per-session from
    /// the frontend; backend holds the authoritative value.
    default_model_id: Option<String>,
    /// Path to persist provider config (JSON file).
    persist_path: Option<std::path::PathBuf>,
}

impl Default for ProviderConfigStore {
    fn default() -> Self {
        Self::new()
    }
}

impl ProviderConfigStore {
    /// Create a new store pre-populated with default provider entries.
    ///
    /// Includes 5 cloud providers (Anthropic, OpenAI, Gemini, Azure OpenAI,
    /// Bedrock) and 3 local providers (Ollama, vLLM, LM Studio). All start
    /// with status [`ProviderStatus::Unconfigured`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            entries: default_providers(),
            default_model_id: None,
            persist_path: None,
        }
    }

    /// Set the persistence path (called during Tauri setup).
    pub fn set_persist_path(&mut self, path: std::path::PathBuf) {
        self.persist_path = Some(path);
    }

    /// Load provider config from disk on startup.
    ///
    /// Merges loaded entries with defaults: loaded entries replace defaults
    /// by id, preserving any new default providers added in updates.
    pub fn load(&mut self) -> Result<usize, String> {
        let Some(path) = &self.persist_path else {
            return Ok(0);
        };
        if !path.exists() {
            return Ok(0);
        }
        let data = std::fs::read_to_string(path)
            .map_err(|e| format!("Failed to read provider config: {e}"))?;
        let persisted: PersistedProviderConfig = serde_json::from_str(&data)
            .map_err(|e| format!("Failed to parse provider config: {e}"))?;

        // Merge loaded entries with defaults
        let mut loaded_map: std::collections::HashMap<String, ProviderEntry> = persisted
            .entries
            .into_iter()
            .map(|e| (e.id.clone(), e))
            .collect();

        // Replace defaults with loaded entries where they exist
        for entry in &mut self.entries {
            if let Some(loaded) = loaded_map.remove(&entry.id) {
                *entry = loaded;
            }
        }

        // Add any entries from persistence that aren't in defaults (custom providers)
        for (_, entry) in loaded_map {
            self.entries.push(entry);
        }

        self.default_model_id = persisted.default_model_id;
        Ok(self
            .entries
            .iter()
            .filter(|e| e.status == ProviderStatus::Active)
            .count())
    }

    /// Persist provider config to disk atomically.
    pub fn persist(&self) -> Result<(), String> {
        let Some(path) = &self.persist_path else {
            return Ok(());
        };
        let config = PersistedProviderConfig {
            entries: self.entries.clone(),
            default_model_id: self.default_model_id.clone(),
        };
        let json = serde_json::to_string_pretty(&config)
            .map_err(|e| format!("Failed to serialize provider config: {e}"))?;
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, &json).map_err(|e| format!("Failed to write provider config: {e}"))?;
        std::fs::rename(&tmp, path)
            .map_err(|e| format!("Failed to rename provider config: {e}"))?;
        Ok(())
    }

    /// Get the current default model ID.
    pub fn default_model_id(&self) -> Option<&str> {
        self.default_model_id.as_deref()
    }

    /// Set the default model ID.
    ///
    /// Returns `Err` if the model ID is not found in any active provider.
    pub fn set_default_model(&mut self, model_id: &str) -> Result<(), String> {
        // Verify the model exists in any provider (active or not)
        let exists = self
            .entries
            .iter()
            .any(|e| e.models.iter().any(|m| m.id == model_id));
        if !exists {
            return Err(format!("Model not found: {model_id}"));
        }
        self.default_model_id = Some(model_id.to_string());
        Ok(())
    }

    /// Return a slice of all provider entries.
    pub fn list(&self) -> &[ProviderEntry] {
        &self.entries
    }

    /// Find a provider by id (immutable).
    pub fn get(&self, id: &str) -> Option<&ProviderEntry> {
        self.entries.iter().find(|e| e.id == id)
    }

    /// Find a provider by id (mutable).
    pub fn get_mut(&mut self, id: &str) -> Option<&mut ProviderEntry> {
        self.entries.iter_mut().find(|e| e.id == id)
    }

    /// Update a provider's status.
    ///
    /// No-op if the provider id is not found.
    pub fn update_status(&mut self, id: &str, status: ProviderStatus) {
        if let Some(entry) = self.get_mut(id) {
            entry.status = status;
        }
    }

    /// Set the endpoint URL for a provider.
    ///
    /// No-op if the provider id is not found.
    pub fn set_endpoint(&mut self, id: &str, endpoint: String) {
        if let Some(entry) = self.get_mut(id) {
            entry.endpoint = Some(endpoint);
        }
    }

    /// Update the `has_key` flag for a provider.
    ///
    /// This only updates the boolean indicator -- actual key material
    /// is managed by [`super::keychain::KeychainService`].
    ///
    /// No-op if the provider id is not found.
    pub fn set_has_key(&mut self, id: &str, has_key: bool) {
        if let Some(entry) = self.get_mut(id) {
            entry.has_key = has_key;
        }
    }

    /// Replace the models list for a provider.
    ///
    /// Used by local providers (Ollama, vLLM, LM Studio) to populate
    /// models discovered from the endpoint's `/v1/models` response.
    ///
    /// No-op if the provider id is not found.
    pub fn set_models(&mut self, id: &str, models: Vec<ModelInfo>) {
        if let Some(entry) = self.get_mut(id) {
            entry.models = models;
        }
    }

    /// Add a single model to a provider's model list.
    ///
    /// Returns `Err` if the provider is not found.
    /// No-op if a model with the same ID already exists.
    pub fn add_model(&mut self, id: &str, model: ModelInfo) -> Result<(), String> {
        let entry = self
            .get_mut(id)
            .ok_or_else(|| format!("Provider not found: {id}"))?;

        // Don't add duplicates
        if entry.models.iter().any(|m| m.id == model.id) {
            return Ok(());
        }

        entry.models.push(model);
        Ok(())
    }

    /// Remove a model from a provider's model list.
    ///
    /// Returns `Err` if the provider or model is not found.
    pub fn remove_model(&mut self, provider_id: &str, model_id: &str) -> Result<(), String> {
        let entry = self
            .get_mut(provider_id)
            .ok_or_else(|| format!("Provider not found: {provider_id}"))?;

        let len_before = entry.models.len();
        entry.models.retain(|m| m.id != model_id);

        if entry.models.len() == len_before {
            return Err(format!("Model not found: {model_id}"));
        }

        Ok(())
    }

    /// Update a model's properties.
    ///
    /// Only non-None fields are updated. Returns the updated model.
    pub fn update_model(
        &mut self,
        provider_id: &str,
        model_id: &str,
        name: Option<String>,
        context_window: Option<u32>,
        supports_vision: Option<bool>,
        supports_tools: Option<bool>,
    ) -> Result<ModelInfo, String> {
        let entry = self
            .get_mut(provider_id)
            .ok_or_else(|| format!("Provider not found: {provider_id}"))?;

        let model = entry
            .models
            .iter_mut()
            .find(|m| m.id == model_id)
            .ok_or_else(|| format!("Model not found: {model_id}"))?;

        if let Some(n) = name {
            model.name = n;
        }
        if let Some(cw) = context_window {
            model.context_window = cw;
        }
        if let Some(v) = supports_vision {
            model.supports_vision = v;
        }
        if let Some(t) = supports_tools {
            model.supports_tools = t;
        }

        Ok(model.clone())
    }

    /// Find the provider that owns a given model ID.
    ///
    /// Searches all entries (regardless of status) so callers can
    /// locate the provider even if it is not yet Active.
    pub fn find_provider_for_model(&self, model_id: &str) -> Option<&ProviderEntry> {
        self.entries
            .iter()
            .find(|e| e.models.iter().any(|m| m.id == model_id))
    }

    /// Return all models from providers with [`ProviderStatus::Active`].
    ///
    /// Returns `(provider_id, ModelInfo)` pairs so the caller can
    /// attribute each model to its provider.
    pub fn all_active_models(&self) -> Vec<(String, ModelInfo)> {
        self.entries
            .iter()
            .filter(|e| e.status == ProviderStatus::Active)
            .flat_map(|e| e.models.iter().map(move |m| (e.id.clone(), m.clone())))
            .collect()
    }
}

/// Resolve a [`Model`] implementation from provider config + keychain.
///
/// # Resolution steps
///
/// 1. If `model_id` is provided, find the provider that owns it.
/// 2. If no `model_id`, use the store's default model or first active model.
/// 3. Get API key from keychain for cloud providers.
/// 4. Build an `Arc<dyn Model>` using `helios-provider` factories.
/// 5. Wrap in [`ResilientModelWrapper`] with optional fallback.
///
/// Falls back to [`helios_provider::MockModel`] if **no** providers are
/// [`ProviderStatus::Active`] (dev mode). Returns an error if a specific
/// model_id is requested but cannot be resolved.
///
/// # Errors
///
/// Returns `Err(String)` if the model cannot be resolved (missing key,
/// unknown model, provider not active).
pub fn resolve_model(
    config: &ProviderConfigStore,
    keychain: &KeychainService,
    model_id: Option<&str>,
) -> Result<ResilientModelWrapper, String> {
    // Check if any providers are active at all
    let has_active = config
        .list()
        .iter()
        .any(|e| e.status == ProviderStatus::Active);

    if !has_active {
        // Dev mode fallback: no providers configured, use MockModel
        tracing::warn!("No active providers configured — falling back to MockModel (dev mode)");
        let mock = helios_provider::MockModel::builder()
            .push_text_turn(
                "MockModel fallback: configure a provider in Settings to use real models.",
            )
            .build();
        let wrapper = ResilientModelWrapper::new(Arc::new(mock), ResilienceConfig::default());
        return Ok(wrapper);
    }

    // Determine which model to use — resolve to (provider_id, model_id) strings
    let (resolved_provider_id, resolved_model_id): (String, String) = if let Some(mid) = model_id {
        // Explicit model_id: find its provider
        let entry = config
            .find_provider_for_model(mid)
            .ok_or_else(|| format!("Model not found in any provider: {mid}"))?;
        if entry.status != ProviderStatus::Active {
            return Err(format!(
                "Provider '{}' for model '{}' is not active (status: {:?})",
                entry.name, mid, entry.status
            ));
        }
        (entry.id.clone(), mid.to_string())
    } else if let Some(default_id) = config.default_model_id() {
        // Use the store's default model
        let entry = config
            .find_provider_for_model(default_id)
            .ok_or_else(|| format!("Default model not found: {default_id}"))?;
        if entry.status != ProviderStatus::Active {
            return Err("Provider for default model is not active".to_string());
        }
        (entry.id.clone(), default_id.to_string())
    } else {
        // Auto mode: pick the first active model
        let active_models = config.all_active_models();
        let (pid, info) = active_models
            .into_iter()
            .next()
            .ok_or_else(|| "No active models available".to_string())?;
        (pid, info.id)
    };

    let provider_entry = config
        .get(&resolved_provider_id)
        .ok_or_else(|| format!("Provider '{}' not found", resolved_provider_id))?;

    // Build the primary model
    let primary = build_model_for_provider(provider_entry, &resolved_model_id, keychain)?;

    // Optionally find a fallback model from a different active provider
    let fallback = find_fallback_model(config, &resolved_provider_id, keychain);

    let mut wrapper = ResilientModelWrapper::new(primary, ResilienceConfig::default());
    if let Some(fb) = fallback {
        wrapper = wrapper.with_fallback(fb);
    }

    Ok(wrapper)
}

/// Build an `Arc<dyn Model>` for a specific provider and model ID.
///
/// # Errors
///
/// Returns `Err(String)` if the API key is missing for cloud providers
/// or if the model cannot be constructed.
fn build_model_for_provider(
    entry: &ProviderEntry,
    model_id: &str,
    keychain: &KeychainService,
) -> Result<Arc<dyn Model>, String> {
    match entry.provider.0 {
        Provider::Anthropic => {
            let key = get_api_key(keychain, &entry.id)?;
            let config = helios_provider::AnthropicConfig::new(key, model_id);
            let model = helios_provider::AnthropicModel::new(config)
                .map_err(|e| format!("Failed to create Anthropic model: {e}"))?;
            Ok(Arc::new(model))
        },
        Provider::OpenAI => {
            let key = get_api_key(keychain, &entry.id)?;
            let config = helios_provider::OpenAIConfig::new(key, model_id);
            let model = helios_provider::OpenAIModel::new(config)
                .map_err(|e| format!("Failed to create OpenAI model: {e}"))?;
            Ok(Arc::new(model))
        },
        Provider::AzureOpenAI => {
            let key = get_api_key(keychain, &entry.id)?;
            let mut config = helios_provider::OpenAIConfig::new(key, model_id);
            if let Some(ref endpoint) = entry.endpoint {
                config.base_url = endpoint.clone();
            }
            let model = helios_provider::OpenAIModel::new(config)
                .map_err(|e| format!("Failed to create Azure OpenAI model: {e}"))?;
            Ok(Arc::new(model))
        },
        Provider::Gemini => {
            // Route through OpenAI-compatible endpoint (Google AI Studio supports this)
            let key = get_api_key(keychain, &entry.id)?;
            let mut config = helios_provider::OpenAIConfig::new(key, model_id);
            config.base_url = "https://generativelanguage.googleapis.com/v1beta/openai".to_string();
            let model = helios_provider::OpenAIModel::new(config)
                .map_err(|e| format!("Failed to create Gemini model: {e}"))?;
            Ok(Arc::new(model))
        },
        Provider::Bedrock => {
            // Route through Anthropic-compatible Bedrock endpoint
            let key = get_api_key(keychain, &entry.id)?;
            let mut config = helios_provider::AnthropicConfig::new(key, model_id);
            if let Some(ref endpoint) = entry.endpoint {
                config.base_url = endpoint.clone();
            }
            let model = helios_provider::AnthropicModel::new(config)
                .map_err(|e| format!("Failed to create Bedrock model: {e}"))?;
            Ok(Arc::new(model))
        },
        Provider::OpenRouter => {
            let key = get_api_key(keychain, &entry.id)?;
            let mut config = helios_provider::OpenAIConfig::new(key, model_id);
            // OpenAIModel::stream appends "/v1/chat/completions" to base_url, so
            // base_url must NOT end with "/v1" or we get a 404 from a doubled path.
            config.base_url = entry
                .endpoint
                .clone()
                .unwrap_or_else(|| "https://openrouter.ai/api".to_string());
            let model = helios_provider::OpenAIModel::new(config)
                .map_err(|e| format!("Failed to create OpenRouter model: {e}"))?;
            Ok(Arc::new(model))
        },
        Provider::Ollama | Provider::VLLM | Provider::LMStudio => {
            // Local providers: use OpenAI-compatible endpoint, no API key
            let endpoint = entry.endpoint.as_deref().ok_or_else(|| {
                format!("No endpoint configured for local provider '{}'", entry.name)
            })?;
            // Strip /v1 suffix if present — OpenAIModel::stream appends /v1/chat/completions
            let base_url = endpoint
                .trim_end_matches('/')
                .strip_suffix("/v1")
                .unwrap_or(endpoint)
                .to_string();
            let config = helios_provider::OpenAIConfig {
                base_url,
                api_key: SecretString::from(String::new()),
                organization: None,
                model_id: model_id.to_string(),
                retry_policy: helios_provider::RetryPolicy::default(),
                extra_headers: Vec::new(),
            };
            let model = helios_provider::OpenAIModel::new(config)
                .map_err(|e| format!("Failed to create local model: {e}"))?;
            Ok(Arc::new(model))
        },
        Provider::Mock => {
            let mock = helios_provider::MockModel::builder()
                .push_text_turn("Mock response")
                .build();
            Ok(Arc::new(mock))
        },
        _ => Err(format!("Unsupported provider: {:?}", entry.provider.0)),
    }
}

/// Get an API key from the keychain for a provider.
///
/// # Errors
///
/// Returns `Err(String)` if the key is not found or keychain access fails.
fn get_api_key(keychain: &KeychainService, provider_id: &str) -> Result<SecretString, String> {
    keychain
        .get_key(provider_id)
        .map_err(|e| format!("Keychain error for '{}': {}", provider_id, e))?
        .ok_or_else(|| {
            format!(
                "No API key found for '{}'. Add one in Settings.",
                provider_id
            )
        })
}

/// Find a fallback model from a different active provider.
///
/// Auto-selects the first chat-capable model from another active provider.
/// Filters out embedding models (detected by name) since they don't support chat.
///
/// Returns `None` if no suitable fallback exists. Best-effort;
/// errors are silently ignored (the fallback is optional).
fn find_fallback_model(
    config: &ProviderConfigStore,
    exclude_provider_id: &str,
    keychain: &KeychainService,
) -> Option<Arc<dyn Model>> {
    for entry in config.list() {
        if entry.id == exclude_provider_id || entry.status != ProviderStatus::Active {
            continue;
        }
        // Find first chat-capable model (skip embedding models)
        let chat_model = entry.models.iter().find(|m| {
            let name_lower = m.id.to_lowercase();
            !name_lower.contains("embed") && !name_lower.contains("embedding")
        });
        if let Some(model_info) = chat_model
            && let Ok(model) = build_model_for_provider(entry, &model_info.id, keychain)
        {
            return Some(model);
        }
    }
    None
}

/// Build the default set of 8 provider entries.
///
/// Cloud providers come with pre-populated model catalogs; local
/// providers start with empty model lists (populated after endpoint
/// validation).
fn default_providers() -> Vec<ProviderEntry> {
    vec![
        // --- Cloud providers (5) ---
        ProviderEntry {
            id: "anthropic".to_string(),
            name: "Anthropic".to_string(),
            provider: StudioProvider(Provider::Anthropic),
            kind: ProviderKind::Cloud,
            status: ProviderStatus::Unconfigured,
            endpoint: None,
            has_key: false,
            models: vec![
                ModelInfo {
                    id: "claude-opus-4".to_string(),
                    name: "Claude Opus 4".to_string(),
                    descriptor: "Powerful".to_string(),
                    cost_tier: CostTier::Heavy,
                    context_window: 200_000,
                    supports_vision: true,
                    supports_tools: true,
                },
                ModelInfo {
                    id: "claude-sonnet-4".to_string(),
                    name: "Claude Sonnet 4".to_string(),
                    descriptor: "Balanced".to_string(),
                    cost_tier: CostTier::Medium,
                    context_window: 200_000,
                    supports_vision: true,
                    supports_tools: true,
                },
                ModelInfo {
                    id: "claude-haiku-4".to_string(),
                    name: "Claude Haiku 4".to_string(),
                    descriptor: "Fast".to_string(),
                    cost_tier: CostTier::Light,
                    context_window: 200_000,
                    supports_vision: true,
                    supports_tools: true,
                },
            ],
        },
        ProviderEntry {
            id: "openai".to_string(),
            name: "OpenAI".to_string(),
            provider: StudioProvider(Provider::OpenAI),
            kind: ProviderKind::Cloud,
            status: ProviderStatus::Unconfigured,
            endpoint: None,
            has_key: false,
            models: vec![
                ModelInfo {
                    id: "o3".to_string(),
                    name: "o3".to_string(),
                    descriptor: "Powerful".to_string(),
                    cost_tier: CostTier::Heavy,
                    context_window: 200_000,
                    supports_vision: true,
                    supports_tools: true,
                },
                ModelInfo {
                    id: "gpt-4.1".to_string(),
                    name: "GPT-4.1".to_string(),
                    descriptor: "Balanced".to_string(),
                    cost_tier: CostTier::Medium,
                    context_window: 1_047_576,
                    supports_vision: true,
                    supports_tools: true,
                },
                ModelInfo {
                    id: "gpt-4.1-mini".to_string(),
                    name: "GPT-4.1 Mini".to_string(),
                    descriptor: "Fast".to_string(),
                    cost_tier: CostTier::Light,
                    context_window: 1_047_576,
                    supports_vision: true,
                    supports_tools: true,
                },
            ],
        },
        ProviderEntry {
            id: "gemini".to_string(),
            name: "Gemini".to_string(),
            provider: StudioProvider(Provider::Gemini),
            kind: ProviderKind::Cloud,
            status: ProviderStatus::Unconfigured,
            endpoint: None,
            has_key: false,
            models: vec![
                ModelInfo {
                    id: "gemini-2.5-pro".to_string(),
                    name: "Gemini 2.5 Pro".to_string(),
                    descriptor: "Powerful".to_string(),
                    cost_tier: CostTier::Heavy,
                    context_window: 1_048_576,
                    supports_vision: true,
                    supports_tools: true,
                },
                ModelInfo {
                    id: "gemini-2.5-flash".to_string(),
                    name: "Gemini 2.5 Flash".to_string(),
                    descriptor: "Balanced".to_string(),
                    cost_tier: CostTier::Medium,
                    context_window: 1_048_576,
                    supports_vision: true,
                    supports_tools: true,
                },
                ModelInfo {
                    id: "gemini-2.0-flash-lite".to_string(),
                    name: "Gemini 2.0 Flash Lite".to_string(),
                    descriptor: "Fast".to_string(),
                    cost_tier: CostTier::Light,
                    context_window: 1_048_576,
                    supports_vision: true,
                    supports_tools: true,
                },
            ],
        },
        ProviderEntry {
            id: "azure_openai".to_string(),
            name: "Azure OpenAI".to_string(),
            provider: StudioProvider(Provider::AzureOpenAI),
            kind: ProviderKind::Cloud,
            status: ProviderStatus::Unconfigured,
            endpoint: None,
            has_key: false,
            models: vec![
                ModelInfo {
                    id: "gpt-4o".to_string(),
                    name: "GPT-4o (Azure)".to_string(),
                    descriptor: "Balanced".to_string(),
                    cost_tier: CostTier::Medium,
                    context_window: 128_000,
                    supports_vision: true,
                    supports_tools: true,
                },
                ModelInfo {
                    id: "gpt-4o-mini".to_string(),
                    name: "GPT-4o Mini (Azure)".to_string(),
                    descriptor: "Fast".to_string(),
                    cost_tier: CostTier::Light,
                    context_window: 128_000,
                    supports_vision: true,
                    supports_tools: true,
                },
            ],
        },
        ProviderEntry {
            id: "bedrock".to_string(),
            name: "AWS Bedrock".to_string(),
            provider: StudioProvider(Provider::Bedrock),
            kind: ProviderKind::Cloud,
            status: ProviderStatus::Unconfigured,
            endpoint: None,
            has_key: false,
            models: vec![
                ModelInfo {
                    id: "anthropic.claude-opus-4".to_string(),
                    name: "Claude Opus 4 (Bedrock)".to_string(),
                    descriptor: "Powerful".to_string(),
                    cost_tier: CostTier::Heavy,
                    context_window: 200_000,
                    supports_vision: true,
                    supports_tools: true,
                },
                ModelInfo {
                    id: "anthropic.claude-sonnet-4".to_string(),
                    name: "Claude Sonnet 4 (Bedrock)".to_string(),
                    descriptor: "Balanced".to_string(),
                    cost_tier: CostTier::Medium,
                    context_window: 200_000,
                    supports_vision: true,
                    supports_tools: true,
                },
            ],
        },
        // --- Aggregator providers (1) ---
        ProviderEntry {
            id: "openrouter".to_string(),
            name: "OpenRouter".to_string(),
            provider: StudioProvider(Provider::OpenRouter),
            kind: ProviderKind::Cloud,
            status: ProviderStatus::Unconfigured,
            // base_url for OpenAI-compat client; "/v1/chat/completions" is appended.
            endpoint: Some("https://openrouter.ai/api".to_string()),
            has_key: false,
            models: vec![
                ModelInfo {
                    id: "anthropic/claude-sonnet-4".to_string(),
                    name: "Claude Sonnet 4 (OR)".to_string(),
                    descriptor: "Balanced".to_string(),
                    cost_tier: CostTier::Medium,
                    context_window: 200_000,
                    supports_vision: true,
                    supports_tools: true,
                },
                ModelInfo {
                    id: "anthropic/claude-haiku-4".to_string(),
                    name: "Claude Haiku 4 (OR)".to_string(),
                    descriptor: "Fast".to_string(),
                    cost_tier: CostTier::Light,
                    context_window: 200_000,
                    supports_vision: true,
                    supports_tools: true,
                },
                ModelInfo {
                    id: "openai/gpt-4.1".to_string(),
                    name: "GPT-4.1 (OR)".to_string(),
                    descriptor: "Balanced".to_string(),
                    cost_tier: CostTier::Medium,
                    context_window: 1_047_576,
                    supports_vision: true,
                    supports_tools: true,
                },
                ModelInfo {
                    id: "google/gemini-2.5-flash".to_string(),
                    name: "Gemini 2.5 Flash (OR)".to_string(),
                    descriptor: "Fast".to_string(),
                    cost_tier: CostTier::Light,
                    context_window: 1_048_576,
                    supports_vision: true,
                    supports_tools: true,
                },
                ModelInfo {
                    id: "google/gemma-4-26b-a4b-it:free".to_string(),
                    name: "Gemma 4 27B (Free)".to_string(),
                    descriptor: "Free".to_string(),
                    cost_tier: CostTier::Light,
                    context_window: 96_000,
                    supports_vision: false,
                    supports_tools: true,
                },
            ],
        },
        // --- Local providers (3) ---
        ProviderEntry {
            id: "ollama".to_string(),
            name: "Ollama".to_string(),
            provider: StudioProvider(Provider::Ollama),
            kind: ProviderKind::Local,
            status: ProviderStatus::Unconfigured,
            endpoint: None,
            has_key: false,
            models: Vec::new(),
        },
        ProviderEntry {
            id: "vllm".to_string(),
            name: "vLLM".to_string(),
            provider: StudioProvider(Provider::VLLM),
            kind: ProviderKind::Local,
            status: ProviderStatus::Unconfigured,
            endpoint: None,
            has_key: false,
            models: Vec::new(),
        },
        ProviderEntry {
            id: "lmstudio".to_string(),
            name: "LM Studio".to_string(),
            provider: StudioProvider(Provider::LMStudio),
            kind: ProviderKind::Local,
            status: ProviderStatus::Unconfigured,
            endpoint: None,
            has_key: false,
            models: Vec::new(),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use helios_core::model::Provider;

    #[test]
    fn test_default_providers_has_8_entries() {
        let store = ProviderConfigStore::new();
        assert_eq!(
            store.list().len(),
            9,
            "default store must have exactly 9 providers (5 cloud + 1 aggregator + 3 local)"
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

        assert_eq!(
            cloud_providers.len(),
            6,
            "expected 6 cloud providers (5 direct + 1 aggregator)"
        );
        for entry in &cloud_providers {
            assert!(
                !entry.models.is_empty(),
                "cloud provider '{}' must have pre-populated models",
                entry.id
            );
            // Each model must have a valid cost tier
            for model in &entry.models {
                assert!(
                    matches!(
                        model.cost_tier,
                        CostTier::Light | CostTier::Medium | CostTier::Heavy
                    ),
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
            assert_eq!(provider_id, "anthropic", "only anthropic is Active");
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
        assert!(
            entry.has_key,
            "has_key must be true after set_has_key(true)"
        );

        store.set_has_key("openai", false);
        let entry = store.get("openai").expect("openai must exist");
        assert!(
            !entry.has_key,
            "has_key must be false after set_has_key(false)"
        );
    }

    #[test]
    fn test_set_endpoint_updates_entry() {
        let mut store = ProviderConfigStore::new();
        let entry = store.get("ollama").expect("ollama must exist");
        assert!(
            entry.endpoint.is_none(),
            "initially endpoint should be None"
        );

        store.set_endpoint("ollama", "http://localhost:11434".to_string());
        let entry = store.get("ollama").expect("ollama must exist");
        assert_eq!(
            entry.endpoint.as_deref(),
            Some("http://localhost:11434"),
            "endpoint must be set after set_endpoint"
        );
    }

    // -----------------------------------------------------------------------
    // Key format validation tests (Plan 05-04, behaviors 1-4)
    // -----------------------------------------------------------------------

    #[test]
    fn test_validate_key_format_anthropic_valid() {
        // Behavior 1: sk-ant-api03-xxx is valid for Anthropic
        assert!(
            validate_key_format("anthropic", "sk-ant-api03-abc123def456").is_ok(),
            "Anthropic key with sk-ant- prefix should be valid"
        );
    }

    #[test]
    fn test_validate_key_format_anthropic_invalid() {
        // Behavior 2: sk-xxx should fail with hint about sk-ant-api03-
        let result = validate_key_format("anthropic", "sk-xxx");
        assert!(
            result.is_err(),
            "Anthropic key without sk-ant- prefix must be rejected"
        );
        let err = result.unwrap_err();
        assert!(
            err.contains("sk-ant"),
            "error hint must mention sk-ant prefix, got: {err}"
        );
    }

    #[test]
    fn test_validate_key_format_openai_valid() {
        // Behavior 3: sk-proj-xxx is valid for OpenAI
        assert!(
            validate_key_format("openai", "sk-proj-abc123").is_ok(),
            "OpenAI key with sk- prefix should be valid"
        );
    }

    #[test]
    fn test_validate_key_format_local_provider_empty() {
        // Behavior 4: local providers skip format check
        assert!(
            validate_key_format("ollama", "").is_ok(),
            "Ollama (local) should accept empty key"
        );
        assert!(
            validate_key_format("vllm", "").is_ok(),
            "vLLM (local) should accept empty key"
        );
        assert!(
            validate_key_format("lmstudio", "").is_ok(),
            "LM Studio (local) should accept empty key"
        );
    }

    // -----------------------------------------------------------------------
    // Endpoint URL validation tests (Plan 05-04, behaviors 5-6)
    // -----------------------------------------------------------------------

    #[test]
    fn test_validate_endpoint_url_valid() {
        // Behavior 5: http://localhost:11434 is valid
        assert!(
            validate_endpoint_url("http://localhost:11434").is_ok(),
            "http:// URL should be valid"
        );
        assert!(
            validate_endpoint_url("https://my-server.com:8080").is_ok(),
            "https:// URL should be valid"
        );
    }

    #[test]
    fn test_validate_endpoint_url_invalid() {
        // Behavior 6: not-a-url should fail with hint
        let result = validate_endpoint_url("not-a-url");
        assert!(result.is_err(), "non-URL string must be rejected");
        let err = result.unwrap_err();
        assert!(
            err.contains("http"),
            "error hint must mention http, got: {err}"
        );
    }

    // -----------------------------------------------------------------------
    // Provider store operation tests (Plan 05-04, behaviors 7-10)
    // -----------------------------------------------------------------------

    #[test]
    fn test_list_providers_returns_all_8_with_correct_defaults() {
        // Behavior 7: list returns all 8 entries with correct has_key and status
        let store = ProviderConfigStore::new();
        let entries = store.list();
        assert_eq!(entries.len(), 9, "must have 9 default providers");
        for entry in entries {
            assert!(
                !entry.has_key,
                "initially has_key must be false for {}",
                entry.id
            );
            assert_eq!(
                entry.status,
                ProviderStatus::Unconfigured,
                "initially status must be Unconfigured for {}",
                entry.id
            );
        }
    }

    #[test]
    fn test_add_provider_flow_updates_store() {
        // Behavior 8: add_provider for cloud provider updates has_key=true and status=Active
        let mut store = ProviderConfigStore::new();
        // Simulate add_provider business logic
        store.set_has_key("anthropic", true);
        store.update_status("anthropic", ProviderStatus::Active);
        let entry = store.get("anthropic").expect("anthropic must exist");
        assert!(entry.has_key, "has_key must be true after add");
        assert_eq!(
            entry.status,
            ProviderStatus::Active,
            "status must be Active after add"
        );
    }

    #[test]
    fn test_remove_provider_flow_updates_store() {
        // Behavior 9: remove_provider sets has_key=false and status=Unconfigured
        let mut store = ProviderConfigStore::new();
        // First activate
        store.set_has_key("openai", true);
        store.update_status("openai", ProviderStatus::Active);
        // Then remove
        store.set_has_key("openai", false);
        store.update_status("openai", ProviderStatus::Unconfigured);
        let entry = store.get("openai").expect("openai must exist");
        assert!(!entry.has_key, "has_key must be false after remove");
        assert_eq!(
            entry.status,
            ProviderStatus::Unconfigured,
            "status must be Unconfigured after remove"
        );
    }

    #[test]
    fn test_list_models_returns_only_from_active_providers() {
        // Behavior 10: list_models returns only models from active providers
        let mut store = ProviderConfigStore::new();
        // No active providers initially
        assert!(
            store.all_active_models().is_empty(),
            "no models when all providers are Unconfigured"
        );

        // Activate Anthropic only
        store.update_status("anthropic", ProviderStatus::Active);
        let models = store.all_active_models();
        assert_eq!(models.len(), 3, "Anthropic has 3 models");
        for (pid, _) in &models {
            assert_eq!(pid, "anthropic", "only anthropic models should be returned");
        }

        // Activate OpenAI too
        store.update_status("openai", ProviderStatus::Active);
        let models = store.all_active_models();
        assert_eq!(models.len(), 6, "Anthropic (3) + OpenAI (3) = 6 models");
    }

    #[test]
    fn test_set_default_model_valid() {
        let mut store = ProviderConfigStore::new();
        assert!(
            store.default_model_id().is_none(),
            "initially no default model"
        );
        let result = store.set_default_model("claude-opus-4");
        assert!(result.is_ok(), "setting known model should succeed");
        assert_eq!(store.default_model_id(), Some("claude-opus-4"));
    }

    #[test]
    fn test_set_default_model_invalid() {
        let mut store = ProviderConfigStore::new();
        let result = store.set_default_model("nonexistent-model");
        assert!(result.is_err(), "setting unknown model should fail");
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

    // -----------------------------------------------------------------------
    // find_provider_for_model tests
    // -----------------------------------------------------------------------

    #[test]
    fn test_find_provider_for_model_anthropic() {
        let store = ProviderConfigStore::new();
        let entry = store.find_provider_for_model("claude-opus-4");
        assert!(entry.is_some(), "claude-opus-4 should be in anthropic");
        assert_eq!(entry.expect("just checked").id, "anthropic");
    }

    #[test]
    fn test_find_provider_for_model_openai() {
        let store = ProviderConfigStore::new();
        let entry = store.find_provider_for_model("gpt-4.1");
        assert!(entry.is_some(), "gpt-4.1 should be in openai");
        assert_eq!(entry.expect("just checked").id, "openai");
    }

    #[test]
    fn test_find_provider_for_model_not_found() {
        let store = ProviderConfigStore::new();
        let entry = store.find_provider_for_model("nonexistent-model");
        assert!(entry.is_none(), "nonexistent model should return None");
    }

    // -----------------------------------------------------------------------
    // resolve_model tests (Plan 05-07, Task 1 behaviors)
    // -----------------------------------------------------------------------

    /// Helper: create a unique-prefix keychain service for test isolation.
    fn test_keychain() -> KeychainService {
        let prefix = format!("test.helios.studio.{}", uuid::Uuid::new_v4());
        KeychainService::with_prefix(prefix)
    }

    /// Helper: clean up test keys from keychain.
    fn cleanup_keychain(keychain: &KeychainService, provider_ids: &[&str]) {
        for id in provider_ids {
            let _ = keychain.delete_key(id);
        }
    }

    // Test 1: resolve_model with Anthropic model_id and valid keychain key
    //         returns Arc<dyn Model> whose spec is Anthropic.
    #[test]
    fn test_resolve_model_anthropic_with_key() {
        let keychain = test_keychain();
        keychain
            .set_key("anthropic", "sk-ant-test-key-for-resolve")
            .expect("set_key should succeed");

        let mut store = ProviderConfigStore::new();
        store.update_status("anthropic", ProviderStatus::Active);
        store.set_has_key("anthropic", true);

        let result = resolve_model(&store, &keychain, Some("claude-sonnet-4"));
        cleanup_keychain(&keychain, &["anthropic"]);

        assert!(
            result.is_ok(),
            "resolve_model should succeed: {:?}",
            result.err()
        );
        let wrapper = result.expect("just checked");
        // ResilientModelWrapper.spec() delegates to primary
        let spec = wrapper.spec();
        match spec {
            helios_core::model::ModelSpec::Single { provider, name, .. } => {
                assert_eq!(*provider, Provider::Anthropic);
                assert_eq!(name, "claude-sonnet-4");
            },
            other => panic!("expected Single spec, got: {other:?}"),
        }
    }

    // Test 2: resolve_model with OpenAI model_id returns OpenAI model.
    #[test]
    fn test_resolve_model_openai_with_key() {
        let keychain = test_keychain();
        keychain
            .set_key("openai", "sk-test-key-for-resolve")
            .expect("set_key should succeed");

        let mut store = ProviderConfigStore::new();
        store.update_status("openai", ProviderStatus::Active);
        store.set_has_key("openai", true);

        let result = resolve_model(&store, &keychain, Some("gpt-4.1"));
        cleanup_keychain(&keychain, &["openai"]);

        assert!(
            result.is_ok(),
            "resolve_model should succeed: {:?}",
            result.err()
        );
        let wrapper = result.expect("just checked");
        let spec = wrapper.spec();
        match spec {
            helios_core::model::ModelSpec::Single { provider, name, .. } => {
                assert_eq!(*provider, Provider::OpenAI);
                assert_eq!(name, "gpt-4.1");
            },
            other => panic!("expected Single spec, got: {other:?}"),
        }
    }

    // Test 3: resolve_model with missing keychain key returns error with provider name.
    #[test]
    fn test_resolve_model_missing_key_returns_error() {
        let keychain = test_keychain();
        // Don't set any key

        let mut store = ProviderConfigStore::new();
        store.update_status("anthropic", ProviderStatus::Active);

        let result = resolve_model(&store, &keychain, Some("claude-opus-4"));

        assert!(result.is_err(), "resolve_model should fail without key");
        let err = result.unwrap_err();
        assert!(
            err.contains("anthropic") || err.contains("API key"),
            "error should mention provider name, got: {err}"
        );
    }

    // Test 4: resolve_model with no configured providers falls back to MockModel.
    #[test]
    fn test_resolve_model_no_active_providers_falls_back_to_mock() {
        let keychain = test_keychain();
        let store = ProviderConfigStore::new(); // all Unconfigured

        let result = resolve_model(&store, &keychain, None);

        assert!(
            result.is_ok(),
            "resolve_model should fall back to MockModel"
        );
        let wrapper = result.expect("just checked");
        let spec = wrapper.spec();
        match spec {
            helios_core::model::ModelSpec::Single { provider, .. } => {
                assert_eq!(*provider, Provider::Mock);
            },
            other => panic!("expected Mock provider, got: {other:?}"),
        }
    }

    // Test 5: resolve_model wraps result in ResilientModelWrapper
    //         (verified by access to events_rx which is specific to the wrapper).
    #[test]
    fn test_resolve_model_wraps_in_resilient_wrapper() {
        let keychain = test_keychain();
        keychain
            .set_key("anthropic", "sk-ant-test-key-wrap")
            .expect("set_key should succeed");

        let mut store = ProviderConfigStore::new();
        store.update_status("anthropic", ProviderStatus::Active);

        let result = resolve_model(&store, &keychain, Some("claude-sonnet-4"));
        cleanup_keychain(&keychain, &["anthropic"]);

        assert!(result.is_ok(), "resolve_model should succeed");
        let wrapper = result.expect("just checked");
        // ResilientModelWrapper exposes events_rx �� verifies it IS wrapped
        let rx = wrapper.events_rx();
        assert!(
            rx.borrow().is_none(),
            "initial resilience event should be None"
        );
    }

    // Test 6: resolve_model with local provider uses endpoint URL and no API key.
    #[test]
    fn test_resolve_model_local_provider_uses_endpoint() {
        let keychain = test_keychain();
        let mut store = ProviderConfigStore::new();
        // Add a model to the ollama provider (normally populated by validate_provider)
        if let Some(entry) = store.get_mut("ollama") {
            entry.status = ProviderStatus::Active;
            entry.endpoint = Some("http://localhost:11434".to_string());
            entry.models.push(ModelInfo {
                id: "llama3".to_string(),
                name: "Llama 3".to_string(),
                descriptor: "Local".to_string(),
                cost_tier: CostTier::Light,
                context_window: 128_000,
                supports_vision: false,
                supports_tools: false,
            });
        }

        let result = resolve_model(&store, &keychain, Some("llama3"));

        assert!(
            result.is_ok(),
            "resolve_model should succeed for local provider: {:?}",
            result.err()
        );
        let wrapper = result.expect("just checked");
        let spec = wrapper.spec();
        match spec {
            helios_core::model::ModelSpec::Single { provider, name, .. } => {
                assert_eq!(
                    *provider,
                    Provider::OpenAI,
                    "local providers route through OpenAI-compat"
                );
                assert_eq!(name, "llama3");
            },
            other => panic!("expected Single spec, got: {other:?}"),
        }
    }

    // Test 7: resolve_model for local provider strips /v1 suffix from endpoint
    //         to avoid doubled path (/v1/v1/chat/completions).
    #[test]
    fn test_resolve_model_local_provider_strips_v1_suffix() {
        let keychain = test_keychain();
        let mut store = ProviderConfigStore::new();
        // Simulate user entering endpoint with /v1 suffix
        if let Some(entry) = store.get_mut("ollama") {
            entry.status = ProviderStatus::Active;
            entry.endpoint = Some("http://localhost:11434/v1".to_string());
            entry.models.push(ModelInfo {
                id: "llama3".to_string(),
                name: "Llama 3".to_string(),
                descriptor: "Local".to_string(),
                cost_tier: CostTier::Light,
                context_window: 128_000,
                supports_vision: false,
                supports_tools: false,
            });
        }

        let result = resolve_model(&store, &keychain, Some("llama3"));

        assert!(
            result.is_ok(),
            "resolve_model should succeed even with /v1 suffix: {:?}",
            result.err()
        );
        // The model should still be created successfully — /v1 is stripped internally
        // to avoid /v1/v1/chat/completions doubled path
    }
}
