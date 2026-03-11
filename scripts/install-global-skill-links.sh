#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/.." && pwd)"
skill_src="$repo_root/.agents/skills/macos-native-app-qa"
claude_cmd_src="$skill_src/assets/claude-command.md"

install_link() {
  local source="$1"
  local target="$2"

  if [[ ! -e "$source" ]]; then
    echo "Source not found: $source" >&2
    exit 1
  fi

  if [[ -L "$target" ]]; then
    local current_target
    current_target="$(readlink "$target")"
    if [[ "$current_target" == "$source" ]]; then
      return 0
    fi
    rm -f "$target"
  elif [[ -e "$target" ]]; then
    echo "Refusing to replace non-symlink target: $target" >&2
    exit 1
  fi

  ln -s "$source" "$target"
}

if [[ ! -d "$skill_src" ]]; then
  echo "Skill source not found: $skill_src" >&2
  exit 1
fi

if [[ ! -f "$claude_cmd_src" ]]; then
  echo "Claude command source not found: $claude_cmd_src" >&2
  exit 1
fi

mkdir -p "$HOME/.codex/skills" "$HOME/.claude/skills" "$HOME/.claude/commands"

install_link "$skill_src" "$HOME/.codex/skills/macos-native-app-qa"
install_link "$skill_src" "$HOME/.claude/skills/macos-native-app-qa"
install_link "$claude_cmd_src" "$HOME/.claude/commands/native-app-qa.md"

echo "Installed:"
echo "  Codex skill   -> $HOME/.codex/skills/macos-native-app-qa"
echo "  Claude skill  -> $HOME/.claude/skills/macos-native-app-qa"
echo "  Claude command -> $HOME/.claude/commands/native-app-qa.md"
