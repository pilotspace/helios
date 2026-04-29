//! Model provider IPC commands -- BYOK provider CRUD, validation, model listing.
//!
//! This module provides:
//! - [`list_providers`]: List all provider entries with status and has_key flags
//! - [`add_provider`]: Store API key in keychain and activate provider
//! - [`remove_provider`]: Delete key from keychain and deactivate provider
//! - [`validate_provider`]: Test API key with a lightweight provider call
//! - [`list_models`]: Return all models from active providers
//! - [`set_default_model`]: Persist default model selection
//!
//! # Security invariants (threat T-05-07, T-05-08, T-05-09)
//!
//! - API key material passes through memory only during validation; stored
//!   in OS keychain immediately on success; never logged.
//! - Key format is validated before making any network call.
//! - Error messages never include key material.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};

use crate::app_state::AppState;
use crate::events::StudioEvent;
use crate::services::model_config::{
    CostTier, ModelInfo, ProviderEntry, ProviderKind, ProviderStatus, validate_endpoint_url,
    validate_key_format,
};

/// HTTP client timeout for provider validation calls (T-05-10).
const VALIDATION_TIMEOUT: Duration = Duration::from_secs(10);

/// Result of a provider validation attempt.
///
/// Returned by [`validate_provider`] to indicate whether the API key
/// or endpoint was accepted by the provider.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct ValidationResult {
    /// Whether validation succeeded.
    pub success: bool,
    /// Model IDs discovered during validation (cloud: from API; local: from endpoint).
    pub models: Vec<String>,
    /// Error description if validation failed. Never contains key material.
    pub error: Option<String>,
}

/// Map a provider ID to its API base URL for model listing.
fn provider_models_url(provider_id: &str) -> Option<&'static str> {
    match provider_id {
        "anthropic" => Some("https://api.anthropic.com/v1/models"),
        "openai" => Some("https://api.openai.com/v1/models"),
        "gemini" => Some("https://generativelanguage.googleapis.com/v1/models"),
        _ => None,
    }
}

/// Map a provider ID to the expected auth header name.
fn provider_auth_header(provider_id: &str) -> (&'static str, fn(&str) -> String) {
    match provider_id {
        "anthropic" => ("x-api-key", |key: &str| key.to_string()),
        "gemini" => ("x-goog-api-key", |key: &str| key.to_string()),
        _ => ("Authorization", |key: &str| format!("Bearer {key}")),
    }
}

/// List all registered providers with their status and has_key flags.
///
/// Returns the full set of 8 default providers (5 cloud + 3 local)
/// with current configuration state.
///
/// # Errors
///
/// Returns `Err(String)` on internal state error (should not happen).
#[tauri::command]
#[specta::specta]
pub async fn list_providers(state: State<'_, AppState>) -> Result<Vec<ProviderEntry>, String> {
    let store = state.models.read().await;
    Ok(store.list().to_vec())
}

/// Add a provider by storing its API key (cloud) or endpoint (local).
///
/// # Flow
///
/// 1. Cloud providers: validate key format, store in OS keychain
/// 2. Local providers: validate endpoint URL, store in config
/// 3. Update config store: `has_key=true`, `status=Active`
/// 4. Return the updated `ProviderEntry`
///
/// # Security (T-05-09)
///
/// Key material is stored in the OS keychain via [`KeychainService`],
/// never in plaintext config files.
///
/// # Errors
///
/// Returns `Err(String)` on validation failure, keychain error, or
/// if the provider ID is unknown.
#[tauri::command]
#[specta::specta]
pub async fn add_provider(
    app: AppHandle,
    state: State<'_, AppState>,
    provider_id: String,
    api_key: Option<String>,
    endpoint: Option<String>,
) -> Result<ProviderEntry, String> {
    // Verify provider exists
    {
        let store = state.models.read().await;
        if store.get(&provider_id).is_none() {
            return Err(format!("Unknown provider: {provider_id}"));
        }
    }

    // Determine provider kind for flow branching
    let kind = {
        let store = state.models.read().await;
        store.get(&provider_id).map(|e| e.kind)
    };

    match kind {
        Some(ProviderKind::Cloud) => {
            let key = api_key.ok_or("API key required for cloud providers")?;
            validate_key_format(&provider_id, &key)?;

            // Store key in OS keychain (T-05-09)
            state
                .keychain
                .set_key(&provider_id, &key)
                .map_err(|e| format!("Keychain error: {e}"))?;
        },
        Some(ProviderKind::Local) => {
            let ep = endpoint.ok_or("Endpoint URL required for local providers")?;
            validate_endpoint_url(&ep)?;

            // Fetch models from the local endpoint
            let models = fetch_local_models(&ep).await;

            // Store endpoint and models in config
            let mut store = state.models.write().await;
            store.set_endpoint(&provider_id, ep);
            store.set_models(&provider_id, models);
        },
        None => return Err(format!("Unknown provider: {provider_id}")),
    }

    // Update config store: activate and mark has_key
    let entry = {
        let mut store = state.models.write().await;
        store.set_has_key(&provider_id, true);
        store.update_status(&provider_id, ProviderStatus::Active);
        if let Err(e) = store.persist() {
            tracing::warn!(target: "helios-studio::models", "failed to persist provider config: {e}");
        }
        store
            .get(&provider_id)
            .cloned()
            .ok_or_else(|| format!("Provider not found after update: {provider_id}"))?
    };

    // Notify frontend so the chat-side model picker refetches without a window reload.
    let _ = app.emit("studio-event", StudioEvent::ProvidersChanged);

    Ok(entry)
}

