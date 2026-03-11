#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

MODE="${1:-check}"
SNAPSHOT_DIR="docs/provider_snapshots"
REPORT_PATH="$SNAPSHOT_DIR/drift-report.md"
mkdir -p "$SNAPSHOT_DIR"

declare -a ENTRIES=(
  "claude-code-setup|https://code.claude.com/docs/en/setup"
  "claude-code-scheduled-tasks|https://code.claude.com/docs/en/scheduled-tasks"
  "claude-agent-sdk-overview|https://platform.claude.com/docs/en/agent-sdk/overview"
  "codex-readme|https://raw.githubusercontent.com/openai/codex/main/README.md"
  "codex-sdk-typescript-readme|https://raw.githubusercontent.com/openai/codex/main/sdk/typescript/README.md"
  "gemini-cli-readme|https://raw.githubusercontent.com/google-gemini/gemini-cli/main/README.md"
)

tmp_dir="$(mktemp -d)"
trap 'rm -rf "$tmp_dir"' EXIT

drift_found=0
{
  echo "# Provider Docs Drift Report"
  echo
  echo "- Generated at: $(date -u +"%Y-%m-%dT%H:%M:%SZ")"
  echo "- Mode: $MODE"
  echo
} >"$REPORT_PATH"

for entry in "${ENTRIES[@]}"; do
  name="${entry%%|*}"
  url="${entry#*|}"
  current_hash_file="$tmp_dir/$name.sha256"
  baseline_hash_file="$SNAPSHOT_DIR/$name.sha256"
  body_file="$tmp_dir/$name.body"
  normalized_file="$tmp_dir/$name.normalized"

  if ! curl -fsSL "$url" -o "$body_file"; then
    {
      echo "## $name"
      echo
      echo "- url: $url"
      echo "- status: fetch_failed"
      echo
    } >>"$REPORT_PATH"
    continue
  fi

  perl -0pe 's/<script\b[^>]*>.*?<\/script>//sg; s/<style\b[^>]*>.*?<\/style>//sg; s/<[^>]+>/ /g; s/&nbsp;/ /g; s/\s+/ /g;' "$body_file" >"$normalized_file"
  shasum -a 256 "$normalized_file" | awk '{print $1}' >"$current_hash_file"

  if [[ "$MODE" == "update" ]]; then
    cp "$current_hash_file" "$baseline_hash_file"
    {
      echo "## $name"
      echo
      echo "- url: $url"
      echo "- status: baseline_updated"
      echo
    } >>"$REPORT_PATH"
    continue
  fi

  if [[ ! -f "$baseline_hash_file" ]]; then
    {
      echo "## $name"
      echo
      echo "- url: $url"
      echo "- status: baseline_missing"
      echo
    } >>"$REPORT_PATH"
    continue
  fi

  if ! cmp -s "$baseline_hash_file" "$current_hash_file"; then
    drift_found=1
    {
      echo "## $name"
      echo
      echo "- url: $url"
      echo "- status: drift_detected"
      echo
    } >>"$REPORT_PATH"
  fi
done

if [[ "$MODE" == "check" ]]; then
  echo "DRIFT_FOUND=$drift_found"
else
  echo "SNAPSHOTS_UPDATED=1"
fi
