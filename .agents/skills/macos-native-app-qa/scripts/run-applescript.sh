#!/usr/bin/env bash
set -euo pipefail

if ! command -v osascript >/dev/null 2>&1; then
  echo "osascript is required" >&2
  exit 1
fi

if [[ $# -eq 0 && ! -t 0 ]]; then
  exec osascript
fi

exec osascript "$@"