/// Remove a provider by deleting its API key and deactivating it.
///
/// # Flow
///
/// 1. Delete key from OS keychain (idempotent)
/// 2. Update config store: `has_key=false`, `status=Unconfigured`
/// 3. Clear endpoint if local provider
///
/// # Errors
///
/// Returns `Err(String)` on keychain error or if provider ID is unknown.
#[tauri::command]
#[specta::specta]
pub async fn remove_provider(
    app: AppHandle,
    state: State<'_, AppState>,
    provider_id: String,
) -> Result<(), String> {
    // Verify provider exists
    let kind = {
        let store = state.models.read().await;
        store
            .get(&provider_id)
            .map(|e| e.kind)
            .ok_or_else(|| format!("Unknown provider: {provider_id}"))?
    };

    // Delete key from keychain (idempotent for both cloud and local)
    if kind == ProviderKind::Cloud {
        state
            .keychain
            .delete_key(&provider_id)
            .map_err(|e| format!("Keychain error: {e}"))?;
    }

    // Update config store: deactivate
    let mut store = state.models.write().await;
    store.set_has_key(&provider_id, false);
    store.update_status(&provider_id, ProviderStatus::Unconfigured);

    // Clear endpoint for local providers
    if kind == ProviderKind::Local {
        store.set_endpoint(&provider_id, String::new());
    }
    if let Err(e) = store.persist() {
        tracing::warn!(target: "helios-studio::models", "failed to persist provider config: {e}");
    }
    drop(store);

    let _ = app.emit("studio-event", StudioEvent::ProvidersChanged);

    Ok(())
}

/// Validate a provider's API key or endpoint with a test call.
///
/// # Flow (T-05-08: format validation before network call)
///
/// 1. Validate key format via [`validate_key_format`] -- fail fast on bad format
/// 2. Cloud providers: HTTP GET to provider's model list endpoint (10s timeout)
///    - 401/403: "Key rejected by provider."
///    - 429: "Rate limited during validation. Wait 30s and try again."
/// 3. Local providers: HTTP GET to `{endpoint}/v1/models`
///    - Unreachable: "Endpoint not reachable. Is {Provider} running?"
///
/// # Security (T-05-07, T-05-10)
///
/// - Key passes through memory only during validation; error messages
///   never contain key material.
/// - Validation calls use a 10s timeout to prevent DoS (T-05-10).
///
/// # Errors
///
/// Returns `Err(String)` on internal errors. Validation failures are
/// returned as `Ok(ValidationResult { success: false, .. })`.
#[tauri::command]
#[specta::specta]
pub async fn validate_provider(
    state: State<'_, AppState>,
    provider_id: String,
    api_key: String,
) -> Result<ValidationResult, String> {
    // Step 1: Validate key format (T-05-08: fail fast before network call)
    if let Err(hint) = validate_key_format(&provider_id, &api_key) {
        return Ok(ValidationResult {
            success: false,
            models: vec![],
            error: Some(hint),
        });
    }

    // Determine provider kind
    let (kind, name, endpoint) = {
        let store = state.models.read().await;
        let entry = store
            .get(&provider_id)
            .ok_or_else(|| format!("Unknown provider: {provider_id}"))?;
        (entry.kind, entry.name.clone(), entry.endpoint.clone())
    };

    let client = reqwest::Client::builder()
        .timeout(VALIDATION_TIMEOUT)
        .build()
        .map_err(|e| format!("Failed to create HTTP client: {e}"))?;

    match kind {
        ProviderKind::Cloud => validate_cloud_provider(&client, &provider_id, &api_key).await,
        ProviderKind::Local => {
            let ep = endpoint
                .ok_or_else(|| format!("No endpoint configured for {name}. Add one first."))?;
            validate_local_provider(&client, &name, &ep).await
        },
    }
}

