// src-tauri/src/supervisor/detection.rs
//
// CLI detection manager: wraps the platform `SidecarDetector` trait to provide
// caching, persistence, and bulk detection across all registered CLI surfaces.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::RwLock;
use tracing::{debug, info, warn};

use crate::logging::audit;
use crate::platform::{DetectionResult, SidecarDetector, SidecarError};
use crate::provider::registry::Registry;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug, Error)]
pub enum DetectionError {
    #[error("detection failed for `{cli_id}`: {reason}")]
    DetectionFailed { cli_id: String, reason: String },

    #[error("cache I/O error: {0}")]
    CacheIo(String),

    #[error(transparent)]
    Sidecar(#[from] SidecarError),
}

pub type DetectionResult2 = Result<CliDetectionResult, DetectionError>;

// ---------------------------------------------------------------------------
// CliDetectionResult
// ---------------------------------------------------------------------------

/// Snapshot of a CLI detection, including the raw `DetectionResult` from the
/// platform layer plus metadata about when it was captured.
#[derive(Debug, Clone)]
pub struct CliDetectionResult {
    /// The surface id that was probed (e.g. `"claude_code_cli"`).
    pub cli_id: String,
    /// The platform-layer detection result, or `None` if the binary was not
    /// found.
    pub detection_result: Option<DetectionResult>,
    /// When this result was cached.
    pub cached_at: Instant,
}

// ---------------------------------------------------------------------------
// Serializable cache entry (for persistence to disk)
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Debug, Clone)]
struct CacheEntry {
    cli_id: String,
    /// Absolute path to the detected binary, if found.
    binary_path: Option<String>,
    /// Unix timestamp (seconds) when this entry was captured.
    cached_at_unix: i64,
}

#[derive(Serialize, Deserialize, Debug, Default)]
struct CacheFile {
    entries: Vec<CacheEntry>,
}

// ---------------------------------------------------------------------------
// DetectionManager
// ---------------------------------------------------------------------------

/// Default in-memory cache TTL.
const DEFAULT_CACHE_TTL: Duration = Duration::from_secs(300); // 5 minutes

/// Manages CLI detection with caching.
///
/// Detection is **lazy** — nothing runs at startup. Call `detect_cli` or
/// `detect_all_clis` explicitly.
pub struct DetectionManager {
    detector: Box<dyn SidecarDetector>,
    cache: RwLock<HashMap<String, CliDetectionResult>>,
    cache_ttl: Duration,
    cache_file_path: Option<PathBuf>,
    explicit_paths: RwLock<HashMap<String, String>>,
    detected_paths: RwLock<HashMap<String, String>>,
}

impl DetectionManager {
    /// Create a new `DetectionManager` backed by the given platform detector.
    ///
    /// If `cache_file_path` is `Some`, results will be persisted to (and read
    /// from) that JSON file across app restarts.
    pub fn new(detector: Box<dyn SidecarDetector>, cache_file_path: Option<PathBuf>) -> Self {
        Self {
            detector,
            cache: RwLock::new(HashMap::new()),
            cache_ttl: DEFAULT_CACHE_TTL,
            cache_file_path,
            explicit_paths: RwLock::new(HashMap::new()),
            detected_paths: RwLock::new(HashMap::new()),
        }
    }

    /// Override the default cache TTL.
    pub fn with_ttl(mut self, ttl: Duration) -> Self {
        self.cache_ttl = ttl;
        self
    }

    /// Set explicit path overrides for CLI binaries (from config).
    pub async fn set_explicit_paths(&self, paths: HashMap<String, String>) {
        let mut ep = self.explicit_paths.write().await;
        *ep = paths;
    }

    /// Set auto-detected persisted paths from config.
    pub async fn set_detected_paths(&self, paths: HashMap<String, String>) {
        let mut detected = self.detected_paths.write().await;
        *detected = paths;
    }

    /// Clear cached detections so explicit-path changes take effect immediately.
    pub async fn clear_cache(&self) {
        self.cache.write().await.clear();
    }

    // -- Public API ----------------------------------------------------------

