#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

ITERATIONS="${1:-10}"

for i in $(seq 1 "$ITERATIONS"); do
  echo "[soak] iteration $i/$ITERATIONS"
  cargo test --manifest-path src-tauri/Cargo.toml --test transport_tests -- --test-threads=1
done