/// Validate a cloud provider by making an authenticated API call.
async fn validate_cloud_provider(
    client: &reqwest::Client,
    provider_id: &str,
    api_key: &str,
) -> Result<ValidationResult, String> {
    let url = match provider_models_url(provider_id) {
        Some(url) => url,
        None => {
            // Providers without a known models endpoint (bedrock, azure_openai)
            // accept format-validated keys as "valid" at this stage.
            return Ok(ValidationResult {
                success: true,
                models: vec![],
                error: None,
            });
        },
    };

    let (header_name, header_fn) = provider_auth_header(provider_id);
    let header_value = header_fn(api_key);

    let mut request = client.get(url).header(header_name, header_value);

    // Anthropic requires an api version header
    if provider_id == "anthropic" {
        request = request.header("anthropic-version", "2023-06-01");
    }

    let response = match request.send().await {
        Ok(resp) => resp,
        Err(e) => {
            if e.is_timeout() {
                return Ok(ValidationResult {
                    success: false,
                    models: vec![],
                    error: Some("Validation timed out. Try again later.".into()),
                });
            }
            return Ok(ValidationResult {
                success: false,
                models: vec![],
                error: Some(format!("Could not reach provider: {e}")),
            });
        },
    };

    let status = response.status();
    if status.as_u16() == 401 || status.as_u16() == 403 {
        return Ok(ValidationResult {
            success: false,
            models: vec![],
            error: Some("Key rejected by provider.".into()),
        });
    }
    if status.as_u16() == 429 {
        return Ok(ValidationResult {
            success: false,
            models: vec![],
            error: Some("Rate limited during validation. Wait 30s and try again.".into()),
        });
    }
    if !status.is_success() {
        return Ok(ValidationResult {
            success: false,
            models: vec![],
            error: Some(format!("Provider returned HTTP {status}")),
        });
    }

    // Key accepted -- we don't parse the full model list here (that's
    // provider-specific JSON). Return success with empty model list;
    // the pre-populated catalog in ProviderConfigStore is authoritative.
    Ok(ValidationResult {
        success: true,
        models: vec![],
        error: None,
    })
}

/// Validate a local provider by checking its OpenAI-compatible endpoint.
///
/// Fetches the model list from `/v1/models` and returns model IDs on success.
async fn validate_local_provider(
    client: &reqwest::Client,
    provider_name: &str,
    endpoint: &str,
) -> Result<ValidationResult, String> {
    let url = format!("{}/v1/models", endpoint.trim_end_matches('/'));

    match client.get(&url).send().await {
        Ok(resp) if resp.status().is_success() => {
            // Parse the OpenAI-compatible model list response
            let models = parse_local_models_response(resp).await;
            Ok(ValidationResult {
                success: true,
                models,
                error: None,
            })
        },
        Ok(resp) => Ok(ValidationResult {
            success: false,
            models: vec![],
            error: Some(format!(
                "Endpoint returned HTTP {}. Is {} running?",
                resp.status(),
                provider_name,
            )),
        }),
        Err(e) => {
            if e.is_timeout() {
                Ok(ValidationResult {
                    success: false,
                    models: vec![],
                    error: Some(format!("Endpoint timed out. Is {provider_name} running?")),
                })
            } else {
                Ok(ValidationResult {
                    success: false,
                    models: vec![],
                    error: Some(format!(
                        "Endpoint not reachable. Is {provider_name} running?"
                    )),
                })
            }
        },
    }
}

/// Parse the OpenAI-compatible `/v1/models` response to extract model IDs.
///
/// Expected format: `{ "data": [{ "id": "model-name", ... }, ...] }`
/// Returns empty vec on parse failure (best-effort).
async fn parse_local_models_response(resp: reqwest::Response) -> Vec<String> {
    #[derive(serde::Deserialize)]
    struct ModelsResponse {
        data: Vec<ModelEntry>,
    }
    #[derive(serde::Deserialize)]
    struct ModelEntry {
        id: String,
    }

    match resp.json::<ModelsResponse>().await {
        Ok(parsed) => parsed.data.into_iter().map(|m| m.id).collect(),
        Err(_) => vec![],
    }
}

