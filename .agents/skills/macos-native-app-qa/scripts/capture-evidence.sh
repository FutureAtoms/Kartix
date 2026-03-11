#!/usr/bin/env bash
set -euo pipefail

usage() {
  cat <<'EOF'
Usage:
  capture-evidence.sh --out DIR [--app NAME] [--log PATH ...] [--db PATH ...] [--notes TEXT] [--skip-screenshot]
EOF
}

run_osascript() {
  local stderr_path="$1"
  shift

  python3 - "$stderr_path" "$@" <<'PY'
import subprocess
import sys

stderr_path = sys.argv[1]
args = sys.argv[2:]

try:
    result = subprocess.run(
        ["osascript", *args],
        capture_output=True,
        text=True,
        timeout=5,
        check=False,
    )
except subprocess.TimeoutExpired as exc:
    with open(stderr_path, "w", encoding="utf-8") as handle:
        handle.write(f"osascript timed out after 5s: {' '.join(exc.cmd)}\n")
    sys.exit(124)

with open(stderr_path, "w", encoding="utf-8") as handle:
    handle.write(result.stderr or "")

sys.stdout.write(result.stdout or "")
sys.exit(result.returncode)
PY
}

append_metadata() {
  printf '%s\n' "$1" >> "$out_dir/metadata.txt"
}

append_missing() {
  printf '%s\n' "$1" >> "$missing_file"
}

normalize_app_name() {
  printf '%s' "$1" | tr '[:upper:]' '[:lower:]'
}

path_tag() {
  local input="$1"
  if command -v shasum >/dev/null 2>&1; then
    printf '%s' "$input" | shasum -a 256 | awk '{print substr($1,1,10)}'
  else
    printf '%s' "$input" | cksum | awk '{print $1}'
  fi
}

app_name=""
out_dir=""
notes=""
skip_screenshot=0
declare -a log_paths=()
declare -a db_paths=()

while (($#)); do
  case "$1" in
    --app)
      app_name="${2:-}"
      shift 2
      ;;
    --out)
      out_dir="${2:-}"
      shift 2
      ;;
    --log)
      log_paths+=("${2:-}")
      shift 2
      ;;
    --db)
      db_paths+=("${2:-}")
      shift 2
      ;;
    --notes)
      notes="${2:-}"
      shift 2
      ;;
    --skip-screenshot)
      skip_screenshot=1
      shift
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

if [[ -z "$out_dir" ]]; then
  echo "--out is required" >&2
  usage >&2
  exit 1
fi

mkdir -p "$out_dir/logs" "$out_dir/db"

timestamp="$(date -u +"%Y-%m-%dT%H:%M:%SZ")"
missing_file="$out_dir/missing.txt"
touch "$missing_file"

frontmost_app=""
access_err="$out_dir/accessibility.stderr"
if frontmost_app="$(run_osascript "$access_err" -e 'tell application "System Events" to name of first application process whose frontmost is true')"; then
  accessibility_status="ok"
else
  accessibility_status="blocked"
  append_missing "accessibility_error=$(tr '\n' ' ' < "$access_err" | sed 's/[[:space:]]\\+/ /g')"
  frontmost_app=""
fi
rm -f "$access_err"

{
  echo "timestamp=$timestamp"
  echo "app_name=$app_name"
  echo "frontmost_app=$frontmost_app"
  echo "accessibility_status=$accessibility_status"
  echo "screenshot_scope=full-screen"
  echo "cwd=$(pwd)"
  if [[ -n "$notes" ]]; then
    echo "notes=$notes"
  fi
} > "$out_dir/metadata.txt"

