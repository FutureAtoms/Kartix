#!/usr/bin/env bash
set -euo pipefail

script_dir="$(cd "$(dirname "$0")" && pwd)"
tmpdir="$(mktemp -d)"
trap 'rm -rf "$tmpdir"' EXIT

require_cmd() {
  local cmd="$1"
  command -v "$cmd" >/dev/null 2>&1 || {
    echo "missing_command=$cmd" >&2
    exit 1
  }
}

require_file_contains() {
  local file="$1"
  local pattern="$2"
  grep -F "$pattern" "$file" >/dev/null 2>&1 || {
    echo "missing_pattern file=$file pattern=$pattern" >&2
    exit 1
  }
}

require_cmd osascript
require_cmd screencapture
require_cmd sqlite3

frontmost="$(osascript -e 'tell application "System Events" to get name of first process whose frontmost is true')"
echo "accessibility_frontmost=$frontmost"

screenshot_path="$tmpdir/permission-check.png"
screencapture -x "$screenshot_path"
test -f "$screenshot_path"
echo "screen_recording_check=ok"

log_path="$tmpdir/app.log"
printf 'hello native qa\nhello native qa\nsingle hit\n' > "$log_path"
"$script_dir/log-assert.sh" "$log_path" "hello native qa" --count-at-least 2 >/dev/null
echo "log_assert_check=ok"

db_path="$tmpdir/app.db"
sqlite3 "$db_path" 'create table t(v integer); insert into t values (2);'
"$script_dir/sqlite-assert.sh" "$db_path" 'select v from t;' --equals 2 >/dev/null
echo "sqlite_assert_check=ok"

evidence_dir="$tmpdir/evidence"
"$script_dir/capture-evidence.sh" --app "Finder" --out "$evidence_dir" --log "$log_path" --db "$db_path" >/dev/null
test -f "$evidence_dir/screenshot.png"
require_file_contains "$evidence_dir/metadata.txt" "accessibility_status=ok"
require_file_contains "$evidence_dir/metadata.txt" "screen_recording_status=ok"
require_file_contains "$evidence_dir/metadata.txt" "frontmost_after_activate=Finder"
require_file_contains "$evidence_dir/metadata.txt" "copied_log=$log_path"
require_file_contains "$evidence_dir/metadata.txt" "copied_db=$db_path"
echo "evidence_capture_check=ok"

echo "self_test=pass"
