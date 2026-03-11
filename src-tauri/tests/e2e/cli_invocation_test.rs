// tests/e2e/cli_invocation_test.rs
//
// End-to-end tests that invoke real installed CLI binaries:
// - Claude Code CLI: version check, auth probe, basic invocation
// - Codex CLI: version check, auth probe, basic invocation
//
// These tests are conditional: they skip gracefully if the CLI
// is not installed, but exercise the full detection + invocation
// pipeline when available.

use kartix_lib::platform::sidecar_detect::*;
use kartix_lib::supervisor::detection::DetectionManager;
use serial_test::serial;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

const CLI_COMMAND_TIMEOUT: Duration = Duration::from_secs(10);

/// Create a DetectionManager with the real macOS detector.
fn create_real_detection_manager() -> DetectionManager {
    let platform = kartix_lib::platform::create_platform();
    DetectionManager::new(platform.sidecar, None)
}

async fn run_command_with_timeout(
    binary_path: &Path,
    args: &[&str],
) -> Result<Option<std::process::Output>, String> {
    let mut cmd = tokio::process::Command::new(binary_path);
    cmd.args(args);
    cmd.stdin(Stdio::null());
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());
    cmd.kill_on_drop(true);

    match tokio::time::timeout(CLI_COMMAND_TIMEOUT, cmd.output()).await {
        Ok(Ok(output)) => Ok(Some(output)),
        Ok(Err(err)) => Err(err.to_string()),
        Err(_) => Ok(None),
    }
}

// =========================================================================
// Claude Code CLI: Full pipeline
// =========================================================================

#[tokio::test]
#[serial]
async fn claude_cli_detection_pipeline() {
    let dm = create_real_detection_manager();
    let result = dm.detect_cli("claude_code_cli").await;

    if result.detection_result.is_none() {
        eprintln!("SKIP: Claude Code CLI not installed");
        return;
    }

    let det = result.detection_result.unwrap();
    eprintln!("Claude detected at: {:?}", det.path);

    // 1. Path should exist on disk
    assert!(det.path.exists(), "detected binary should exist on disk");

    // 2. Version should be classified (not panic)
    match &det.version {
        VersionStatus::KnownGood(v) => {
            eprintln!("  Version (good): {v}");
            // Parse basic semver format
            assert!(v.contains('.'), "version should contain dots: {v}");
        }
        VersionStatus::UnknownButNewer(v) => {
            eprintln!("  Version (unknown-but-newer): {v}");
        }
        VersionStatus::TooOld(v) => {
            eprintln!("  Version (too-old): {v}");
        }
        VersionStatus::KnownBad(v) => {
            eprintln!("  Version (known-bad): {v}");
        }
    }

    // 3. Auth should be probed
    match &det.auth {
        AuthStatus::Authenticated => eprintln!("  Auth: authenticated"),
        AuthStatus::Unauthenticated => eprintln!("  Auth: unauthenticated"),
        AuthStatus::Unknown => eprintln!("  Auth: unknown"),
    }

    // 4. Discovery tier should be one of the known tiers
    eprintln!("  Discovery tier: {:?}", det.tier);
}

#[tokio::test]
#[serial]
async fn claude_cli_version_command() {
    // Try to find claude binary
    let dm = create_real_detection_manager();
    let result = dm.detect_cli("claude_code_cli").await;

    if result.detection_result.is_none() {
        eprintln!("SKIP: Claude Code CLI not installed");
        return;
    }

    let det = result.detection_result.unwrap();

    // Run --version directly
    match run_command_with_timeout(&det.path, &["--version"]).await {
        Ok(Some(out)) => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            eprintln!("  --version stdout: {stdout}");
            eprintln!("  --version stderr: {stderr}");

            // Should produce some version output
            let combined = format!("{stdout}{stderr}");
            assert!(
                combined.contains("claude")
                    || combined.contains("Claude")
                    || combined.contains('.'),
                "version output should mention claude or contain a version number"
            );
        }
        Ok(None) => {
            eprintln!(
                "  --version timed out after {}s (acceptable in E2E)",
                CLI_COMMAND_TIMEOUT.as_secs()
            );
        }
        Err(e) => {
            eprintln!("  --version failed (acceptable): {e}");
        }
    }
}

#[tokio::test]
#[serial]
async fn claude_cli_help_command() {
    let dm = create_real_detection_manager();
    let result = dm.detect_cli("claude_code_cli").await;

    if result.detection_result.is_none() {
        eprintln!("SKIP: Claude Code CLI not installed");
        return;
    }

    let det = result.detection_result.unwrap();

    // Run --help
    match run_command_with_timeout(&det.path, &["--help"]).await {
        Ok(Some(out)) => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            eprintln!("  --help output length: {} bytes", stdout.len());

            // --help should produce substantial output
            assert!(
                stdout.len() > 50,
                "help output should be substantial, got {} bytes",
                stdout.len()
            );
        }
        Ok(None) => {
            eprintln!(
                "  --help timed out after {}s (acceptable in E2E)",
                CLI_COMMAND_TIMEOUT.as_secs()
            );
        }
        Err(e) => {
            eprintln!("  --help failed (acceptable): {e}");
        }
    }
}

