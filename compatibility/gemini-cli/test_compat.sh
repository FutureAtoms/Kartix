#!/usr/bin/env bash
set -euo pipefail

CLI_PATH="${GEMINI_CLI_PATH:-}"
if [[ -z "$CLI_PATH" ]]; then
  CLI_PATH="$(command -v gemini || true)"
fi

if [[ -z "$CLI_PATH" ]]; then
  echo "[compat][gemini-cli] skipped: gemini CLI not found"
  exit 0
fi

echo "[compat][gemini-cli] using $CLI_PATH"
"$CLI_PATH" --version >/dev/null
echo "[compat][gemini-cli] version check passed"
