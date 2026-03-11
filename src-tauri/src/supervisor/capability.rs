// src-tauri/src/supervisor/capability.rs
//
// Spawn-policy validation and environment allowlist management.

use std::collections::HashMap;
use std::path::Path;

use thiserror::Error;
use tracing::warn;

use crate::provider::IntegrationSurface;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug, Error)]
pub enum CapabilityError {
    #[error("binary path is not absolute: `{0}`")]
    PathNotAbsolute(String),

    #[error("argument at index {index} contains shell metacharacters: `{value}`")]
    ShellMetacharacter { index: usize, value: String },

    #[error("environment variable `{0}` is blocked")]
    BlockedEnvVar(String),

    #[error("environment variable `{0}` is not in the allowlist")]
    EnvNotAllowed(String),
}

pub type CapabilityResult<T> = Result<T, CapabilityError>;

// ---------------------------------------------------------------------------
// Blocked environment variables — never pass these to a sidecar
// ---------------------------------------------------------------------------

/// Environment variables that must **never** be forwarded to a sidecar child
/// process. These typically carry internal tokens, other provider credentials,
/// or Tauri-internal state.
pub const BLOCKED_ENV_VARS: &[&str] = &[
    // Internal / framework
    "TAURI_PRIVATE_KEY",
    "TAURI_KEY_PASSWORD",
    "TAURI_SIGNING_PRIVATE_KEY",
    // Cloud provider credentials that belong to the host, not the sidecar
    "AWS_SECRET_ACCESS_KEY",
    "AWS_SESSION_TOKEN",
    "GOOGLE_APPLICATION_CREDENTIALS",
    "AZURE_CLIENT_SECRET",
    // Database / secrets
    "DATABASE_URL",
    "VAULT_TOKEN",
    "VAULT_ADDR",
    // CI tokens
    "GITHUB_TOKEN",
    "GITLAB_TOKEN",
    "ACTIONS_ID_TOKEN_REQUEST_TOKEN",
    // Docker
    "DOCKER_AUTH_CONFIG",
    // NPM
    "NPM_TOKEN",
    // Misc
    "SENTRY_DSN",
    "DATADOG_API_KEY",
    "DD_API_KEY",
    "NEWRELIC_LICENSE_KEY",
];

// ---------------------------------------------------------------------------
// Shell metacharacters
// ---------------------------------------------------------------------------

/// Characters that must not appear in sidecar arguments (prevents shell
/// injection when arguments are accidentally passed through a shell).
const SHELL_META: &[char] = &[
    '|', '&', ';', '$', '`', '(', ')', '{', '}', '<', '>', '\n', '\r', '!', '\\',
];

// ---------------------------------------------------------------------------
// Environment allowlist categories
// ---------------------------------------------------------------------------

/// Category 1: Shell / OS basics.
const CAT1_SHELL_OS: &[&str] = &[
    "HOME", "PATH", "TERM", "LANG", "LC_ALL", "LC_CTYPE", "SHELL", "USER", "LOGNAME", "TMPDIR",
    "TEMP", "TMP",
];

/// XDG prefix — any var starting with `XDG_` is in category 1.
const XDG_PREFIX: &str = "XDG_";

/// Category 2: Provider auth (BYOK API keys).
///
/// Each provider surface may reference API key env vars. We maintain a static
/// mapping here keyed by provider name.
fn provider_auth_vars(provider: &str) -> &'static [&'static str] {
    match provider {
        "claude" => &["ANTHROPIC_API_KEY"],
        "codex" => &["OPENAI_API_KEY"],
        "gemini" => &["GEMINI_API_KEY", "GOOGLE_API_KEY"],
        _ => &[],
    }
}

/// Category 3: Dev toolchain.
const CAT3_DEV_TOOLCHAIN: &[&str] = &[
    "GIT_EXEC_PATH",
    "GIT_SSH",
    "GIT_SSH_COMMAND",
    "SSH_AUTH_SOCK",
    "SSH_AGENT_PID",
    "CARGO_HOME",
    "RUSTUP_HOME",
    "GOPATH",
    "GOROOT",
    "NVM_DIR",
    "VOLTA_HOME",
    "NODE_PATH",
    "PYTHONPATH",
    "VIRTUAL_ENV",
    "CONDA_DEFAULT_ENV",
    "CONDA_PREFIX",
    "JAVA_HOME",
    "DOTNET_ROOT",
    "EDITOR",
    "VISUAL",
];

/// Category 4: Network / proxy.
const CAT4_NETWORK_PROXY: &[&str] = &[
    "HTTP_PROXY",
    "http_proxy",
    "HTTPS_PROXY",
    "https_proxy",
    "NO_PROXY",
    "no_proxy",
    "ALL_PROXY",
    "all_proxy",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
    "REQUESTS_CA_BUNDLE",
    "NODE_EXTRA_CA_CERTS",
    "CURL_CA_BUNDLE",
];

// ---------------------------------------------------------------------------
// SpawnPolicy
// ---------------------------------------------------------------------------

/// Validates spawn requests against security policies.
#[derive(Debug, Clone, Default)]
pub struct SpawnPolicy {
    /// Extra env var names that should be allowed beyond the standard
    /// categories (for advanced users / future extensibility).
    pub extra_allowed_env: Vec<String>,
}