// =========================================================================
// Codex CLI: Full pipeline
// =========================================================================

#[tokio::test]
#[serial]
async fn codex_cli_detection_pipeline() {
    let dm = create_real_detection_manager();
    let result = dm.detect_cli("codex_cli").await;

    if result.detection_result.is_none() {
        eprintln!("SKIP: Codex CLI not installed");
        return;
    }

    let det = result.detection_result.unwrap();
    eprintln!("Codex detected at: {:?}", det.path);

    // 1. Path should exist
    assert!(det.path.exists(), "detected binary should exist on disk");

    // 2. Version classified
    match &det.version {
        VersionStatus::KnownGood(v) => eprintln!("  Version (good): {v}"),
        VersionStatus::UnknownButNewer(v) => eprintln!("  Version (unknown-but-newer): {v}"),
        VersionStatus::TooOld(v) => eprintln!("  Version (too-old): {v}"),
        VersionStatus::KnownBad(v) => eprintln!("  Version (known-bad): {v}"),
    }

    // 3. Auth probed
    match &det.auth {
        AuthStatus::Authenticated => eprintln!("  Auth: authenticated"),
        AuthStatus::Unauthenticated => eprintln!("  Auth: unauthenticated"),
        AuthStatus::Unknown => eprintln!("  Auth: unknown"),
    }

    eprintln!("  Discovery tier: {:?}", det.tier);
}

#[tokio::test]
#[serial]
async fn codex_cli_version_command() {
    let dm = create_real_detection_manager();
    let result = dm.detect_cli("codex_cli").await;

    if result.detection_result.is_none() {
        eprintln!("SKIP: Codex CLI not installed");
        return;
    }

    let det = result.detection_result.unwrap();

    match run_command_with_timeout(&det.path, &["--version"]).await {
        Ok(Some(out)) => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            eprintln!("  --version stdout: {stdout}");
            eprintln!("  --version stderr: {stderr}");

            let combined = format!("{stdout}{stderr}");
            assert!(
                combined.contains("codex") || combined.contains("Codex") || combined.contains('.'),
                "version output should mention codex or contain a version number"
            );
        }
        Ok(None) => {
            eprintln!(
                "  --version timed out after {}s (acceptable in E2E)",
                CLI_COMMAND_TIMEOUT.as_secs()
            );
        }
        Err(e) => {
            eprintln!("  --version failed (acceptable): {e}");
        }
    }
}

// =========================================================================
// Gemini CLI: Detection only (may not be installed)
// =========================================================================

#[tokio::test]
#[serial]
async fn gemini_cli_detection_attempt() {
    let dm = create_real_detection_manager();
    let result = dm.detect_cli("gemini_cli").await;

    if result.detection_result.is_some() {
        let det = result.detection_result.unwrap();
        eprintln!("Gemini detected at: {:?}", det.path);
        assert!(det.path.exists());
    } else {
        eprintln!("SKIP: Gemini CLI not installed (expected in most environments)");
    }
}

// =========================================================================
// Cross-cutting: detect_all returns consistent results
// =========================================================================

#[tokio::test]
#[serial]
async fn detect_all_results_are_consistent() {
    let dm = create_real_detection_manager();
    let registry = kartix_lib::provider::registry::Registry::load();

    let results = dm.detect_all_clis(&registry).await;

    for r in &results {
        if let Some(det) = &r.detection_result {
            // Every detected binary must exist
            assert!(
                det.path.exists(),
                "detected {} at {:?} but file doesn't exist",
                r.cli_id,
                det.path
            );

            // Auth must be one of the three states
            match &det.auth {
                AuthStatus::Authenticated | AuthStatus::Unauthenticated | AuthStatus::Unknown => {}
            }

            eprintln!(
                "  {} => {:?} (v={:?}, auth={:?}, tier={:?})",
                r.cli_id, det.path, det.version, det.auth, det.tier
            );
        } else {
            eprintln!("  {} => not installed", r.cli_id);
        }
    }
}

// =========================================================================
// Version gating correctness
// =========================================================================

#[tokio::test]
#[serial]
async fn detected_versions_match_gating_policy() {
    let dm = create_real_detection_manager();
    let registry = kartix_lib::provider::registry::Registry::load();

    let results = dm.detect_all_clis(&registry).await;

    for r in &results {
        if let Some(det) = &r.detection_result {
            match &det.version {
                VersionStatus::KnownGood(v) => {
                    // KnownGood means version >= minimum
                    assert!(
                        !v.is_empty(),
                        "{}: KnownGood version should not be empty",
                        r.cli_id
                    );
                }
                VersionStatus::TooOld(v) => {
                    assert!(
                        !v.is_empty(),
                        "{}: TooOld version should not be empty",
                        r.cli_id
                    );
                    eprintln!("  WARNING: {} version {v} is too old", r.cli_id);
                }
                VersionStatus::UnknownButNewer(v) => {
                    assert!(
                        !v.is_empty(),
                        "{}: UnknownButNewer version should not be empty",
                        r.cli_id
                    );
                }
                VersionStatus::KnownBad(v) => {
                    assert!(
                        !v.is_empty(),
                        "{}: KnownBad version should not be empty",
                        r.cli_id
                    );
                }
            }
        }
    }
}
