#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

echo "[verify] checking generated provider docs"
cargo run --manifest-path src-tauri/Cargo.toml --bin doc-gen -- --check

echo "[verify] checking verification docs"
bash scripts/check-verification-docs.sh

echo "[verify] running frontend tests"
npm run test

echo "[verify] running frontend build"
npm run build

echo "[verify] checking Rust formatting"
cargo fmt --manifest-path src-tauri/Cargo.toml --all --check

echo "[verify] running Rust clippy"
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --all-features -- -D warnings

echo "[verify] running Rust test suite"
cargo test --manifest-path src-tauri/Cargo.toml

echo "[verify] running serial transport suite"
cargo test --manifest-path src-tauri/Cargo.toml --test transport_tests -- --test-threads=1

echo "[verify] running E2E integration suite"
cargo test --manifest-path src-tauri/Cargo.toml --test e2e_tests

if [[ "$(uname -s)" == "Darwin" ]]; then
  echo "[verify] building native macOS app bundle"
  npx tauri build --debug --bundles app --no-sign

  echo "[verify] running native macOS smoke suite"
  KARTIX_NATIVE_SMOKE_BUILD=0 bash scripts/native-smoke.sh
fi

echo ""
echo "====================================="
echo "[verify] ALL CHECKS PASSED"
echo "====================================="