    /// Detect a single CLI by its surface id (e.g. `"claude_code_cli"`).
    ///
    /// Returns a cached result if it is still within the TTL window, otherwise
    /// re-runs the 3-tier detection pipeline.
    pub async fn detect_cli(&self, cli_id: &str) -> CliDetectionResult {
        // Check cache first
        {
            let cache = self.cache.read().await;
            if let Some(entry) = cache.get(cli_id) {
                if entry.cached_at.elapsed() < self.cache_ttl {
                    debug!(cli_id, "returning cached detection result");
                    return entry.clone();
                }
            }
        }

        // Cache miss or stale — run detection
        let result = self.run_detection(cli_id).await;

        // Store in cache
        {
            let mut cache = self.cache.write().await;
            cache.insert(cli_id.to_owned(), result.clone());
        }

        if let Err(error) = self.save_cache_file().await {
            warn!(cli_id, error = %error, "failed to persist detection cache");
        }

        result
    }

    /// Detect all CLI surfaces registered in the provider registry.
    ///
    /// Iterates every CLI-transport surface from the [`Registry`] and calls
    /// `detect_cli` for each.
    pub async fn detect_all_clis(&self, registry: &Registry) -> Vec<CliDetectionResult> {
        let surfaces = registry.list_cli_surface_ids();
        let mut results = Vec::with_capacity(surfaces.len());

        for (id, _surface) in &surfaces {
            let result = self.detect_cli(id).await;
            results.push(result);
        }

        results
    }

    // -- Cache persistence ---------------------------------------------------

    /// Load cached detection results from the on-disk JSON file.
    ///
    /// Only populates the in-memory cache for entries that don't already have
    /// a fresher entry. This is best called once during initialization (but is
    /// still lazy — it does not trigger any detection).
    pub async fn load_cache_file(&self) -> Result<(), DetectionError> {
        let path = match &self.cache_file_path {
            Some(p) => p.clone(),
            None => return Ok(()),
        };

        let contents = match tokio::fs::read_to_string(&path).await {
            Ok(c) => c,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                debug!(path = %path.display(), "no cache file found, starting fresh");
                return Ok(());
            }
            Err(e) => {
                return Err(DetectionError::CacheIo(format!(
                    "failed to read {}: {e}",
                    path.display()
                )));
            }
        };

        let file: CacheFile = serde_json::from_str(&contents)
            .map_err(|e| DetectionError::CacheIo(format!("failed to parse cache file: {e}")))?;

        let mut cache = self.cache.write().await;
        for entry in file.entries {
            // Only insert if we don't already have a fresher in-memory entry
            if cache.contains_key(&entry.cli_id) {
                continue;
            }
            // We cannot reconstruct the full DetectionResult from the cache
            // file (it only stores the path), so we store None and let the
            // next detect_cli call refresh it. However, storing the entry
            // means we know the CLI *was* previously found at that path.
            cache.insert(
                entry.cli_id.clone(),
                CliDetectionResult {
                    cli_id: entry.cli_id,
                    detection_result: None,
                    // Mark as stale so next access re-detects
                    cached_at: Instant::now() - self.cache_ttl - Duration::from_secs(1),
                },
            );
        }

