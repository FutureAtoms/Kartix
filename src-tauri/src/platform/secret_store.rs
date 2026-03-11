// src-tauri/src/platform/secret_store.rs
//
// Trait for OS-level keychain / credential storage.

use async_trait::async_trait;
use std::collections::HashMap;
use std::sync::Mutex;
use thiserror::Error;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug, Error)]
pub enum SecretStoreError {
    #[error("secret not found for service=`{service}` key=`{key}`")]
    NotFound { service: String, key: String },

    #[error("access denied for service=`{service}` key=`{key}`")]
    AccessDenied { service: String, key: String },

    #[error("keychain backend error: {0}")]
    BackendError(String),

    #[error(transparent)]
    Other(#[from] anyhow::Error),
}

pub type SecretResult<T> = Result<T, SecretStoreError>;

// ---------------------------------------------------------------------------
// Trait
// ---------------------------------------------------------------------------

#[async_trait]
pub trait SecretStore: Send + Sync + 'static {
    /// Store (or overwrite) a secret value.
    async fn store(&self, service: &str, key: &str, value: &str) -> SecretResult<()>;

    /// Retrieve a previously stored secret.
    async fn retrieve(&self, service: &str, key: &str) -> SecretResult<String>;

    /// Delete a stored secret.  Returns `Ok(())` even if the entry did not
    /// exist (idempotent delete).
    async fn delete(&self, service: &str, key: &str) -> SecretResult<()>;
}

/// Deterministic in-memory secret store for tests and local verification.
///
/// This is not used by the production app path, which still goes through the
/// platform keychain implementation.
#[derive(Default)]
pub struct MemorySecretStore {
    entries: Mutex<HashMap<(String, String), String>>,
}

impl MemorySecretStore {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock_entries(
        &self,
    ) -> SecretResult<std::sync::MutexGuard<'_, HashMap<(String, String), String>>> {
        self.entries
            .lock()
            .map_err(|_| SecretStoreError::BackendError("memory secret store lock poisoned".into()))
    }
}

#[async_trait]
impl SecretStore for MemorySecretStore {
    async fn store(&self, service: &str, key: &str, value: &str) -> SecretResult<()> {
        self.lock_entries()?
            .insert((service.to_string(), key.to_string()), value.to_string());
        Ok(())
    }

    async fn retrieve(&self, service: &str, key: &str) -> SecretResult<String> {
        self.lock_entries()?
            .get(&(service.to_string(), key.to_string()))
            .cloned()
            .ok_or_else(|| SecretStoreError::NotFound {
                service: service.to_string(),
                key: key.to_string(),
            })
    }

    async fn delete(&self, service: &str, key: &str) -> SecretResult<()> {
        self.lock_entries()?
            .remove(&(service.to_string(), key.to_string()));
        Ok(())
    }
}
