#!/usr/bin/env bash
set -euo pipefail

CLI_PATH="${CLAUDE_CLI_PATH:-}"
if [[ -z "$CLI_PATH" ]]; then
  CLI_PATH="$(command -v claude || true)"
fi

if [[ -z "$CLI_PATH" ]]; then
  echo "[compat][claude-code] skipped: claude CLI not found"
  exit 0
fi

echo "[compat][claude-code] using $CLI_PATH"
"$CLI_PATH" --version >/dev/null
echo "[compat][claude-code] version check passed"
