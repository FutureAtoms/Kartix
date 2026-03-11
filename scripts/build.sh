#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

echo "[build] generating provider docs"
cargo run --manifest-path src-tauri/Cargo.toml --bin doc-gen

echo "[build] building frontend"
npm run build

echo "[build] building Rust release artifacts"
cargo build --manifest-path src-tauri/Cargo.toml --release
