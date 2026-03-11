#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

required_files=(
  "docs/ARCHITECTURE.md"
  "docs/UPSTREAM_INTEGRATION_STRATEGY.md"
  "docs/VERIFICATION_CONTRACT.md"
  "docs/VERIFICATION_MATRIX.md"
  "docs/PLAN_TRACEABILITY.md"
  "docs/CHECKPOINT_SAFETY.md"
  "docs/NON_GOALS.md"
  "docs/USE_CASES.md"
  "docs/WORKFLOW_FLOW.md"
  "docs/SIDECAR_COMPAT.md"
  "docs/PROVIDER_GUIDES/CAPABILITY_MATRIX.md"
  "docs/PROVIDER_GUIDES/CLAUDE_CODE_CLI.md"
  "docs/PROVIDER_GUIDES/CODEX_CLI.md"
  "docs/PROVIDER_GUIDES/GEMINI_CLI.md"
  "docs/PROVIDER_GUIDES/CLAUDE_AGENT_SDK.md"
  "docs/PROVIDER_GUIDES/CODEX_SDK.md"
  "docs/PROVIDER_GUIDES/GEMINI_SDK.md"
  "scripts/dev.sh"
  "scripts/build.sh"
  "scripts/docs-drift.sh"
  "scripts/sync-upstreams.sh"
  "scripts/verify.sh"
  "scripts/soak_transport.sh"
  "compatibility/claude-code/test_compat.sh"
  "compatibility/codex/test_compat.sh"
  "compatibility/gemini-cli/test_compat.sh"
  ".github/workflows/build.yml"
  ".github/workflows/test.yml"
  ".github/workflows/smoke.yml"
  ".github/workflows/compat.yml"
  ".github/workflows/docs-drift.yml"
  ".github/workflows/ci.yml"
  ".github/workflows/nightly-soak.yml"
  "research/upstreams/README.md"
  "research/upstreams/upstreams.lock.tsv"
  "docs/provider_snapshots/README.md"
  "docs/provider_snapshots/claude-code-setup.sha256"
  "docs/provider_snapshots/claude-code-scheduled-tasks.sha256"
  "docs/provider_snapshots/claude-agent-sdk-overview.sha256"
  "docs/provider_snapshots/codex-readme.sha256"
  "docs/provider_snapshots/codex-sdk-typescript-readme.sha256"
  "docs/provider_snapshots/gemini-cli-readme.sha256"
)

for file in "${required_files[@]}"; do
  if [[ ! -f "$file" ]]; then
    echo "[traceability] missing required doc: $file" >&2
    exit 1
  fi
done

grep -q "^## Verification Contract" docs/ARCHITECTURE.md
grep -q "^# Upstream Integration Strategy" docs/UPSTREAM_INTEGRATION_STRATEGY.md
grep -q "^# Verification Contract" docs/VERIFICATION_CONTRACT.md
grep -q "^# Verification Matrix" docs/VERIFICATION_MATRIX.md
grep -q "^# Plan Traceability" docs/PLAN_TRACEABILITY.md
grep -q "^# Checkpoint Safety Model" docs/CHECKPOINT_SAFETY.md
grep -q "^# Non-Goals by Phase" docs/NON_GOALS.md
grep -q "^# Kartix Use Cases" docs/USE_CASES.md
grep -q "^# Kartix Workflow Flow" docs/WORKFLOW_FLOW.md
grep -q "^# Sidecar Compatibility Matrix" docs/SIDECAR_COMPAT.md
grep -q "^# Capability Matrix" docs/PROVIDER_GUIDES/CAPABILITY_MATRIX.md

if rg -n 'native-smoke-[0-9]{8}-[0-9]{6}' docs/USE_CASES.md docs/PLAN_TRACEABILITY.md >/dev/null; then
  echo "[traceability] docs must not pin timestamped native-smoke artifact paths; point to output/arch-compliance instead" >&2
  exit 1
fi

echo "[traceability] verification docs present"