impl SpawnPolicy {
    pub fn new() -> Self {
        Self::default()
    }
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Build the environment allowlist for a given integration surface.
///
/// Reads the current process environment and returns only the variables that
/// fall into one of the four allowed categories (plus any XDG_* vars).
pub fn build_env_allowlist(
    surface: &IntegrationSurface,
    policy: &SpawnPolicy,
) -> HashMap<String, String> {
    let mut out = HashMap::new();

    let mut allowed_names: Vec<&str> = Vec::with_capacity(64);

    // Category 1
    allowed_names.extend_from_slice(CAT1_SHELL_OS);

    // Category 2
    allowed_names.extend_from_slice(provider_auth_vars(&surface.provider));

    // Category 3
    allowed_names.extend_from_slice(CAT3_DEV_TOOLCHAIN);

    // Category 4
    allowed_names.extend_from_slice(CAT4_NETWORK_PROXY);

    // Collect from the current process environment
    for (key, value) in std::env::vars() {
        // Always skip blocked vars
        if BLOCKED_ENV_VARS.contains(&key.as_str()) {
            continue;
        }

        // XDG_* wildcard (category 1)
        if key.starts_with(XDG_PREFIX) {
            out.insert(key, value);
            continue;
        }

        if allowed_names.contains(&key.as_str())
            || policy
                .extra_allowed_env
                .iter()
                .any(|allowed| allowed == &key)
        {
            out.insert(key, value);
        }
    }

    out
}

/// Validate a spawn request before invoking the process.
///
/// Checks:
/// 1. `path` is absolute.
/// 2. No argument contains shell metacharacters.
/// 3. Every env var key is in the allowlist (not blocked).
pub fn validate_spawn_request(
    path: &Path,
    args: &[String],
    env: &HashMap<String, String>,
) -> CapabilityResult<()> {
    // 1. Absolute path
    if !path.is_absolute() {
        return Err(CapabilityError::PathNotAbsolute(path.display().to_string()));
    }

    // 2. Shell metacharacter check on arguments
    for (index, arg) in args.iter().enumerate() {
        if arg.contains(SHELL_META) {
            return Err(CapabilityError::ShellMetacharacter {
                index,
                value: arg.clone(),
            });
        }
    }

    // 3. Blocked env vars
    for key in env.keys() {
        if BLOCKED_ENV_VARS.contains(&key.as_str()) {
            warn!(var = %key, "blocked environment variable in spawn request");
            return Err(CapabilityError::BlockedEnvVar(key.clone()));
        }
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_relative_path() {
        let result = validate_spawn_request(Path::new("bin/claude"), &[], &HashMap::new());
        assert!(matches!(result, Err(CapabilityError::PathNotAbsolute(_))));
    }

    #[test]
    fn accept_absolute_path() {
        let result = validate_spawn_request(
            Path::new("/usr/local/bin/claude"),
            &["--help".to_string()],
            &HashMap::new(),
        );
        assert!(result.is_ok());
    }

    #[test]
    fn reject_metacharacter_in_args() {
        let result = validate_spawn_request(
            Path::new("/usr/bin/echo"),
            &["hello; rm -rf /".to_string()],
            &HashMap::new(),
        );
        assert!(matches!(
            result,
            Err(CapabilityError::ShellMetacharacter { .. })
        ));
    }

    #[test]
    fn reject_pipe_in_args() {
        let result = validate_spawn_request(
            Path::new("/usr/bin/echo"),
            &["hello | cat".to_string()],
            &HashMap::new(),
        );
        assert!(matches!(
            result,
            Err(CapabilityError::ShellMetacharacter { .. })
        ));
    }

    #[test]
    fn reject_blocked_env_var() {
        let mut env = HashMap::new();
        env.insert("AWS_SECRET_ACCESS_KEY".to_string(), "secret".to_string());
        let result = validate_spawn_request(Path::new("/usr/local/bin/claude"), &[], &env);
        assert!(matches!(result, Err(CapabilityError::BlockedEnvVar(_))));
    }

    #[test]
    fn accept_clean_env() {
        let mut env = HashMap::new();
        env.insert("HOME".to_string(), "/Users/test".to_string());
        env.insert("PATH".to_string(), "/usr/bin".to_string());
        let result = validate_spawn_request(Path::new("/usr/local/bin/claude"), &[], &env);
        assert!(result.is_ok());
    }

    #[test]
    fn blocked_vars_are_known() {
        // Sanity: make sure BLOCKED_ENV_VARS is non-empty
        assert_ne!(BLOCKED_ENV_VARS.len(), 0);
    }

    #[test]
    fn extra_allowed_env_is_honored() {
        let mut surface: IntegrationSurface = toml::from_str(
            r#"
provider = "claude"
transport = "cli"
display_name = "Claude Code"
doc_url = "https://code.claude.com/docs"
last_verified = "2026-03-09"

[capabilities.session_scoped_scheduling]
level = "unknown"
[capabilities.noninteractive_scripting]
level = "unknown"
[capabilities.streaming_output]
level = "unknown"
[capabilities.structured_output]
level = "unknown"
[capabilities.mcp_support]
level = "unknown"
[capabilities.hooks_or_plugins]
level = "unknown"
[capabilities.context_compression]
level = "unknown"
[capabilities.durable_session_checkpoint]
level = "unknown"
[capabilities.subagent_spawning]
level = "unknown"
[capabilities.tool_execution]
level = "unknown"
"#,
        )
        .expect("surface should parse");
        surface.auth_modes = Vec::new();
        surface.install_channels = Vec::new();

        let key = "KARTIX_TEST_EXTRA_ENV";
        let value = "allowed-value";
        std::env::set_var(key, value);

        let mut policy = SpawnPolicy::new();
        policy.extra_allowed_env.push(key.to_string());

        let env = build_env_allowlist(&surface, &policy);

        assert_eq!(env.get(key), Some(&value.to_string()));

        std::env::remove_var(key);
    }
}
