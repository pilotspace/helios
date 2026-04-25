//! OS-native secure credential storage for API keys.
//!
//! Wraps the [`keyring`] crate to provide cross-platform access to the
//! system keychain (macOS Keychain, Windows Credential Manager, Linux
//! Secret Service). API keys are stored with a service-scoped prefix
//! (`dev.helios.studio.<provider_id>`) and returned as
//! [`secrecy::SecretString`] to ensure zeroize-on-drop.
//!
//! # Deviation from plan
//!
//! The plan specified `tauri-plugin-keychain` but that crate only exposes
//! a JavaScript-side API (the Rust `Keychain<R>` struct has zero methods).
//! We use the `keyring` crate (v3.6) instead, which is the standard Rust
//! library for cross-platform OS keychain access. See SUMMARY.md for
//! deviation details.
//!
//! # Security invariants (threat T-05-02)
//!
//! - API key material never logged (even at TRACE level).
//! - Return values wrapped in `SecretString` (zeroize-on-drop).
//! - Key material never crosses IPC to the frontend; frontend receives
//!   only a boolean `has_key` flag via [`super::model_config::ProviderEntry`].

use secrecy::SecretString;
use serde::Serialize;

/// Service prefix used as the `service` parameter for keyring entries.
const SERVICE_PREFIX: &str = "dev.helios.studio";

/// Errors from keychain operations.
#[derive(Debug, thiserror::Error, Serialize)]
pub enum KeychainError {
    /// The requested key was not found in the keychain.
    #[error("Key not found for provider: {0}")]
    NotFound(String),

    /// Access to the keychain was denied by the OS.
    #[error("Keychain access denied: {0}")]
    AccessDenied(String),

    /// A storage-level error occurred.
    #[error("Keychain storage error: {0}")]
    StorageError(String),
}

impl From<keyring::Error> for KeychainError {
    fn from(err: keyring::Error) -> Self {
        match err {
            keyring::Error::NoEntry => {
                KeychainError::NotFound("no entry in keychain".to_string())
            },
            keyring::Error::NoStorageAccess(_) | keyring::Error::Ambiguous(_) => {
                KeychainError::AccessDenied(err.to_string())
            },
            other => KeychainError::StorageError(other.to_string()),
        }
    }
}

/// Wrapper around the OS keychain for secure API key storage.
///
/// Each provider's key is stored under the service name
/// `dev.helios.studio` with the username set to the provider ID
/// (e.g. `anthropic`, `openai`). This gives each entry a unique
/// identity in the system keychain.
#[derive(Debug)]
pub struct KeychainService {
    /// Service name used for all keychain entries.
    service_prefix: String,
}

impl Default for KeychainService {
    fn default() -> Self {
        Self::new()
    }
}

impl KeychainService {
    /// Create a new keychain service with the default prefix.
    #[must_use]
    pub fn new() -> Self {
        Self {
            service_prefix: SERVICE_PREFIX.to_string(),
        }
    }

    /// Create a keychain service with a custom prefix (useful for testing).
    #[must_use]
    pub fn with_prefix(prefix: impl Into<String>) -> Self {
        Self {
            service_prefix: prefix.into(),
        }
    }

    /// Build the keyring entry for a provider.
    fn entry(&self, provider_id: &str) -> Result<keyring::Entry, KeychainError> {
        keyring::Entry::new(&self.service_prefix, provider_id)
            .map_err(|e| KeychainError::StorageError(e.to_string()))
    }

    /// Store an API key for a provider.
    ///
    /// Overwrites any existing key for the same provider.
    ///
    /// # Errors
    ///
    /// Returns [`KeychainError::AccessDenied`] if the OS denies keychain
    /// access, or [`KeychainError::StorageError`] on other failures.
    pub fn set_key(&self, provider_id: &str, key: &str) -> Result<(), KeychainError> {
        let entry = self.entry(provider_id)?;
        entry.set_password(key)?;
        Ok(())
    }

    /// Retrieve an API key for a provider.
    ///
    /// Returns `Ok(Some(SecretString))` if found, `Ok(None)` if no key
    /// is stored for this provider.
    ///
    /// # Errors
    ///
    /// Returns [`KeychainError`] on access or storage failures.
    pub fn get_key(&self, provider_id: &str) -> Result<Option<SecretString>, KeychainError> {
        let entry = self.entry(provider_id)?;
        match entry.get_password() {
            Ok(password) => Ok(Some(SecretString::from(password))),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(KeychainError::from(e)),
        }
    }

    /// Delete an API key for a provider.
    ///
    /// No-op if the key does not exist.
    ///
    /// # Errors
    ///
    /// Returns [`KeychainError`] on access or storage failures (but
    /// not on missing entry).
    pub fn delete_key(&self, provider_id: &str) -> Result<(), KeychainError> {
        let entry = self.entry(provider_id)?;
        match entry.delete_credential() {
            Ok(()) => Ok(()),
            Err(keyring::Error::NoEntry) => Ok(()), // idempotent
            Err(e) => Err(KeychainError::from(e)),
        }
    }

    /// Check if a key exists for a provider without exposing the value.
    ///
    /// # Errors
    ///
    /// Returns [`KeychainError`] on access or storage failures.
    pub fn has_key(&self, provider_id: &str) -> Result<bool, KeychainError> {
        let entry = self.entry(provider_id)?;
        match entry.get_password() {
            Ok(_) => Ok(true),
            Err(keyring::Error::NoEntry) => Ok(false),
            Err(e) => Err(KeychainError::from(e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_keychain_service_default_prefix() {
        let svc = KeychainService::new();
        assert_eq!(svc.service_prefix, "dev.helios.studio");
    }

    #[test]
    fn test_keychain_service_custom_prefix() {
        let svc = KeychainService::with_prefix("test.helios");
        assert_eq!(svc.service_prefix, "test.helios");
    }

    #[test]
    fn test_keychain_error_display() {
        let err = KeychainError::NotFound("anthropic".to_string());
        assert!(err.to_string().contains("anthropic"));

        let err = KeychainError::AccessDenied("denied".to_string());
        assert!(err.to_string().contains("denied"));

        let err = KeychainError::StorageError("disk full".to_string());
        assert!(err.to_string().contains("disk full"));
    }

    #[test]
    fn test_keychain_entry_construction() {
        // Verify entry construction does not panic for valid inputs.
        let svc = KeychainService::new();
        let entry = svc.entry("anthropic");
        assert!(entry.is_ok(), "entry construction should succeed");
    }
}
