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

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::app_state::AppState;
use crate::services::model_config::{
    validate_endpoint_url, validate_key_format, ModelInfo, ProviderEntry, ProviderKind,
    ProviderStatus,
};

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
pub async fn list_providers(
    state: State<'_, AppState>,
) -> Result<Vec<ProviderEntry>, String> {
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
    state: State<'_, AppState>,
    provider_id: String,
    api_key: Option<String>,
    endpoint: Option<String>,
) -> Result<ProviderEntry, String> {
    // Stub: RED phase -- return error to fail tests
    Err(format!("add_provider not implemented for {provider_id}"))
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
    state: State<'_, AppState>,
    provider_id: String,
) -> Result<(), String> {
    // Stub: RED phase -- return error to fail tests
    Err(format!("remove_provider not implemented for {provider_id}"))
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
    // Stub: RED phase -- return error to fail tests
    Err(format!("validate_provider not implemented for {provider_id}"))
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
pub async fn list_models(
    state: State<'_, AppState>,
) -> Result<Vec<ModelInfo>, String> {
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
pub async fn set_default_model(
    state: State<'_, AppState>,
    model_id: String,
) -> Result<(), String> {
    let mut store = state.models.write().await;
    store.set_default_model(&model_id)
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
}
