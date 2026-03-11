use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::platform::{PtySize, SpawnRequest};

#[derive(Debug, Clone)]
pub struct ShellLaunchConfig {
    pub request: SpawnRequest,
    pub display_shell: String,
}

pub fn build_shell_spawn_request(
    shell: &str,
    working_dir: &Path,
) -> Result<ShellLaunchConfig, String> {
    let support_root = shell_support_root()?;
    build_shell_spawn_request_in_root(shell, working_dir, &support_root)
}

fn build_shell_spawn_request_in_root(
    shell: &str,
    working_dir: &Path,
    support_root: &Path,
) -> Result<ShellLaunchConfig, String> {
    let shell_name = Path::new(shell)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    let cwd = Some(working_dir.to_string_lossy().to_string());

    match shell_name {
        "zsh" => {
            let zsh_dir = support_root.join("zsh");
            fs::create_dir_all(&zsh_dir)
                .map_err(|error| format!("failed to create zsh bootstrap dir: {error}"))?;
            write_if_changed(&zsh_dir.join(".zshenv"), ZSHENV_CONTENT)?;
            write_if_changed(&zsh_dir.join(".zshrc"), ZSHRC_CONTENT)?;
            write_if_changed(&zsh_dir.join("kartix.zsh"), ZSH_INTEGRATION_CONTENT)?;

            let mut env = HashMap::new();
            env.insert("ZDOTDIR".to_string(), zsh_dir.to_string_lossy().to_string());

            Ok(ShellLaunchConfig {
                request: SpawnRequest {
                    program: shell.to_string(),
                    args: vec!["-i".to_string()],
                    cwd,
                    env,
                    size: PtySize::default(),
                },
                display_shell: shell.to_string(),
            })
        }
        "bash" => {
            let bash_dir = support_root.join("bash");
            fs::create_dir_all(&bash_dir)
                .map_err(|error| format!("failed to create bash bootstrap dir: {error}"))?;
            write_if_changed(&bash_dir.join("kartix.bashrc"), BASHRC_CONTENT)?;
            write_if_changed(&bash_dir.join("kartix.bash"), BASH_INTEGRATION_CONTENT)?;

            let bash_dir_string = bash_dir.to_string_lossy().to_string();
            let bashrc_path = bash_dir.join("kartix.bashrc").to_string_lossy().to_string();
            let mut env = HashMap::new();
            env.insert("KARTIX_BASHRC_DIR".to_string(), bash_dir_string);

            Ok(ShellLaunchConfig {
                request: SpawnRequest {
                    program: shell.to_string(),
                    args: vec!["--rcfile".to_string(), bashrc_path, "-i".to_string()],
                    cwd,
                    env,
                    size: PtySize::default(),
                },
                display_shell: shell.to_string(),
            })
        }
        _ => Ok(ShellLaunchConfig {
            request: SpawnRequest {
                program: shell.to_string(),
                args: Vec::new(),
                cwd,
                env: HashMap::new(),
                size: PtySize::default(),
            },
            display_shell: shell.to_string(),
        }),
    }
}

fn shell_support_root() -> Result<PathBuf, String> {
    let base = dirs::data_dir()
        .ok_or_else(|| "failed to resolve data directory for shell bootstrap".to_string())?;
    Ok(base.join("com.kartix.terminal").join("shell-bootstrap"))
}

fn write_if_changed(path: &Path, content: &str) -> Result<(), String> {
    if path.exists() {
        let existing = fs::read_to_string(path)
            .map_err(|error| format!("failed to read {}: {error}", path.display()))?;
        if existing == content {
            return Ok(());
        }
    }

    fs::write(path, content).map_err(|error| format!("failed to write {}: {error}", path.display()))
}

const ZSHENV_CONTENT: &str = r#"if [[ -f "$HOME/.zshenv" ]]; then
  source "$HOME/.zshenv"
fi
"#;

const ZSHRC_CONTENT: &str = r#"# Keep Kartix-managed PTYs non-interactive even when the user's
# personal zsh setup would normally prompt for maintenance actions.
export DISABLE_AUTO_UPDATE=true
export DISABLE_UPDATE_PROMPT=true
export ZSH_DISABLE_COMPFIX=true

if [[ -f "$HOME/.zshrc" ]]; then
  source "$HOME/.zshrc"
fi

if [[ -f "$ZDOTDIR/kartix.zsh" ]]; then
  source "$ZDOTDIR/kartix.zsh"
fi
"#;

const ZSH_INTEGRATION_CONTENT: &str = r#"if [[ -n "${KARTIX_ZSH_INTEGRATION_LOADED:-}" ]]; then
  return 0
fi
typeset -g KARTIX_ZSH_INTEGRATION_LOADED=1
typeset -g __kartix_command_running=0

__kartix_emit_osc133() {
  printf '\033]133;%s\a' "$1"
}

