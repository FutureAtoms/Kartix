#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
UPSTREAM_DIR="$ROOT_DIR/research/upstreams"
LOCKFILE="$UPSTREAM_DIR/upstreams.lock.tsv"

repos=(
  "LibreChat|https://github.com/danny-avila/LibreChat.git"
  "claude-code-mux|https://github.com/9j/claude-code-mux.git"
  "codex|https://github.com/openai/codex.git"
  "gemini-cli|https://github.com/google-gemini/gemini-cli.git"
  "opcode|https://github.com/getAsterisk/opcode.git"
  "openclaw|https://github.com/openclaw/openclaw.git"
  "openfang|https://github.com/RightNow-AI/openfang.git"
  "waveterm|https://github.com/wavetermdev/waveterm.git"
)

mkdir -p "$UPSTREAM_DIR"

tmp_lock="$(mktemp)"
printf 'name\turl\tbranch\tsha\n' > "$tmp_lock"

for entry in "${repos[@]}"; do
  IFS='|' read -r name url <<<"$entry"
  repo_dir="$UPSTREAM_DIR/$name"

  if [[ -d "$repo_dir/.git" ]]; then
    if [[ -n "$(git -C "$repo_dir" status --porcelain)" ]]; then
      echo "[upstreams] refusing to sync dirty mirror: $name" >&2
      exit 1
    fi
    git -C "$repo_dir" fetch origin --prune --tags
  else
    git clone "$url" "$repo_dir"
  fi

  default_ref="$(git -C "$repo_dir" symbolic-ref refs/remotes/origin/HEAD)"
  branch="${default_ref#refs/remotes/origin/}"

  git -C "$repo_dir" checkout "$branch" >/dev/null 2>&1
  git -C "$repo_dir" pull --ff-only origin "$branch"

  sha="$(git -C "$repo_dir" rev-parse --short HEAD)"
  printf '%s\t%s\t%s\t%s\n' "$name" "$url" "$branch" "$sha" >> "$tmp_lock"
  echo "[upstreams] $name @ $sha"
done

mv "$tmp_lock" "$LOCKFILE"
echo "[upstreams] wrote $(realpath "$LOCKFILE")"
