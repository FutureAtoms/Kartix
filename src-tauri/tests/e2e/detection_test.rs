// tests/e2e/detection_test.rs
//
// End-to-end tests for CLI detection against real installed binaries.
// Tests the full 3-tier detection pipeline:
//   Tier 1: Explicit path
//   Tier 2: Login-shell PATH repair
//   Tier 3: Known-location scan

use kartix_lib::platform::sidecar_detect::*;
use kartix_lib::provider::registry::Registry;
use kartix_lib::supervisor::detection::DetectionManager;
use serial_test::serial;
use std::collections::HashMap;

/// Helper: create a DetectionManager with the real macOS detector.
fn create_real_detection_manager() -> DetectionManager {
    let platform = kartix_lib::platform::create_platform();
    DetectionManager::new(platform.sidecar, None)
}

// =========================================================================
// Tier 1: Explicit path detection
// =========================================================================

#[tokio::test]
#[serial]
async fn explicit_path_detects_existing_binary() {
    let platform = kartix_lib::platform::create_platform();

    // /bin/cat always exists on macOS/Linux
    let result = platform.sidecar.detect("cat", Some("/bin/cat")).await;
    // This will fail version check, but the binary IS found
    // The error is VersionCheckFailed, not NotFound
    match result {
        Ok(det) => {
            assert_eq!(det.tier, DiscoveryTier::ExplicitPath);
            assert_eq!(det.path.to_str().unwrap(), "/bin/cat");
        }
        Err(SidecarError::VersionCheckFailed { path, .. }) => {
            assert_eq!(path, "/bin/cat");
        }
        Err(e) => panic!("unexpected error: {e}"),
    }
}

#[tokio::test]
#[serial]
async fn explicit_path_nonexistent_falls_through() {
    let platform = kartix_lib::platform::create_platform();

    let result = platform
        .sidecar
        .detect("nonexistent", Some("/nonexistent/path/to/binary"))
        .await;

    // Should fall through to other tiers, then NotFound
    assert!(result.is_err());
}

// =========================================================================
// Detection Manager: caching and explicit paths
// =========================================================================

#[tokio::test]
#[serial]
async fn detection_manager_caches_results() {
    let dm = create_real_detection_manager();

    // First detection
    let r1 = dm.detect_cli("claude_code_cli").await;
    // Second detection should be cached (same result, much faster)
    let r2 = dm.detect_cli("claude_code_cli").await;

    assert_eq!(r1.cli_id, r2.cli_id);
    // Both should have the same detection result (or both None)
    assert_eq!(r1.detection_result.is_some(), r2.detection_result.is_some());
}

#[tokio::test]
#[serial]
async fn detection_manager_explicit_paths_from_config() {
    let dm = create_real_detection_manager();

    let mut paths = HashMap::new();
    paths.insert(
        "claude_code_cli".to_string(),
        "/usr/bin/nonexistent_claude".to_string(),
    );
    dm.set_explicit_paths(paths).await;

    // Detection should try the explicit path first (and fail)
    let result = dm.detect_cli("claude_code_cli").await;
    // Should still complete (falls through to other tiers or returns None)
    assert_eq!(result.cli_id, "claude_code_cli");
}

#[tokio::test]
#[serial]
async fn detection_manager_accepts_provider_id_path_aliases() {
    let dm = create_real_detection_manager();

    let mut paths = HashMap::new();
    paths.insert(
        "claude".to_string(),
        "/usr/bin/nonexistent_claude".to_string(),
    );
    dm.set_explicit_paths(paths).await;

    let result = dm.detect_cli("claude_code_cli").await;
    assert_eq!(result.cli_id, "claude_code_cli");
}

// =========================================================================
// Detect all CLIs via registry
// =========================================================================

#[tokio::test]
#[serial]
async fn detect_all_clis_returns_results_for_all_surfaces() {
    let dm = create_real_detection_manager();
    let registry = Registry::load();

    let results = dm.detect_all_clis(&registry).await;

    // Should have results for all CLI surfaces (at least 3: claude, codex, gemini)
    assert!(
        results.len() >= 3,
        "should detect all CLI surfaces, got {}",
        results.len()
    );

    // Check that all expected CLI IDs are present
    let ids: Vec<&str> = results.iter().map(|r| r.cli_id.as_str()).collect();
    assert!(ids.contains(&"claude_code_cli"), "missing claude_code_cli");
    assert!(ids.contains(&"codex_cli"), "missing codex_cli");
    assert!(ids.contains(&"gemini_cli"), "missing gemini_cli");
}

// =========================================================================
// Real CLI detection (conditional on installation)
// =========================================================================

#[tokio::test]
#[serial]
async fn detect_claude_if_installed() {
    let dm = create_real_detection_manager();
    let result = dm.detect_cli("claude_code_cli").await;

    if result.detection_result.is_some() {
        let det = result.detection_result.unwrap();
        eprintln!("Claude detected at: {:?}", det.path);
        eprintln!("Version: {:?}", det.version);
        eprintln!("Auth: {:?}", det.auth);
        eprintln!("Tier: {:?}", det.tier);

        assert!(det.path.exists(), "detected path should exist");

        // Version should be classified
        match &det.version {
            VersionStatus::KnownGood(v) => {
                eprintln!("Claude version (good): {v}");
            }
            VersionStatus::UnknownButNewer(v) => {
                eprintln!("Claude version (unknown-but-newer): {v}");
            }
            VersionStatus::TooOld(v) => {
                eprintln!("Claude version (too-old): {v}");
            }
            VersionStatus::KnownBad(v) => {
                eprintln!("Claude version (known-bad): {v}");
            }
        }
    } else {
        eprintln!("Claude Code CLI not installed — skipping");
    }
}

#[tokio::test]
#[serial]
async fn detect_codex_if_installed() {
    let dm = create_real_detection_manager();
    let result = dm.detect_cli("codex_cli").await;

    if result.detection_result.is_some() {
        let det = result.detection_result.unwrap();
        eprintln!("Codex detected at: {:?}", det.path);
        eprintln!("Version: {:?}", det.version);
        eprintln!("Auth: {:?}", det.auth);
        assert!(det.path.exists());
    } else {
        eprintln!("Codex CLI not installed — skipping");
    }
}

// =========================================================================
// Cache persistence
// =========================================================================

#[tokio::test]
#[serial]
async fn cache_save_and_load_roundtrip() {
    let cache_path = std::env::temp_dir().join("kartix_test_detection_cache.json");
    let _ = std::fs::remove_file(&cache_path);

    let platform = kartix_lib::platform::create_platform();
    let dm = DetectionManager::new(platform.sidecar, Some(cache_path.clone()));

    // Detect something to populate cache
    dm.detect_cli("claude_code_cli").await;

    // Save cache
    dm.save_cache_file()
        .await
        .expect("save cache should succeed");
    assert!(cache_path.exists(), "cache file should exist after save");

    // Load into a fresh manager
    let platform2 = kartix_lib::platform::create_platform();
    let dm2 = DetectionManager::new(platform2.sidecar, Some(cache_path.clone()));
    dm2.load_cache_file()
        .await
        .expect("load cache should succeed");

    // Cleanup
    let _ = std::fs::remove_file(&cache_path);
}
