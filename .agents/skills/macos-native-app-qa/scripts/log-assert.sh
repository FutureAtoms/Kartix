#!/usr/bin/env bash
set -euo pipefail

usage() {
  cat <<'EOF'
Usage:
  log-assert.sh LOG_PATH PATTERN [--regex] [--count-at-least N]
EOF
}

if [[ $# -lt 2 ]]; then
  usage >&2
  exit 1
fi

log_path="$1"
pattern="$2"
shift 2

use_regex=0
count_at_least=""

while (($#)); do
  case "$1" in
    --regex)
      use_regex=1
      shift
      ;;
    --count-at-least)
      count_at_least="${2:-}"
      shift 2
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "Unknown argument: $1" >&2
      usage >&2
      exit 1
      ;;
  esac
done

if [[ ! -f "$log_path" ]]; then
  echo "Log file not found: $log_path" >&2
  exit 1
fi

if command -v rg >/dev/null 2>&1; then
  if [[ $use_regex -eq 1 ]]; then
    match_count="$({ rg -o --no-heading "$pattern" "$log_path" || true; } | wc -l | tr -d ' ')"
  else
    match_count="$({ rg -F -o --no-heading "$pattern" "$log_path" || true; } | wc -l | tr -d ' ')"
  fi
else
  if [[ $use_regex -eq 1 ]]; then
    match_count="$({ grep -E -o "$pattern" "$log_path" || true; } | wc -l | tr -d ' ')"
  else
    match_count="$({ grep -F -o "$pattern" "$log_path" || true; } | wc -l | tr -d ' ')"
  fi
fi

if [[ -z "$count_at_least" ]]; then
  (( match_count > 0 ))
else
  (( match_count >= count_at_least ))
fi

echo "matches=$match_count"
