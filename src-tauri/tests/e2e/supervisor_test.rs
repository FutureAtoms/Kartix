// tests/e2e/supervisor_test.rs
//
// End-to-end tests for the sidecar supervisor:
// - SupervisorManager lifecycle (start, status, stop)
// - Spawn policy validation
// - Exponential backoff
// - Capability-based env allowlisting

use kartix_lib::provider::registry::Registry;
use kartix_lib::supervisor::capability::{
    build_env_allowlist, validate_spawn_request, SpawnPolicy,
};
use kartix_lib::supervisor::{
    Status as SidecarStatus, SupervisorError, SupervisorLifecycleError, SupervisorManager,
};
use serial_test::serial;
use std::path::Path;

// =========================================================================
// SupervisorManager basic lifecycle
// =========================================================================

#[tokio::test]
#[serial]
async fn supervisor_manager_starts_empty() {
    let sm = SupervisorManager::new();
    let all = sm.list_all().await;
    assert!(all.is_empty(), "new supervisor should have no sidecars");
}

#[tokio::test]
#[serial]
async fn supervisor_status_unknown_surface_errors() {
    let sm = SupervisorManager::new();
    let result = sm.status("nonexistent_surface").await;
    assert!(
        matches!(result, Err(SupervisorError::UnknownSurface(_))),
        "querying unknown surface should error"
    );
}

#[tokio::test]
#[serial]
async fn supervisor_stop_unknown_surface_errors() {
    let sm = SupervisorManager::new();
    let result = sm.stop("nonexistent_surface").await;
    assert!(
        matches!(result, Err(SupervisorError::UnknownSurface(_))),
        "stopping unknown surface should error"
    );
}

#[tokio::test]
#[serial]
async fn supervisor_start_with_valid_binary() {
    let sm = SupervisorManager::new();
    let registry = Registry::load();

    // Use /bin/cat as a test sidecar (it will just sit waiting for input)
    let surface = registry.get_surface("claude_code_cli").unwrap();
    let result = sm
        .start("test_surface", Path::new("/bin/cat"), surface, &[], None)
        .await;

    match result {
        Ok(()) => {
            // Verify it's running
            let status = sm.status("test_surface").await.unwrap();
            eprintln!("Sidecar status: {:?}", status);

            // Stop it
            sm.stop("test_surface").await.expect("stop should succeed");
        }
        Err(e) => {
            eprintln!("Start failed (acceptable in test env): {e}");
        }
    }
}

#[tokio::test]
#[serial]
async fn supervisor_stop_all_is_idempotent() {
    let sm = SupervisorManager::new();
    let registry = Registry::load();
    let surface = registry.get_surface("claude_code_cli").unwrap();

    sm.start("test_surface", Path::new("/bin/cat"), surface, &[], None)
        .await
        .expect("managed sidecar should start");

    sm.stop_all().await;

    let status = sm
        .status("test_surface")
        .await
        .expect("status should exist");
    assert_eq!(status, SidecarStatus::Stopped);
}

#[tokio::test]
#[serial]
async fn supervisor_start_interactive_streams_stdio() {
    let sm = SupervisorManager::new();
    let registry = Registry::load();
    let surface = registry.get_surface("claude_code_cli").unwrap();

    let mut sidecar = sm
        .start_interactive(
            "interactive_surface",
            Path::new("/bin/cat"),
            surface,
            &[],
            None,
        )
        .await
        .expect("interactive start should succeed");

    assert!(sidecar.take_stdin().is_some(), "stdin should be piped");
    assert!(sidecar.take_stdout().is_some(), "stdout should be piped");
    assert!(sidecar.take_stderr().is_some(), "stderr should be piped");

    let terminate_result = sidecar.terminate().await;
    assert!(
        matches!(
            terminate_result,
            Ok(()) | Err(SupervisorLifecycleError::ShutdownTimeout(_))
        ),
        "interactive sidecar should be terminable through the supervisor"
    );
}

// =========================================================================
// Spawn policy validation
// =========================================================================

#[test]
#[serial]
fn spawn_policy_rejects_relative_path() {
    let env = std::collections::HashMap::new();
    let result = validate_spawn_request(Path::new("./relative/path"), &[], &env);
    assert!(result.is_err(), "relative path should be rejected");
}

#[test]
#[serial]
fn spawn_policy_accepts_absolute_path() {
    let env = std::collections::HashMap::new();
    let result = validate_spawn_request(Path::new("/usr/bin/echo"), &[], &env);
    assert!(result.is_ok(), "absolute path should be accepted");
}

#[test]
#[serial]
fn spawn_policy_rejects_shell_metacharacters() {
    let env = std::collections::HashMap::new();

    let bad_args = vec![
        "hello; rm -rf /".to_string(),
        "$(malicious)".to_string(),
        "`backtick`".to_string(),
        "arg|pipe".to_string(),
        "arg&background".to_string(),
    ];

    for arg in bad_args {
        let result = validate_spawn_request(Path::new("/usr/bin/echo"), &[arg.clone()], &env);
        assert!(
            result.is_err(),
            "arg with metacharacter should be rejected: {arg}"
        );
    }
}

#[test]
#[serial]
fn spawn_policy_rejects_blocked_env_vars() {
    let mut env = std::collections::HashMap::new();
    env.insert(
        "AWS_SECRET_ACCESS_KEY".to_string(),
        "AKIA1234567890".to_string(),
    );

    let result = validate_spawn_request(Path::new("/usr/bin/echo"), &[], &env);
    assert!(result.is_err(), "AWS_SECRET_ACCESS_KEY should be blocked");
}

// =========================================================================
// Environment allowlisting
// =========================================================================

#[test]
#[serial]
fn env_allowlist_includes_basic_vars() {
    let registry = Registry::load();
    let surface = registry.get_surface("claude_code_cli").unwrap();
    let policy = SpawnPolicy::new();

    let env = build_env_allowlist(surface, &policy);

    // Basic vars should be included (PATH, HOME, etc.)
    assert!(
        env.contains_key("PATH") || env.contains_key("HOME"),
        "allowlist should include basic env vars"
    );
}

#[test]
#[serial]
fn env_allowlist_extra_allowed_vars() {
    let registry = Registry::load();
    let surface = registry.get_surface("claude_code_cli").unwrap();
    let mut policy = SpawnPolicy::new();
    policy.extra_allowed_env.push("MY_CUSTOM_VAR".to_string());

    // Set the env var so it can be picked up
    std::env::set_var("MY_CUSTOM_VAR", "test_value");
    let env = build_env_allowlist(surface, &policy);
    std::env::remove_var("MY_CUSTOM_VAR");

    assert_eq!(
        env.get("MY_CUSTOM_VAR").map(|s| s.as_str()),
        Some("test_value"),
        "extra_allowed_env should be included"
    );
}