        info!(path = %path.display(), count = cache.len(), "loaded detection cache");
        Ok(())
    }

    /// Persist the current in-memory cache to the on-disk JSON file.
    pub async fn save_cache_file(&self) -> Result<(), DetectionError> {
        let path = match &self.cache_file_path {
            Some(p) => p.clone(),
            None => return Ok(()),
        };

        let cache = self.cache.read().await;
        let entries: Vec<CacheEntry> = cache
            .values()
            .map(|r| CacheEntry {
                cli_id: r.cli_id.clone(),
                binary_path: r
                    .detection_result
                    .as_ref()
                    .map(|d| d.path.display().to_string()),
                cached_at_unix: chrono::Utc::now().timestamp(),
            })
            .collect();

        let file = CacheFile { entries };
        let json = serde_json::to_string_pretty(&file)
            .map_err(|e| DetectionError::CacheIo(format!("failed to serialize cache: {e}")))?;

        // Ensure parent directory exists
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent).await.map_err(|e| {
                DetectionError::CacheIo(format!(
                    "failed to create cache dir {}: {e}",
                    parent.display()
                ))
            })?;
        }

        tokio::fs::write(&path, json).await.map_err(|e| {
            DetectionError::CacheIo(format!(
                "failed to write cache file {}: {e}",
                path.display()
            ))
        })?;

        info!(path = %path.display(), "saved detection cache");
        Ok(())
    }

    // -- Internal ------------------------------------------------------------

    /// Map a surface id to the binary name we should search for.
    fn binary_name_for(cli_id: &str) -> &str {
        match cli_id {
            "claude_code_cli" => "claude",
            "codex_cli" => "codex",
            "gemini_cli" => "gemini",
            _ => cli_id,
        }
    }

    /// Resolve an explicit path override for a CLI surface.
    ///
    /// Config examples and older tests use provider/binary ids like `claude`,
    /// while the provider registry and detection runtime use surface ids like
    /// `claude_code_cli`. Accept both so the supported override path stays
    /// compatible with the documented config shape.
    async fn explicit_path_for(&self, cli_id: &str) -> Option<String> {
        let explicit_paths = self.explicit_paths.read().await;
        explicit_paths
            .get(cli_id)
            .cloned()
            .or_else(|| explicit_paths.get(Self::binary_name_for(cli_id)).cloned())
    }

    async fn detected_path_for(&self, cli_id: &str) -> Option<String> {
        let detected_paths = self.detected_paths.read().await;
        detected_paths
            .get(cli_id)
            .cloned()
            .or_else(|| detected_paths.get(Self::binary_name_for(cli_id)).cloned())
    }

    async fn run_detection(&self, cli_id: &str) -> CliDetectionResult {
        let binary_name = Self::binary_name_for(cli_id);

        // Check for explicit path override from config
        let explicit_path = self.explicit_path_for(cli_id).await;
        let detected_path = if explicit_path.is_none() {
            self.detected_path_for(cli_id).await
        } else {
            None
        };
        let seeded_snapshot = explicit_path.is_none() && detected_path.is_some();
        let preferred_path = explicit_path.or(detected_path);

        match self
            .detector
            .detect(binary_name, preferred_path.as_deref())
            .await
        {
            Ok(mut detection) => {
                if seeded_snapshot && detection.tier == crate::platform::DiscoveryTier::ExplicitPath
                {
                    detection.tier = crate::platform::DiscoveryTier::BootstrapSnapshot;
                }
                info!(
                    cli_id,
                    path = %detection.path.display(),
                    tier = ?detection.tier,
                    "CLI detected"
                );
                audit::audit_agent_detection(cli_id, true);
                CliDetectionResult {
                    cli_id: cli_id.to_owned(),
                    detection_result: Some(detection),
                    cached_at: Instant::now(),
                }
            }
            Err(e) => {
                warn!(cli_id, error = %e, "CLI detection failed");
                audit::audit_agent_detection(cli_id, false);
                CliDetectionResult {
                    cli_id: cli_id.to_owned(),
                    detection_result: None,
                    cached_at: Instant::now(),
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{
        AuthStatus, DetectionResult, DiscoveryTier, SidecarError, SidecarResult, VersionStatus,
    };
    use async_trait::async_trait;

    #[derive(Default)]
    struct StubDetector {
        detection: Option<DetectionResult>,
    }

    #[async_trait]
    impl SidecarDetector for StubDetector {
        async fn detect(
            &self,
            binary_name: &str,
            _explicit_path: Option<&str>,
        ) -> SidecarResult<DetectionResult> {
            self.detection
                .clone()
                .ok_or_else(|| SidecarError::NotFound(binary_name.to_string()))
        }

        async fn check_version(&self, binary_path: &str) -> SidecarResult<VersionStatus> {
            match &self.detection {
                Some(result) if result.path == PathBuf::from(binary_path) => {
                    Ok(result.version.clone())
                }
                _ => Err(SidecarError::NotFound(binary_path.to_string())),
            }
        }

        async fn probe_auth(&self, binary_path: &str) -> SidecarResult<AuthStatus> {
            match &self.detection {
                Some(result) if result.path == PathBuf::from(binary_path) => {
                    Ok(result.auth.clone())
                }
                _ => Err(SidecarError::NotFound(binary_path.to_string())),
            }
        }
    }

    #[test]
    fn binary_name_mapping() {
        assert_eq!(
            DetectionManager::binary_name_for("claude_code_cli"),
            "claude"
        );
        assert_eq!(DetectionManager::binary_name_for("codex_cli"), "codex");
        assert_eq!(DetectionManager::binary_name_for("gemini_cli"), "gemini");
        assert_eq!(
            DetectionManager::binary_name_for("unknown_thing"),
            "unknown_thing"
        );
    }

    #[tokio::test]
    async fn explicit_path_accepts_provider_id_aliases() {
        let detector = crate::platform::create_platform().sidecar;
        let manager = DetectionManager::new(detector, None);

        let mut paths = HashMap::new();
        paths.insert("claude".to_string(), "/tmp/test-claude".to_string());
        manager.set_explicit_paths(paths).await;

        assert_eq!(
            manager
                .explicit_path_for("claude_code_cli")
                .await
                .as_deref(),
            Some("/tmp/test-claude")
        );
    }

    #[tokio::test]
    async fn detected_path_accepts_provider_id_aliases() {
        let detector = crate::platform::create_platform().sidecar;
        let manager = DetectionManager::new(detector, None);

        let mut paths = HashMap::new();
        paths.insert("codex".to_string(), "/tmp/test-codex".to_string());
        manager.set_detected_paths(paths).await;

        assert_eq!(
            manager.detected_path_for("codex_cli").await.as_deref(),
            Some("/tmp/test-codex")
        );
    }

    #[tokio::test]
    async fn clear_cache_removes_cached_results() {
        let detector = crate::platform::create_platform().sidecar;
        let manager = DetectionManager::new(detector, None);

        manager.cache.write().await.insert(
            "codex_cli".to_string(),
            CliDetectionResult {
                cli_id: "codex_cli".to_string(),
                detection_result: None,
                cached_at: Instant::now(),
            },
        );

        manager.clear_cache().await;

        assert!(manager.cache.read().await.is_empty());
    }

    #[test]
    fn default_ttl_is_five_minutes() {
        assert_eq!(DEFAULT_CACHE_TTL, Duration::from_secs(300));
    }

    #[tokio::test]
    async fn detect_cli_persists_cache_file() {
        let cache_path = std::env::temp_dir().join(format!(
            "kartix-detection-cache-{}.json",
            uuid::Uuid::new_v4()
        ));
        let manager = DetectionManager::new(
            Box::new(StubDetector {
                detection: Some(DetectionResult {
                    path: PathBuf::from("/tmp/fake-codex"),
                    tier: DiscoveryTier::ExplicitPath,
                    version: VersionStatus::KnownGood("0.1.0".to_string()),
                    auth: AuthStatus::Authenticated,
                }),
            }),
            Some(cache_path.clone()),
        );

        let result = manager.detect_cli("codex_cli").await;
        assert!(result.detection_result.is_some());
        assert!(
            cache_path.exists(),
            "detect_cli should persist the cache file"
        );

        let saved = tokio::fs::read_to_string(&cache_path)
            .await
            .expect("cache file should be readable");
        assert!(saved.contains("\"cli_id\": \"codex_cli\""));
        assert!(saved.contains("/tmp/fake-codex"));

        let _ = tokio::fs::remove_file(cache_path).await;
    }

    #[tokio::test]
    async fn detect_cli_marks_seeded_snapshot_results_distinctly() {
        let manager = DetectionManager::new(
            Box::new(StubDetector {
                detection: Some(DetectionResult {
                    path: PathBuf::from("/tmp/fake-claude"),
                    tier: DiscoveryTier::ExplicitPath,
                    version: VersionStatus::KnownGood("1.2.3".to_string()),
                    auth: AuthStatus::Authenticated,
                }),
            }),
            None,
        );

        let mut detected_paths = HashMap::new();
        detected_paths.insert(
            "claude_code_cli".to_string(),
            "/tmp/fake-claude".to_string(),
        );
        manager.set_detected_paths(detected_paths).await;

        let result = manager.detect_cli("claude_code_cli").await;
        let detection = result
            .detection_result
            .expect("seeded snapshot should still return a detection");
        assert_eq!(detection.tier, DiscoveryTier::BootstrapSnapshot);
    }
}