__kartix_escape_osc_text() {
  local text="$1"
  text=${text//$'\a'/ }
  text=${text//$'\e'/ }
  text=${text//$'\r'/ }
  text=${text//$'\n'/ }
  text=${text//$'\t'/ }
  printf '%s' "$text"
}

__kartix_emit_cwd() {
  printf '\033]7;file://%s%s\a' "${HOST:-localhost}" "$PWD"
}

__kartix_preexec() {
  local command_text="$1"
  __kartix_emit_osc133 "B;$(__kartix_escape_osc_text "$command_text")"
  typeset -g __kartix_command_running=1
}

__kartix_precmd() {
  local exit_code=$?
  if (( __kartix_command_running )); then
    __kartix_emit_osc133 "D;${exit_code}"
    typeset -g __kartix_command_running=0
  fi
  __kartix_emit_osc133 "A"
  __kartix_emit_cwd
}

autoload -Uz add-zsh-hook
add-zsh-hook preexec __kartix_preexec
add-zsh-hook precmd __kartix_precmd
"#;

const BASHRC_CONTENT: &str = r#"if [[ -f "$HOME/.bashrc" ]]; then
  source "$HOME/.bashrc"
fi

if [[ -n "${KARTIX_BASHRC_DIR:-}" && -f "$KARTIX_BASHRC_DIR/kartix.bash" ]]; then
  source "$KARTIX_BASHRC_DIR/kartix.bash"
fi
"#;

const BASH_INTEGRATION_CONTENT: &str = r#"if [[ -n "${KARTIX_BASH_INTEGRATION_LOADED:-}" ]]; then
  return 0
fi
KARTIX_BASH_INTEGRATION_LOADED=1
__kartix_command_running=0
__kartix_in_precmd=0

__kartix_emit_osc133() {
  printf '\033]133;%s\a' "$1"
}

__kartix_escape_osc_text() {
  local text="$1"
  text=${text//$'\a'/ }
  text=${text//$'\e'/ }
  text=${text//$'\r'/ }
  text=${text//$'\n'/ }
  text=${text//$'\t'/ }
  printf '%s' "$text"
}

__kartix_emit_cwd() {
  printf '\033]7;file://%s%s\a' "${HOSTNAME:-localhost}" "$PWD"
}

__kartix_precmd() {
  local exit_code=$?
  __kartix_in_precmd=1
  if [[ $__kartix_command_running -eq 1 ]]; then
    __kartix_emit_osc133 "D;${exit_code}"
    __kartix_command_running=0
  fi
  __kartix_emit_osc133 "A"
  __kartix_emit_cwd
  __kartix_in_precmd=0
}

__kartix_preexec() {
  if [[ $__kartix_in_precmd -eq 1 ]]; then
    return
  fi
  case "$BASH_COMMAND" in
    __kartix_precmd*|__kartix_preexec*)
      return
      ;;
  esac
  if [[ $__kartix_command_running -eq 0 ]]; then
    __kartix_emit_osc133 "B;$(__kartix_escape_osc_text "$BASH_COMMAND")"
    __kartix_command_running=1
  fi
}

trap '__kartix_preexec' DEBUG
if [[ -n "${PROMPT_COMMAND:-}" ]]; then
  PROMPT_COMMAND="__kartix_precmd;${PROMPT_COMMAND}"
else
  PROMPT_COMMAND="__kartix_precmd"
fi
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_root(label: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("time should move forward")
            .as_nanos();
        let path = std::env::temp_dir().join(format!("kartix-{label}-{unique}"));
        fs::create_dir_all(&path).expect("temp root should be created");
        path
    }

    #[test]
    fn zsh_launch_uses_bootstrap_zdotdir() {
        let root = temp_root("zsh-bootstrap");
        let working_dir = PathBuf::from("/tmp/project");

        let config = build_shell_spawn_request_in_root("/bin/zsh", &working_dir, &root)
            .expect("zsh launch should be built");

        assert_eq!(config.request.program, "/bin/zsh");
        assert_eq!(config.request.args, vec!["-i"]);
        assert_eq!(config.request.cwd.as_deref(), Some("/tmp/project"));
        assert_eq!(
            config.request.env.get("ZDOTDIR"),
            Some(&root.join("zsh").to_string_lossy().to_string())
        );
        assert!(root.join("zsh").join(".zshenv").exists());
        assert!(root.join("zsh").join(".zshrc").exists());
        assert!(root.join("zsh").join("kartix.zsh").exists());
        let zshrc = fs::read_to_string(root.join("zsh").join(".zshrc"))
            .expect("zsh bootstrap rc should be readable");
        assert!(zshrc.contains("DISABLE_AUTO_UPDATE=true"));
        assert!(zshrc.contains("DISABLE_UPDATE_PROMPT=true"));
        assert!(zshrc.contains("ZSH_DISABLE_COMPFIX=true"));
        let integration = fs::read_to_string(root.join("zsh").join("kartix.zsh"))
            .expect("zsh integration should be readable");
        assert!(integration.contains("__kartix_escape_osc_text"));
        assert!(integration.contains("B;$(__kartix_escape_osc_text \"$command_text\")"));

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn bash_launch_uses_bootstrap_rcfile() {
        let root = temp_root("bash-bootstrap");
        let working_dir = PathBuf::from("/tmp/project");

        let config = build_shell_spawn_request_in_root("/bin/bash", &working_dir, &root)
            .expect("bash launch should be built");

        assert_eq!(config.request.program, "/bin/bash");
        assert_eq!(config.request.args[0], "--rcfile");
        assert_eq!(config.request.args[2], "-i");
        assert_eq!(
            config.request.env.get("KARTIX_BASHRC_DIR"),
            Some(&root.join("bash").to_string_lossy().to_string())
        );
        assert!(root.join("bash").join("kartix.bashrc").exists());
        assert!(root.join("bash").join("kartix.bash").exists());
        let integration = fs::read_to_string(root.join("bash").join("kartix.bash"))
            .expect("bash integration should be readable");
        assert!(integration.contains("__kartix_escape_osc_text"));
        assert!(integration.contains("B;$(__kartix_escape_osc_text \"$BASH_COMMAND\")"));

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn unsupported_shells_fall_back_to_plain_spawn() {
        let root = temp_root("fallback-bootstrap");
        let working_dir = PathBuf::from("/tmp/project");

        let config = build_shell_spawn_request_in_root("/usr/bin/fish", &working_dir, &root)
            .expect("unsupported shell should still build");

        assert_eq!(config.request.program, "/usr/bin/fish");
        assert!(config.request.args.is_empty());
        assert!(config.request.env.is_empty());

        let _ = fs::remove_dir_all(root);
    }
}
