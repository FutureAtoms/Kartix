// src-tauri/src/secrets/mod.rs
//
// High-level secrets management wrapping the platform `SecretStore` trait.

use crate::logging::audit;
use crate::platform::secret_store::{SecretResult, SecretStore};
use std::sync::Arc;

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

const SERVICE_NAME: &str = "com.kartix.terminal";

/// Key prefix used in the keychain for agent API keys.
const API_KEY_PREFIX: &str = "api_key:";

// ---------------------------------------------------------------------------
// SecretsManager
// ---------------------------------------------------------------------------

/// Convenience wrapper around a platform `SecretStore` implementation,
/// scoped to the Kartix service name.
pub struct SecretsManager {
    store: Arc<dyn SecretStore>,
    service_name: String,
}

impl SecretsManager {
    /// Create a new `SecretsManager` backed by the given `SecretStore`.
    pub fn new(store: Arc<dyn SecretStore>) -> Self {
        Self::new_with_service_name(store, SERVICE_NAME)
    }

    /// Create a new `SecretsManager` backed by the given `SecretStore` and
    /// scoped to an explicit service name.
    pub fn new_with_service_name(
        store: Arc<dyn SecretStore>,
        service_name: impl Into<String>,
    ) -> Self {
        Self {
            store,
            service_name: service_name.into(),
        }
    }

    /// Store an API key for the given provider (e.g. "openai", "anthropic").
    pub async fn store_api_key(&self, provider: &str, key: &str) -> SecretResult<()> {
        let entry_key = format!("{API_KEY_PREFIX}{provider}");
        let result = self.store.store(&self.service_name, &entry_key, key).await;
        audit::audit_keychain_write(&self.service_name, &entry_key, result.is_ok());
        result
    }

    /// Retrieve the API key for the given provider.
    pub async fn get_api_key(&self, provider: &str) -> SecretResult<String> {
        let entry_key = format!("{API_KEY_PREFIX}{provider}");
        let result = self.store.retrieve(&self.service_name, &entry_key).await;
        audit::audit_keychain_read(&self.service_name, &entry_key, result.is_ok());
        result
    }

    /// Delete the stored API key for the given provider.
    pub async fn delete_api_key(&self, provider: &str) -> SecretResult<()> {
        let entry_key = format!("{API_KEY_PREFIX}{provider}");
        let result = self.store.delete(&self.service_name, &entry_key).await;
        audit::audit_keychain_delete(&self.service_name, &entry_key, result.is_ok());
        result
    }

    /// Return a list of provider names that have stored API keys.
    ///
    /// Since the underlying `SecretStore` trait does not expose enumeration,
    /// this method checks a well-known list of providers.  Extend this list
    /// as new providers are added.
    pub async fn list_providers_with_keys(&self) -> Vec<String> {
        let known_providers = [
            "openai",
            "anthropic",
            "google",
            "mistral",
            "cohere",
            "github-copilot",
        ];

        let mut result = Vec::new();
        for provider in &known_providers {
            if self.get_api_key(provider).await.is_ok() {
                result.push((*provider).to_string());
            }
        }
        result
    }
}
