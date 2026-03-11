// tests/e2e/secrets_test.rs
//
// End-to-end tests for the secrets manager:
// - deterministic SecretsManager contract coverage
// - real platform keychain access-denied classification
// - Store, retrieve, delete lifecycle
// - List providers with keys
// - NotFound for missing keys

use kartix_lib::platform::secret_store::{MemorySecretStore, SecretStoreError};
use kartix_lib::secrets::SecretsManager;
use serial_test::serial;
use std::sync::Arc;

/// Create a deterministic SecretsManager backed by an in-memory secret store.
fn create_test_secrets_manager(test_name: &str) -> SecretsManager {
    let service_name = format!("com.kartix.terminal.e2e.{test_name}");
    SecretsManager::new_with_service_name(Arc::new(MemorySecretStore::new()), service_name)
}

/// Create a SecretsManager backed by the real platform secret store.
fn create_real_secrets_manager(test_name: &str) -> SecretsManager {
    let platform = kartix_lib::platform::create_platform();
    let service_name = format!(
        "com.kartix.terminal.platform.{test_name}.{}",
        uuid::Uuid::new_v4().simple()
    );
    SecretsManager::new_with_service_name(Arc::from(platform.secrets), service_name)
}

// =========================================================================
// Store and retrieve lifecycle
// =========================================================================

#[tokio::test]
#[serial]
async fn store_and_retrieve_api_key() {
    let sm = create_test_secrets_manager("store-and-retrieve");

    sm.store_api_key("kartix_test_provider", "test-key-12345")
        .await
        .expect("store should succeed");

    let key = sm
        .get_api_key("kartix_test_provider")
        .await
        .expect("retrieve should succeed");
    assert_eq!(key, "test-key-12345");

    sm.delete_api_key("kartix_test_provider")
        .await
        .expect("delete should succeed");
}

// =========================================================================
// Delete makes key unavailable
// =========================================================================

#[tokio::test]
#[serial]
async fn delete_removes_key() {
    let sm = create_test_secrets_manager("delete-removes-key");

    sm.store_api_key("kartix_test_delete", "temporary-key")
        .await
        .unwrap();
    sm.delete_api_key("kartix_test_delete").await.unwrap();

    let result = sm.get_api_key("kartix_test_delete").await;
    assert!(
        matches!(result, Err(SecretStoreError::NotFound { .. })),
        "deleted key should return NotFound, got: {result:?}"
    );
}

// =========================================================================
// NotFound for missing key
// =========================================================================

#[tokio::test]
#[serial]
async fn get_nonexistent_key_returns_not_found() {
    let sm = create_test_secrets_manager("get-nonexistent-key");

    let result = sm.get_api_key("kartix_test_nonexistent_provider_xyz").await;
    assert!(
        matches!(result, Err(SecretStoreError::NotFound { .. })),
        "nonexistent key should return NotFound, got: {result:?}"
    );
}

// =========================================================================
// Overwrite existing key
// =========================================================================

#[tokio::test]
#[serial]
async fn overwrite_existing_key() {
    let sm = create_test_secrets_manager("overwrite-existing-key");

    sm.store_api_key("kartix_test_overwrite", "first-value")
        .await
        .unwrap();
    sm.store_api_key("kartix_test_overwrite", "second-value")
        .await
        .unwrap();

    let key = sm.get_api_key("kartix_test_overwrite").await.unwrap();
    assert_eq!(key, "second-value", "overwritten key should have new value");

    sm.delete_api_key("kartix_test_overwrite").await.unwrap();
}

// =========================================================================
// List providers with keys
// =========================================================================

#[tokio::test]
#[serial]
async fn list_providers_shows_stored_keys() {
    let sm = create_test_secrets_manager("list-providers");

    sm.store_api_key("anthropic", "test-anthropic-key")
        .await
        .unwrap();

    let providers = sm.list_providers_with_keys().await;
    assert!(
        providers.contains(&"anthropic".to_string()),
        "anthropic should appear in list: {providers:?}"
    );

    sm.delete_api_key("anthropic").await.unwrap();
}

// =========================================================================
// Delete is idempotent
// =========================================================================

#[tokio::test]
#[serial]
async fn delete_nonexistent_key_is_ok() {
    let sm = create_test_secrets_manager("delete-nonexistent-key");

    let result = sm.delete_api_key("kartix_test_never_existed_xyz").await;
    assert!(
        result.is_ok(),
        "deleting nonexistent key should be ok: {result:?}"
    );
}

// =========================================================================
// Real platform keychain availability
// =========================================================================

#[tokio::test]
#[serial]
async fn real_keychain_is_available_or_access_denied() {
    let sm = create_real_secrets_manager("real-keychain-availability");

    match sm
        .store_api_key("kartix_test_platform_probe", "probe-key")
        .await
    {
        Ok(()) => {
            sm.delete_api_key("kartix_test_platform_probe")
                .await
                .expect("cleanup should succeed when store succeeds");
        }
        Err(SecretStoreError::AccessDenied { .. }) => {}
        Err(other) => panic!("unexpected real keychain result: {other:?}"),
    }
}