if [[ $skip_screenshot -eq 0 ]]; then
  if [[ -n "$app_name" ]]; then
    activate_err="$out_dir/activate.stderr"
    if run_osascript "$activate_err" -e "tell application \"$app_name\" to activate" >/dev/null; then
      append_metadata "activation_status=ok"
    else
      append_metadata "activation_status=blocked"
      append_missing "activation_error=$(tr '\n' ' ' < "$activate_err" | sed 's/[[:space:]]\\+/ /g')"
    fi
    rm -f "$activate_err"

    # Retry loop: wait for the target app to become frontmost (up to 3 attempts)
    frontmost_after_activate=""
    frontmost_verified=0
    for attempt in 1 2 3; do
      sleep 0.5
      frontmost_after_err="$out_dir/frontmost-after.stderr"
      if frontmost_after_activate="$(run_osascript "$frontmost_after_err" -e "tell application \"System Events\" to name of first application process whose frontmost is true")"; then
        if [[ "$(normalize_app_name "$frontmost_after_activate")" == "$(normalize_app_name "$app_name")" ]]; then
          frontmost_verified=1
          rm -f "$frontmost_after_err"
          break
        fi
      else
        append_missing "frontmost_after_activate_error_attempt${attempt}=$(tr '\n' ' ' < "$frontmost_after_err" | sed 's/[[:space:]]\\+/ /g')"
        rm -f "$frontmost_after_err"
        break  # Accessibility is blocked, no point retrying
      fi
      rm -f "$frontmost_after_err"
    done

    append_metadata "frontmost_after_activate=$frontmost_after_activate"
    if [[ $frontmost_verified -eq 0 && -n "$frontmost_after_activate" ]]; then
      append_missing "frontmost_mismatch=expected:$app_name actual:$frontmost_after_activate (after 3 attempts)"
    fi
  fi
  screenshot_err="$out_dir/screenshot.stderr"
  if ! screencapture -x "$out_dir/screenshot.png" 2>"$screenshot_err"; then
    append_metadata "screen_recording_status=blocked"
    {
      echo "missing_screenshot=1"
      echo "screenshot_error=$(tr '\n' ' ' < "$screenshot_err" | sed 's/[[:space:]]\\+/ /g')"
    } >> "$missing_file"
    rm -f "$out_dir/screenshot.png"
  else
    append_metadata "screen_recording_status=ok"
  fi
  rm -f "$screenshot_err"
else
  append_metadata "screen_recording_status=skipped"
  append_metadata "screenshot_skipped=1"
  append_missing "missing_screenshot=skipped"
fi

if [[ -n "$app_name" ]]; then
  pgrep -lf "$app_name" > "$out_dir/processes.txt" || true
fi

for log_path in "${log_paths[@]-}"; do
  [[ -n "$log_path" ]] || continue
  tagged_name="$(basename "$log_path").$(path_tag "$log_path")"
  if [[ -f "$log_path" ]]; then
    cp "$log_path" "$out_dir/logs/$tagged_name"
    append_metadata "copied_log=$log_path -> logs/$tagged_name"
    append_missing "raw_log_copy_warning=$log_path"
  else
    append_missing "missing_log=$log_path"
  fi
done

for db_path in "${db_paths[@]-}"; do
  [[ -n "$db_path" ]] || continue
  target="$out_dir/db/$(basename "$db_path").$(path_tag "$db_path")"
  if [[ -f "$db_path" ]]; then
    if command -v sqlite3 >/dev/null 2>&1; then
      db_backup_err="$out_dir/db/$(basename "$db_path").stderr"
      if sqlite3 "$db_path" ".backup '$target'" >/dev/null 2>"$db_backup_err"; then
        append_metadata "copied_db=$db_path -> db/$(basename "$target")"
        append_missing "raw_db_copy_warning=$db_path"
      else
        rm -f "$target"
        append_missing "db_backup_error=$db_path:$(tr '\n' ' ' < "$db_backup_err" | sed 's/[[:space:]]\\+/ /g')"
      fi
      rm -f "$db_backup_err"
    else
      if cp "$db_path" "$target" 2>"$out_dir/db/$(basename "$db_path").stderr"; then
        append_metadata "copied_db=$db_path -> db/$(basename "$target")"
        append_missing "raw_db_copy_warning=$db_path"
      else
        rm -f "$target"
        append_missing "db_copy_error=$db_path:$(tr '\n' ' ' < "$out_dir/db/$(basename "$db_path").stderr" | sed 's/[[:space:]]\\+/ /g')"
      fi
      rm -f "$out_dir/db/$(basename "$db_path").stderr"
    fi
  else
    append_missing "missing_db=$db_path"
  fi
done

echo "$out_dir"
