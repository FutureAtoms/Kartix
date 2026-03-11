#!/usr/bin/env bash
set -euo pipefail

CLI_PATH="${CODEX_CLI_PATH:-}"
if [[ -z "$CLI_PATH" ]]; then
  CLI_PATH="$(command -v codex || true)"
fi

if [[ -z "$CLI_PATH" ]]; then
  echo "[compat][codex] skipped: codex CLI not found"
  exit 0
fi

echo "[compat][codex] using $CLI_PATH"
"$CLI_PATH" --version >/dev/null
echo "[compat][codex] version check passed"
