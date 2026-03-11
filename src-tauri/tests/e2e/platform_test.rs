// tests/e2e/platform_test.rs
//
// End-to-end tests for platform abstraction layer:
// - PlatformServices creation
// - ShellAdapter (shell detection, env)
// - PathEnv (directories, separator)
// - SecretStore trait (via platform)

use kartix_lib::platform::{self};
use serial_test::serial;

#[test]
#[serial]
fn create_platform_returns_all_services() {
    // This tests that the platform factory works without panicking
    let _platform = platform::create_platform();
}

// =========================================================================
// PathEnv
// =========================================================================

#[test]
#[serial]
fn path_env_separator_is_colon_on_unix() {
    let platform = platform::create_platform();
    assert_eq!(platform.path_env.path_separator(), ':');
}

#[test]
#[serial]
fn path_env_home_dir_exists() {
    let platform = platform::create_platform();
    let home = platform
        .path_env
        .home_dir()
        .expect("home_dir should succeed");
    assert!(home.exists(), "home directory should exist: {:?}", home);
    assert!(home.is_dir(), "home should be a directory");
}

#[test]
#[serial]
fn path_env_temp_dir_exists() {
    let platform = platform::create_platform();
    let temp = platform.path_env.temp_dir();
    assert!(temp.exists(), "temp directory should exist: {:?}", temp);
}

#[test]
#[serial]
fn path_env_config_dir_exists() {
    let platform = platform::create_platform();
    let config = platform
        .path_env
        .config_dir()
        .expect("config_dir should succeed");
    assert!(
        config.exists(),
        "config directory should exist: {:?}",
        config
    );
}

#[test]
#[serial]
fn path_env_cache_dir_exists() {
    let platform = platform::create_platform();
    let cache = platform
        .path_env
        .cache_dir()
        .expect("cache_dir should succeed");
    assert!(cache.exists(), "cache directory should exist: {:?}", cache);
}

#[test]
#[serial]
fn path_env_line_ending_is_lf_on_unix() {
    let platform = platform::create_platform();
    assert_eq!(platform.path_env.line_ending(), "\n");
}

// =========================================================================
// ShellAdapter
// =========================================================================

#[tokio::test]
#[serial]
async fn shell_adapter_detects_default_shell() {
    let platform = platform::create_platform();
    let shell_info = platform
        .shell
        .default_shell()
        .await
        .expect("should detect shell");

    assert!(
        shell_info.path.exists(),
        "detected shell path should exist: {:?}",
        shell_info.path
    );
    assert!(
        !shell_info.name.is_empty(),
        "shell name should not be empty"
    );
    eprintln!(
        "Detected shell: {} at {:?}",
        shell_info.name, shell_info.path
    );
}

#[tokio::test]
#[serial]
async fn shell_adapter_rc_file_path_resolves() {
    let platform = platform::create_platform();
    let shell_info = platform.shell.default_shell().await.unwrap();

    let rc = platform.shell.rc_file_path(&shell_info).await;
    match rc {
        Ok(path) => {
            eprintln!("RC file path: {:?}", path);
            // Path may or may not exist, but should be under home
            let home = dirs::home_dir().unwrap();
            assert!(
                path.starts_with(&home),
                "RC file should be under home: {:?}",
                path
            );
        }
        Err(e) => {
            eprintln!("RC file resolution failed (acceptable for some shells): {e}");
        }
    }
}

#[tokio::test]
#[serial]
async fn shell_adapter_env_contains_path() {
    let platform = platform::create_platform();
    let env = platform
        .shell
        .shell_env()
        .await
        .expect("shell_env should succeed");

    assert!(env.contains_key("PATH"), "shell env should contain PATH");
    let path_val = env.get("PATH").unwrap();
    assert!(!path_val.is_empty(), "PATH should not be empty");
    assert!(
        path_val.contains("/usr"),
        "PATH should contain /usr: {path_val}"
    );
    eprintln!("Shell PATH has {} entries", path_val.split(':').count());
}
