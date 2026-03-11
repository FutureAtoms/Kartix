#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/.." && pwd)"
output_dir="$repo_root/output/arch-compliance"
cron_dir="$output_dir/cron"
lock_dir="$cron_dir/lock"
status_file="$cron_dir/last-status.txt"
last_message_file="$cron_dir/last-message.txt"

mkdir -p "$cron_dir"

PATH="$HOME/.nvm/versions/node/v22.21.1/bin:$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin"
export PATH HOME

codex_bin="${CODEX_BIN:-$(command -v codex || true)}"
if [[ -z "$codex_bin" ]]; then
  printf 'status=failed\nreason=codex-not-found\n' > "$status_file"
  echo "codex binary not found in PATH: $PATH" >&2
  exit 1
fi

timestamp="$(date '+%Y%m%d-%H%M%S')"
run_log="$cron_dir/run-$timestamp.log"
run_message_file="$cron_dir/run-$timestamp-last-message.txt"
all_runs_log="$cron_dir/cron.log"

exec > >(tee -a "$run_log" "$all_runs_log") 2>&1

if ! mkdir "$lock_dir" 2>/dev/null; then
  now="$(date '+%Y-%m-%d %H:%M:%S %z')"
  printf 'status=skipped\nreason=already-running\ntimestamp=%s\n' "$now" > "$status_file"
  echo "[$now] Skip: arch-compliance cron run already in progress"
  exit 0
fi

cleanup() {
  rm -rf "$lock_dir"
}
trap cleanup EXIT

default_prompt="$(cat <<'EOF'
Use the `arch-compliance` skill for this turn.

Run the full arch-compliance cycle for this repository. Refresh the artifacts under `output/arch-compliance/`. Update code, tests, central verification wiring, documentation, and UX proof when needed so the repo stays aligned with the architecture and product plan. If a blocker prevents a clean pass, record the exact blocker and stopping point in the arch-compliance artifacts and final summary.
EOF
)"
prompt="${ARCH_COMPLIANCE_PROMPT:-$default_prompt}"
start_human="$(date '+%Y-%m-%d %H:%M:%S %z')"
start_epoch="$(date +%s)"

printf 'status=running\ntimestamp=%s\nlog=%s\nmessage=%s\n' \
  "$start_human" "$run_log" "$run_message_file" > "$status_file"

echo "[$start_human] Starting arch-compliance cron run"
echo "Repository: $repo_root"
echo "Codex: $codex_bin"
echo "Run log: $run_log"

set +e
# The full arch-compliance loop can launch native QA and touch macOS state under ~/Library,
# so the scheduled run cannot stay confined to a workspace-only sandbox.
"$codex_bin" exec \
  --dangerously-bypass-approvals-and-sandbox \
  -C "$repo_root" \
  --output-last-message "$run_message_file" \
  "$prompt"
exit_code=$?
set -e

end_human="$(date '+%Y-%m-%d %H:%M:%S %z')"
end_epoch="$(date +%s)"
duration_seconds=$((end_epoch - start_epoch))

if [[ -f "$run_message_file" ]]; then
  cp "$run_message_file" "$last_message_file"
fi

if [[ $exit_code -eq 0 ]]; then
  status="ok"
else
  status="failed"
fi

printf 'status=%s\nexit_code=%s\nstarted_at=%s\nfinished_at=%s\nduration_seconds=%s\nlog=%s\nmessage=%s\n' \
  "$status" "$exit_code" "$start_human" "$end_human" "$duration_seconds" "$run_log" "$run_message_file" > "$status_file"

echo "[$end_human] Finished arch-compliance cron run status=$status exit_code=$exit_code duration=${duration_seconds}s"
exit "$exit_code"