/// Fetch models from a local provider's OpenAI-compatible endpoint.
///
/// Makes a GET request to `{endpoint}/v1/models` and converts the
/// response to a list of [`ModelInfo`]. Returns an empty list on
/// any failure (best-effort discovery).
async fn fetch_local_models(endpoint: &str) -> Vec<ModelInfo> {
    let url = format!("{}/v1/models", endpoint.trim_end_matches('/'));

    let client = match reqwest::Client::builder()
        .timeout(VALIDATION_TIMEOUT)
        .build()
    {
        Ok(c) => c,
        Err(_) => return vec![],
    };

    let resp = match client.get(&url).send().await {
        Ok(r) if r.status().is_success() => r,
        _ => return vec![],
    };

    let model_ids = parse_local_models_response(resp).await;

    // Convert model IDs to ModelInfo with sensible defaults for local models
    model_ids
        .into_iter()
        .map(|id| {
            let name = format_model_name(&id);
            ModelInfo {
                id,
                name,
                descriptor: "Local".to_string(),
                cost_tier: CostTier::Light, // Local models are "free"
                context_window: 8_192,      // Conservative default
                supports_vision: false,     // Unknown, assume false
                supports_tools: true,       // Most modern models support tools
            }
        })
        .collect()
}

/// Format a model ID into a human-readable display name.
///
/// Examples:
/// - `"llama3.1:latest"` -> `"Llama3.1"`
/// - `"codellama:7b"` -> `"Codellama 7b"`
/// - `"minimax-m2.7:cloud"` -> `"Minimax M2.7 Cloud"`
fn format_model_name(id: &str) -> String {
    // Split on colon to separate model name from tag
    let (base, tag) = id.split_once(':').unwrap_or((id, ""));

    // Capitalize first letter and clean up
    let mut name = base
        .chars()
        .enumerate()
        .map(|(i, c)| if i == 0 { c.to_ascii_uppercase() } else { c })
        .collect::<String>();

    // Add tag if it's not "latest"
    if !tag.is_empty() && tag != "latest" {
        name.push(' ');
        name.push_str(
            &tag.chars()
                .enumerate()
                .map(|(i, c)| if i == 0 { c.to_ascii_uppercase() } else { c })
                .collect::<String>(),
        );
    }

    name
}

/// List all models from active providers.
///
/// Returns a flat list of [`ModelInfo`] from providers with
/// [`ProviderStatus::Active`].
///
/// # Errors
///
/// Returns `Err(String)` on internal state error (should not happen).
#[tauri::command]
#[specta::specta]
pub async fn list_models(state: State<'_, AppState>) -> Result<Vec<ModelInfo>, String> {
    let store = state.models.read().await;
    let models: Vec<ModelInfo> = store
        .all_active_models()
        .into_iter()
        .map(|(_provider_id, model)| model)
        .collect();
    Ok(models)
}

/// Set the default model for new sessions.
///
/// Persists the model selection so new conversations use this model
/// by default. The model must exist in at least one registered provider.
///
/// # Errors
///
/// Returns `Err(String)` if the model ID is not found.
#[tauri::command]
#[specta::specta]
pub async fn set_default_model(state: State<'_, AppState>, model_id: String) -> Result<(), String> {
    let mut store = state.models.write().await;
    store.set_default_model(&model_id)?;
    if let Err(e) = store.persist() {
        tracing::warn!(target: "helios-studio::models", "failed to persist provider config: {e}");
    }
    Ok(())
}

/// Add a custom model to a provider.
///
/// Allows users to add models that weren't discovered automatically.
/// The model is added with sensible defaults (can be customized via
/// update_model in the future).
///
/// # Errors
///
/// Returns `Err(String)` if the provider is not found.
#[tauri::command]
#[specta::specta]
pub async fn add_model(
    app: AppHandle,
    state: State<'_, AppState>,
    provider_id: String,
    model_id: String,
    model_name: Option<String>,
) -> Result<ModelInfo, String> {
    let name = model_name.unwrap_or_else(|| format_model_name(&model_id));
    let model = ModelInfo {
        id: model_id,
        name,
        descriptor: "Custom".to_string(),
        cost_tier: CostTier::Medium,
        context_window: 8_192,
        supports_vision: false,
        supports_tools: true,
    };

    {
        let mut store = state.models.write().await;
        store.add_model(&provider_id, model.clone())?;
        if let Err(e) = store.persist() {
            tracing::warn!(target: "helios-studio::models", "failed to persist provider config: {e}");
        }
    }

    let _ = app.emit("studio-event", StudioEvent::ProvidersChanged);
    Ok(model)
}

