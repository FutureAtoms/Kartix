#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

echo "[dev] generating provider docs"
cargo run --manifest-path src-tauri/Cargo.toml --bin doc-gen

echo "[dev] starting Tauri dev app"
npm run tauri dev
