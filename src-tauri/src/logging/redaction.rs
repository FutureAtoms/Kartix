// src-tauri/src/logging/redaction.rs
//
// Utilities for scrubbing sensitive data from log output.

/// Replace values of well-known environment variable patterns with `[REDACTED]`.
///
/// Matches patterns like `KEY=value` where KEY looks like a secret-bearing
/// variable (contains `SECRET`, `TOKEN`, `PASSWORD`, `API_KEY`, `CREDENTIAL`,
/// etc.).
pub fn redact_env_vars(text: &str) -> String {
    // Regex: SOME_SECRET_NAME=<value-until-whitespace-or-end>
    let re = regex_lite::Regex::new(
        r"(?i)((?:SECRET|TOKEN|PASSWORD|API_KEY|APIKEY|CREDENTIAL|AUTH)[A-Z0-9_]*)=(\S+)",
    )
    .expect("redaction regex is valid");

    re.replace_all(text, "$1=[REDACTED]").into_owned()
}

/// Replace the user's home directory path with `~`.
pub fn redact_paths(text: &str) -> String {
    match dirs::home_dir() {
        Some(home) => {
            let home_str = home.to_string_lossy();
            text.replace(home_str.as_ref(), "~")
        }
        None => text.to_string(),
    }
}

/// Replace strings that look like API keys or tokens with `[REDACTED]`.
///
/// Heuristic patterns matched:
/// - `sk-...` (OpenAI-style keys)
/// - `ghp_...` / `gho_...` (GitHub tokens)
/// - `xoxb-...` / `xoxp-...` (Slack tokens)
/// - Long hex or base64-ish strings preceded by common key labels
pub fn redact_secrets(text: &str) -> String {
    let re = regex_lite::Regex::new(
        r"(?i)\b(sk-[A-Za-z0-9_-]{20,}|ghp_[A-Za-z0-9]{36,}|gho_[A-Za-z0-9]{36,}|xox[bp]-[A-Za-z0-9\-]{20,}|eyJ[A-Za-z0-9_-]{20,}\.eyJ[A-Za-z0-9_-]{20,}\.[A-Za-z0-9_-]{20,})\b",
    )
    .expect("secret regex is valid");

    re.replace_all(text, "[REDACTED]").into_owned()
}

/// Apply the standard production log redaction pipeline to free-form text.
pub fn redact_for_log(text: &str) -> String {
    let with_redacted_env = redact_env_vars(text);
    let with_redacted_secrets = redact_secrets(&with_redacted_env);
    redact_paths(&with_redacted_secrets)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_redact_env_vars() {
        let input = "MY_SECRET=hunter2 NORMAL_VAR=hello API_KEY_OPENAI=sk-abc123";
        let output = redact_env_vars(input);
        assert!(output.contains("MY_SECRET=[REDACTED]"));
        assert!(output.contains("API_KEY_OPENAI=[REDACTED]"));
        assert!(output.contains("NORMAL_VAR=hello"));
    }

    #[test]
    fn test_redact_secrets() {
        let input = "key is sk-abcdefghij1234567890abc and token ghp_AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA done";
        let output = redact_secrets(input);
        assert!(!output.contains("sk-abcdefghij"));
        assert!(!output.contains("ghp_AAAA"));
        assert_eq!(output.matches("[REDACTED]").count(), 2);
    }

    #[test]
    fn test_redact_paths_replaces_home() {
        if let Some(home) = dirs::home_dir() {
            let input = format!("{}/some/path/file.txt", home.display());
            let output = redact_paths(&input);
            assert!(output.starts_with("~/some/path/file.txt"));
            assert!(!output.contains(&home.to_string_lossy().as_ref().to_string()));
        }
    }

    #[test]
    fn test_redact_paths_leaves_non_home_paths() {
        let input = "/usr/local/bin/some_tool";
        let output = redact_paths(input);
        assert_eq!(output, input);
    }

    #[test]
    fn test_redact_env_vars_no_secrets() {
        let input = "NORMAL_VAR=hello OTHER=world";
        let output = redact_env_vars(input);
        assert_eq!(output, input);
    }

    #[test]
    fn test_redact_secrets_no_secrets() {
        let input = "this is a normal log line with nothing to redact";
        let output = redact_secrets(input);
        assert_eq!(output, input);
    }

    #[test]
    fn test_redact_env_vars_password() {
        let input = "DB_PASSWORD=mypass123";
        let output = redact_env_vars(input);
        assert!(output.contains("PASSWORD=[REDACTED]"));
        assert!(!output.contains("mypass123"));
    }

    #[test]
    fn test_redact_env_vars_credential() {
        let input = "MY_CREDENTIAL=abc123";
        let output = redact_env_vars(input);
        assert!(output.contains("CREDENTIAL=[REDACTED]"));
    }

    #[test]
    fn test_redact_secrets_jwt() {
        let input = "Bearer eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U";
        let output = redact_secrets(input);
        assert!(output.contains("[REDACTED]"));
        assert!(!output.contains("eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9"));
    }

    #[test]
    fn test_redact_empty_string() {
        assert_eq!(redact_env_vars(""), "");
        assert_eq!(redact_secrets(""), "");
        assert_eq!(redact_paths(""), "");
        assert_eq!(redact_for_log(""), "");
    }

    #[test]
    fn test_redact_env_vars_token() {
        let input = "AUTH_TOKEN=some-long-auth-token-value";
        let output = redact_env_vars(input);
        assert!(output.contains("AUTH_TOKEN=[REDACTED]"));
        assert!(!output.contains("some-long-auth-token-value"));
    }

    #[test]
    fn test_redact_for_log_combines_secret_and_path_scrubbing() {
        let input = match dirs::home_dir() {
            Some(home) => format!(
                "AUTH_TOKEN=abc123 path={}/project key=sk-abcdefghijklmnopqrstuvwxyz",
                home.display()
            ),
            None => "AUTH_TOKEN=abc123 key=sk-abcdefghijklmnopqrstuvwxyz".to_string(),
        };
        let output = redact_for_log(&input);
        assert!(output.contains("AUTH_TOKEN=[REDACTED]"));
        assert!(output.contains("[REDACTED]"));
        assert!(!output.contains("abc123"));
        assert!(!output.contains("sk-abcdefghijklmnopqrstuvwxyz"));
        if dirs::home_dir().is_some() {
            assert!(output.contains("~/project"));
        }
    }
}