/// Remove a model from a provider.
///
/// # Errors
///
/// Returns `Err(String)` if the provider or model is not found.
#[tauri::command]
#[specta::specta]
pub async fn remove_model(
    app: AppHandle,
    state: State<'_, AppState>,
    provider_id: String,
    model_id: String,
) -> Result<(), String> {
    {
        let mut store = state.models.write().await;
        store.remove_model(&provider_id, &model_id)?;
        if let Err(e) = store.persist() {
            tracing::warn!(target: "helios-studio::models", "failed to persist provider config: {e}");
        }
    }

    let _ = app.emit("studio-event", StudioEvent::ProvidersChanged);
    Ok(())
}

/// Update a model's properties.
///
/// Allows editing context_window, supports_vision, supports_tools, and name.
///
/// # Errors
///
/// Returns `Err(String)` if the provider or model is not found.
#[tauri::command]
#[specta::specta]
pub async fn update_model(
    app: AppHandle,
    state: State<'_, AppState>,
    provider_id: String,
    model_id: String,
    name: Option<String>,
    context_window: Option<u32>,
    supports_vision: Option<bool>,
    supports_tools: Option<bool>,
) -> Result<ModelInfo, String> {
    let model = {
        let mut store = state.models.write().await;
        let model = store.update_model(
            &provider_id,
            &model_id,
            name,
            context_window,
            supports_vision,
            supports_tools,
        )?;
        if let Err(e) = store.persist() {
            tracing::warn!(target: "helios-studio::models", "failed to persist provider config: {e}");
        }
        model
    };

    let _ = app.emit("studio-event", StudioEvent::ProvidersChanged);
    Ok(model)
}

/// Refresh models for a local provider by re-fetching from the endpoint.
///
/// # Errors
///
/// Returns `Err(String)` if the provider is not found or has no endpoint.
#[tauri::command]
#[specta::specta]
pub async fn refresh_provider_models(
    app: AppHandle,
    state: State<'_, AppState>,
    provider_id: String,
) -> Result<Vec<ModelInfo>, String> {
    let endpoint = {
        let store = state.models.read().await;
        let entry = store
            .get(&provider_id)
            .ok_or_else(|| format!("Unknown provider: {provider_id}"))?;
        entry
            .endpoint
            .clone()
            .ok_or_else(|| format!("No endpoint configured for {}", entry.name))?
    };

    let models = fetch_local_models(&endpoint).await;

    {
        let mut store = state.models.write().await;
        store.set_models(&provider_id, models.clone());
        if let Err(e) = store.persist() {
            tracing::warn!(target: "helios-studio::models", "failed to persist provider config: {e}");
        }
    }

    let _ = app.emit("studio-event", StudioEvent::ProvidersChanged);
    Ok(models)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Compile-time check: all commands are annotated correctly.
    #[test]
    fn test_model_module_compiles() {}

    /// ValidationResult serializes correctly for IPC transport.
    #[test]
    fn test_validation_result_serde() {
        let result = ValidationResult {
            success: true,
            models: vec!["claude-opus-4".to_string()],
            error: None,
        };
        let json = serde_json::to_string(&result).expect("should serialize");
        assert!(json.contains("claude-opus-4"));
        assert!(json.contains("\"success\":true"));

        let failure = ValidationResult {
            success: false,
            models: vec![],
            error: Some("Key rejected by provider.".to_string()),
        };
        let json = serde_json::to_string(&failure).expect("should serialize");
        assert!(json.contains("\"success\":false"));
        assert!(json.contains("Key rejected"));
    }

    /// provider_models_url returns correct URLs for known providers.
    #[test]
    fn test_provider_models_url_known_providers() {
        assert!(provider_models_url("anthropic").is_some());
        assert!(provider_models_url("openai").is_some());
        assert!(provider_models_url("gemini").is_some());
        // Bedrock and Azure don't have simple model list endpoints
        assert!(provider_models_url("bedrock").is_none());
        assert!(provider_models_url("azure_openai").is_none());
    }

    /// provider_auth_header returns correct header names.
    #[test]
    fn test_provider_auth_header_anthropic() {
        let (name, _) = provider_auth_header("anthropic");
        assert_eq!(name, "x-api-key");
    }

    /// provider_auth_header defaults to Bearer token for OpenAI.
    #[test]
    fn test_provider_auth_header_openai() {
        let (name, fmt) = provider_auth_header("openai");
        assert_eq!(name, "Authorization");
        assert!(fmt("sk-test").starts_with("Bearer "));
    }
}
