#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "[native-smoke] skipping: requires macOS"
  exit 0
fi

if [[ "${KARTIX_SKIP_NATIVE_SMOKE:-0}" == "1" ]]; then
  echo "[native-smoke] skipping: KARTIX_SKIP_NATIVE_SMOKE=1"
  exit 0
fi

APP_NAME="Kartix"
APP_IDENTIFIER="com.kartix.terminal"
APP_BUNDLE="${KARTIX_NATIVE_APP_PATH:-$ROOT_DIR/src-tauri/target/debug/bundle/macos/Kartix.app}"
DATA_DIR="$HOME/Library/Application Support/$APP_IDENTIFIER"
CONFIG_PATH="$DATA_DIR/kartix.toml"
WINDOW_STATE_PATH="$DATA_DIR/.window-state.json"
LOG_DIR="$DATA_DIR/logs"
LOG_FILE="$LOG_DIR/kartix.$(date +%Y-%m-%d).log"
CRASH_STATE_PATH="$DATA_DIR/crash_state.json"
WEBKIT_ROOT="$HOME/Library/WebKit/$APP_IDENTIFIER"
DB_PATH="$DATA_DIR/kartix.db"
RUN_OSA="$ROOT_DIR/.agents/skills/macos-native-app-qa/scripts/run-applescript.sh"
CAPTURE_EVIDENCE="$ROOT_DIR/.agents/skills/macos-native-app-qa/scripts/capture-evidence.sh"
OUT_DIR="${KARTIX_NATIVE_SMOKE_OUT:-$ROOT_DIR/output/native-app-qa/native-smoke-$(date +%Y%m%d-%H%M%S)}"
mkdir -p "$OUT_DIR"
CONFIG_BACKUP_PATH="$OUT_DIR/original-kartix.toml"
WINDOW_STATE_BACKUP_PATH="$OUT_DIR/original-window-state.json"
STORE_CACHE_PATH="$OUT_DIR/.last-store.json"
LAST_WORKSPACE_STATE_ERROR=""
NATIVE_SMOKE_HELPER="$ROOT_DIR/scripts/native-smoke-helper.py"

write_lines() {
  local output_path="$1"
  shift
  printf '%s\n' "$@" > "$output_path"
}

require_command() {
  local command_name="$1"
  command -v "$command_name" >/dev/null 2>&1 || {
    echo "[native-smoke] missing required command: $command_name" >&2
    exit 1
  }
}

for required in npx osascript pbcopy screencapture sqlite3 xxd iconv python3 swift pgrep pkill; do
  require_command "$required"
done

# Previous interrupted smoke runs can leave the evidence helper around long
# enough to steal focus or keep writing into old output directories.
pkill -f "capture-evidence.sh --app $APP_NAME" >/dev/null 2>&1 || true

accessibility_probe() {
  "$RUN_OSA" <<'APPLESCRIPT' >/dev/null 2>&1
tell application "System Events"
  get name of every process
end tell
APPLESCRIPT
}

ACCESSIBILITY_OK=0
if accessibility_probe; then
  ACCESSIBILITY_OK=1
fi

build_bundle() {
  if [[ "${KARTIX_NATIVE_SMOKE_BUILD:-1}" != "1" && -d "$APP_BUNDLE" ]]; then
    echo "[native-smoke] reusing existing app bundle: $APP_BUNDLE"
    return
  fi

  echo "[native-smoke] building debug app bundle"
  npx tauri build --debug --bundles app --no-sign >"$OUT_DIR/build.log" 2>&1

  if [[ ! -d "$APP_BUNDLE" ]]; then
    echo "[native-smoke] expected app bundle not found: $APP_BUNDLE" >&2
    exit 1
  fi
}

kill_kartix() {
  local pid

  for _ in $(seq 1 20); do
    pid="$(probe_current_pid || true)"
    if [[ -z "$pid" ]]; then
      return 0
    fi
    kill "$pid" >/dev/null 2>&1 || true
    pkill -x kartix >/dev/null 2>&1 || true
    pkill -f '/Kartix\.app/Contents/MacOS/kartix' >/dev/null 2>&1 || true
    sleep 0.5
  done

  for _ in $(seq 1 20); do
    pid="$(probe_current_pid || true)"
    if [[ -z "$pid" ]]; then
      return 0
    fi
    kill -9 "$pid" >/dev/null 2>&1 || true
    pkill -9 -x kartix >/dev/null 2>&1 || true
    pkill -9 -f '/Kartix\.app/Contents/MacOS/kartix' >/dev/null 2>&1 || true
    sleep 0.5
  done

  echo "[native-smoke] failed to stop existing kartix process" >&2
  exit 1
}

reset_app_state() {
  if [[ "${KARTIX_NATIVE_SMOKE_RESET_STATE:-1}" != "1" ]]; then
    echo "[native-smoke] reusing existing WebKit and crash-state data"
    return
  fi

  echo "[native-smoke] resetting persisted UI state"
  rm -rf "$WEBKIT_ROOT"
  rm -f "$CRASH_STATE_PATH" "$CRASH_STATE_PATH.tmp" "$DATA_DIR/crash_state.json.tmp"
  # Also clear the SQLite database to prevent stale session data from
  # leaking between smoke runs (fixes savedTabsCount=2 drift).
  rm -f "$DB_PATH" "$DB_PATH-shm" "$DB_PATH-wal"
  # Clear persisted window geometry so layout-sensitive smoke steps start from
  # the app's default 1200x800 window instead of inheriting a narrow user size.
  rm -f "$WINDOW_STATE_PATH"
}

backup_config() {
  if [[ -f "$CONFIG_PATH" ]]; then
    cp "$CONFIG_PATH" "$CONFIG_BACKUP_PATH"
    CONFIG_BACKUP_PRESENT=1
  else
    CONFIG_BACKUP_PRESENT=0
  fi
}

restore_config_backup() {
  if [[ "${CONFIG_BACKUP_PRESENT:-0}" == "1" && -f "$CONFIG_BACKUP_PATH" ]]; then
    cp "$CONFIG_BACKUP_PATH" "$CONFIG_PATH"
  elif [[ "${CONFIG_BACKUP_PRESENT:-0}" == "0" ]]; then
    rm -f "$CONFIG_PATH"
  fi
}

backup_window_state() {
  if [[ -f "$WINDOW_STATE_PATH" ]]; then
    cp "$WINDOW_STATE_PATH" "$WINDOW_STATE_BACKUP_PATH"
    WINDOW_STATE_BACKUP_PRESENT=1
  else
    WINDOW_STATE_BACKUP_PRESENT=0
  fi
}

restore_window_state_backup() {
  if [[ "${WINDOW_STATE_BACKUP_PRESENT:-0}" == "1" && -f "$WINDOW_STATE_BACKUP_PATH" ]]; then
    cp "$WINDOW_STATE_BACKUP_PATH" "$WINDOW_STATE_PATH"
  elif [[ "${WINDOW_STATE_BACKUP_PRESENT:-0}" == "0" ]]; then
    rm -f "$WINDOW_STATE_PATH"
  fi
}

count_matches() {
  local pattern="$1"
  local file="$2"
  if [[ ! -f "$file" ]]; then
    echo 0
    return
  fi
  grep -F -c -- "$pattern" "$file" 2>/dev/null || true
}

wait_for_stable_increase() {
  local pattern="$1"
  local file="$2"
  local baseline="$3"
  local attempts="${4:-80}"
  local quiet_needed="${5:-4}"
  local previous="-1"
  local quiet="0"

  for _ in $(seq 1 "$attempts"); do
    local current
    current="$(count_matches "$pattern" "$file")"
    if (( current > baseline )); then
      if (( current == previous )); then
        quiet=$((quiet + 1))
      else
        quiet=0
      fi
      if (( quiet >= quiet_needed )); then
        echo "$current"
        return 0
      fi
    fi
    previous="$current"
    sleep 0.5
  done

  echo "[native-smoke] timed out waiting for log increase: $pattern" >&2
  exit 1
}

latest_startup_crash_report() {
  local crash_root="$HOME/Library/Logs/DiagnosticReports"
  local baseline_report="${1:-}"
  local latest_report=""

  if [[ ! -d "$crash_root" ]]; then
    return 0
  fi

  latest_report="$(
    find "$crash_root" -maxdepth 1 -type f -name 'kartix-*.ips' -print 2>/dev/null \
      | xargs -I{} stat -f '%m %N' "{}" 2>/dev/null \
      | sort -nr \
      | head -n 1 \
      | cut -d' ' -f2-
  )"

  if [[ -z "$latest_report" || "$latest_report" == "$baseline_report" ]]; then
    return 0
  fi

  printf '%s\n' "$latest_report"
}

wait_for_launch_or_crash() {
  local pattern="$1"
  local file="$2"
  local baseline="$3"
  local baseline_report="${4:-}"
  local attempts="${5:-80}"
  local quiet_needed="${6:-4}"
  local previous="-1"
  local quiet="0"

  for _ in $(seq 1 "$attempts"); do
    local current
    local crash_report
    current="$(count_matches "$pattern" "$file")"
    if (( current > baseline )); then
      if (( current == previous )); then
        quiet=$((quiet + 1))
      else
        quiet=0
      fi
      if (( quiet >= quiet_needed )); then
        echo "$current"
        return 0
      fi
    fi

    crash_report="$(latest_startup_crash_report "$baseline_report")"
    if [[ -n "$crash_report" ]]; then
      cp "$crash_report" "$OUT_DIR/startup-crash.ips"
      fail_blocker \
        "launch" \
        "Kartix crashed during startup before logging initialized. See $OUT_DIR/startup-crash.ips"
    fi

    previous="$current"
    sleep 0.5
  done

  echo "[native-smoke] timed out waiting for log increase: $pattern" >&2
  exit 1
}

wait_for_path() {
  local path="$1"
  local attempts="${2:-40}"

  for _ in $(seq 1 "$attempts"); do
    if [[ -e "$path" ]]; then
      return 0
    fi
    sleep 0.5
  done

  echo "[native-smoke] timed out waiting for path: $path" >&2
  exit 1
}

find_localstorage_db() {
  find "$WEBKIT_ROOT" -type f -path '*/LocalStorage/localstorage.sqlite3' -print -quit 2>/dev/null
}

read_store_json() {
  local store_db
  local raw
  local decoded
  store_db="$(find_localstorage_db)"
  if [[ -z "$store_db" || ! -f "$store_db" ]]; then
    if [[ -f "$STORE_CACHE_PATH" ]]; then
      cat "$STORE_CACHE_PATH"
      return
    fi
    echo "{}"
    return
  fi

  # WebKit's local-storage SQLite file can briefly return empty results while
  # the app is updating the store. Retry instead of reporting a false zero-tab
  # workspace to the native smoke assertions.
  for _ in $(seq 1 20); do
    raw="$(
      sqlite3 \
        -readonly \
        -cmd '.timeout 1000' \
        "$store_db" \
        "select hex(value) from ItemTable where key='kartix-terminal-store';" \
        2>/dev/null || true
    )"
    if [[ -n "$raw" ]]; then
      decoded="$(printf '%s' "$raw" | xxd -r -p | iconv -f UTF-16LE -t UTF-8 2>/dev/null || true)"
      if [[ -n "$decoded" ]]; then
        if printf '%s' "$decoded" | python3 -c 'import json, sys; json.load(sys.stdin)' >/dev/null 2>&1; then
          printf '%s\n' "$decoded" | tee "$STORE_CACHE_PATH"
          return
        fi
      fi
    fi
    sleep 0.15
  done

  if [[ -f "$STORE_CACHE_PATH" ]]; then
    cat "$STORE_CACHE_PATH"
    return
  fi

  echo "{}"
}

store_value() {
  local query="$1"
  read_store_json | python3 -c '
import json
import sys

query = sys.argv[1]
raw = sys.stdin.read().strip()
if not raw:
    data = {}
else:
    try:
        data = json.loads(raw)
    except json.JSONDecodeError:
        data = {}
state = data.get("state", {})

if query == "sidebarOpen":
    value = state.get("sidebarOpen")
    print("true" if value is True else "false" if value is False else "null")
elif query == "agentPanelOpen":
    value = state.get("agentPanelOpen")
    print("true" if value is True else "false" if value is False else "null")
elif query == "savedTabsCount":
    print(len(state.get("savedTabs") or []))
elif query == "savedTabsTitles":
    titles = [tab.get("title") for tab in state.get("savedTabs") or []]
    print(json.dumps(titles))
elif query == "workspaceView":
    value = state.get("workspaceView")
    print(value if isinstance(value, str) else "null")
elif query == "activeTabTitle":
    saved_tabs = state.get("savedTabs") or []
    active_tab = next((tab for tab in saved_tabs if tab.get("isActive")), None)
    if active_tab is None and saved_tabs:
        active_tab = saved_tabs[0]
    print(active_tab.get("title") if active_tab else "null")
elif query == "activeTabTerminalCount":
    def count_terminals(node):
        if not isinstance(node, dict):
            return 0
        if node.get("type") == "terminal":
            return 1
        if node.get("type") == "split":
            return sum(count_terminals(child) for child in node.get("children") or [])
        return 0

    saved_tabs = state.get("savedTabs") or []
    active_tab = next((tab for tab in saved_tabs if tab.get("isActive")), None)
    if active_tab is None and saved_tabs:
        active_tab = saved_tabs[0]
    print(count_terminals(active_tab.get("paneTree") if active_tab else None))
elif query == "activeTabWorkingDir":
    saved_tabs = state.get("savedTabs") or []
    active_tab = next((tab for tab in saved_tabs if tab.get("isActive")), None)
    if active_tab is None and saved_tabs:
        active_tab = saved_tabs[0]
    value = active_tab.get("workingDir") if isinstance(active_tab, dict) else None
    print(value if isinstance(value, str) else "null")
else:
    raise SystemExit(f"unsupported query: {query}")
' "$query"
}

wait_for_store_value() {
  local query="$1"
  local expected="$2"
  local attempts="${3:-40}"

  for _ in $(seq 1 "$attempts"); do
    local current
    current="$(store_value "$query")"
    if [[ "$current" == "$expected" ]]; then
      return 0
    fi
    sleep 0.5
  done

  echo "[native-smoke] timed out waiting for store $query=$expected; last=$(store_value "$query")" >&2
  exit 1
}

wait_for_store_value_any() {
  local query="$1"
  local attempts="$2"
  shift 2

  for _ in $(seq 1 "$attempts"); do
    local current
    current="$(store_value "$query")"
    for expected in "$@"; do
      if [[ "$current" == "$expected" ]]; then
        return 0
      fi
    done
    sleep 0.5
  done

  echo "[native-smoke] timed out waiting for store $query in [$*]; last=$(store_value "$query")" >&2
  exit 1
}

wait_for_store_value_maybe() {
  local query="$1"
  local expected="$2"
  local attempts="${3:-40}"

  for _ in $(seq 1 "$attempts"); do
    local current
    current="$(store_value "$query")"
    if [[ "$current" == "$expected" ]]; then
      return 0
    fi
    sleep 0.5
  done

  return 1
}

wait_for_store_value_stable() {
  local query="$1"
  local expected="$2"
  local polls="${3:-4}"
  local max_attempts="${4:-20}"
  local stable_polls=0

  for _ in $(seq 1 "$max_attempts"); do
    local current
    current="$(store_value "$query")"
    if [[ "$current" == "$expected" ]]; then
      stable_polls=$((stable_polls + 1))
      if [[ "$stable_polls" -ge "$polls" ]]; then
        return 0
      fi
    else
      stable_polls=0
    fi
    sleep 0.5
  done

  return 1
}

wait_for_log_increase_maybe() {
  local pattern="$1"
  local file="$2"
  local baseline="$3"
  local attempts="${4:-40}"

  for _ in $(seq 1 "$attempts"); do
    local current
    current="$(count_matches "$pattern" "$file")"
    if (( current > baseline )); then
      return 0
    fi
    sleep 0.5
  done

  return 1
}

assert_unique_titles() {
  local titles_json="$1"
  python3 - "$titles_json" <<'PY'
import json
import sys

titles = json.loads(sys.argv[1])
if len(titles) != len(set(titles)):
    raise SystemExit("duplicate terminal titles detected")
PY
}

assert_titles_equal() {
  local titles_json="$1"
  local expected_json="$2"
  python3 - "$titles_json" "$expected_json" <<'PY'
import json
import sys

actual = json.loads(sys.argv[1])
expected = json.loads(sys.argv[2])
if actual != expected:
    raise SystemExit(f"unexpected titles: {actual!r} != {expected!r}")
PY
}

OVERALL_STATUS="running"
BLOCKED_STEP=""
BLOCKED_REASON=""
NATIVE_LAUNCH_STATUS="not-run"
NATIVE_LAUNCH_STATE_STATUS="not-run"
SIDEBAR_STATUS="not-run"
SETTINGS_SURFACE_STATUS="not-run"
INSTALL_BOOTSTRAP_STATUS="not-run"
SETTINGS_SAVE_STATUS="not-run"
HISTORY_SURFACE_STATUS="not-run"
AGENT_PANEL_STATUS="not-run"
AGENT_LIVE_STATUS="not-run"
WORKFLOW_LIVE_STATUS="not-run"
TAB_CREATE_STATUS="not-run"
TAB_SWITCH_STATUS="not-run"
TAB_CLOSE_STATUS="not-run"
SPLIT_RIGHT_STATUS="not-run"
CRASH_RESTORE_STATUS="not-run"

write_final_summary() {
  write_lines "$OUT_DIR/final-summary.txt" \
    "overall_status=$OVERALL_STATUS" \
    "blocked_step=$BLOCKED_STEP" \
    "blocked_reason=$BLOCKED_REASON" \
    "native_launch=$NATIVE_LAUNCH_STATUS" \
    "native_launch_state=$NATIVE_LAUNCH_STATE_STATUS" \
    "sidebar_open=$SIDEBAR_STATUS" \
    "settings_surface=$SETTINGS_SURFACE_STATUS" \
    "install_bootstrap=$INSTALL_BOOTSTRAP_STATUS" \
    "settings_roundtrip=$SETTINGS_SAVE_STATUS" \
    "history_surface=$HISTORY_SURFACE_STATUS" \
    "agent_panel_open=$AGENT_PANEL_STATUS" \
    "live_operator_run=$AGENT_LIVE_STATUS" \
    "live_workflow_run=$WORKFLOW_LIVE_STATUS" \
    "tab_create=$TAB_CREATE_STATUS" \
    "tab_switch=$TAB_SWITCH_STATUS" \
    "tab_close=$TAB_CLOSE_STATUS" \
    "split_right=$SPLIT_RIGHT_STATUS" \
    "crash_restore=$CRASH_RESTORE_STATUS" \
    "artifact_dir=$OUT_DIR"
}

fail_blocker() {
  local step="$1"
  local reason="$2"
  OVERALL_STATUS="blocked"
  BLOCKED_STEP="$step"
  BLOCKED_REASON="$reason"
  write_final_summary
  echo "[native-smoke] blocker at $step: $reason" >&2
  exit 1
}

record_env_blocked_step() {
  local step_dir="$1"
  local scenario="$2"
  local description="$3"
  local reason="$4"

  capture_step "$step_dir" "$description"
  write_lines "$step_dir/assertions.txt" \
    "scenario=$scenario" \
    "status=env-blocked" \
    "reason=$reason"
}

cleanup_on_exit() {
  local exit_code="$?"
  restore_config_backup || true
  restore_window_state_backup || true
  if [[ "$exit_code" != "0" ]]; then
    kill_kartix >/dev/null 2>&1 || true
  fi
}

trap cleanup_on_exit EXIT

check_workspace_state() {
  local step="$1"
  local expected_tabs="$2"
  local expected_active="$3"
  local expected_titles_json="$4"
  local expected_terminal_count="${5:-}"
  local actual_tabs actual_active actual_titles actual_terminal_count

  actual_tabs="$(store_value "savedTabsCount")"
  actual_active="$(store_value "activeTabTitle")"
  actual_titles="$(store_value "savedTabsTitles")"

  if [[ "$actual_tabs" != "$expected_tabs" ]]; then
    LAST_WORKSPACE_STATE_ERROR="expected savedTabsCount=$expected_tabs but got $actual_tabs"
    return 1
  fi

  if [[ "$actual_active" != "$expected_active" ]]; then
    LAST_WORKSPACE_STATE_ERROR="expected activeTabTitle=$expected_active but got $actual_active"
    return 1
  fi

  if ! assert_titles_equal "$actual_titles" "$expected_titles_json"; then
    LAST_WORKSPACE_STATE_ERROR="expected titles=$expected_titles_json but got $actual_titles"
    return 1
  fi

  if [[ -n "$expected_terminal_count" ]]; then
    actual_terminal_count="$(store_value "activeTabTerminalCount")"
    if [[ "$actual_terminal_count" != "$expected_terminal_count" ]]; then
      LAST_WORKSPACE_STATE_ERROR="expected activeTabTerminalCount=$expected_terminal_count but got $actual_terminal_count"
      return 1
    fi
  fi

  LAST_WORKSPACE_STATE_ERROR=""
  return 0
}

assert_workspace_state() {
  local step="$1"
  local expected_tabs="$2"
  local expected_active="$3"
  local expected_titles_json="$4"
  local expected_terminal_count="${5:-}"

  if ! check_workspace_state "$step" "$expected_tabs" "$expected_active" "$expected_titles_json" "$expected_terminal_count"; then
    fail_blocker "$step" "${LAST_WORKSPACE_STATE_ERROR:-workspace state mismatch}"
  fi
}

assert_workspace_state_stable() {
  local step="$1"
  local expected_tabs="$2"
  local expected_active="$3"
  local expected_titles_json="$4"
  local expected_terminal_count="${5:-}"
  local polls="${6:-4}"
  local max_attempts="${7:-16}"
  local stable_polls=0

  for _ in $(seq 1 "$max_attempts"); do
    if check_workspace_state "$step" "$expected_tabs" "$expected_active" "$expected_titles_json" "$expected_terminal_count"; then
      stable_polls=$((stable_polls + 1))
      if [[ "$stable_polls" -ge "$polls" ]]; then
        return 0
      fi
    else
      stable_polls=0
    fi
    sleep 0.5
  done

  fail_blocker "$step" "${LAST_WORKSPACE_STATE_ERROR:-workspace state did not stabilize}"
}

probe_current_pid() {
  local pid=""

  pid="$(pgrep -nx kartix 2>/dev/null || true)"
  if [[ -n "$pid" ]]; then
    printf '%s\n' "$pid"
    return 0
  fi

  pid="$(
    pgrep -af '/Kartix\.app/Contents/MacOS/kartix' 2>/dev/null \
      | awk 'END { print $1 }'
  )"
  if [[ -n "$pid" ]]; then
    printf '%s\n' "$pid"
    return 0
  fi

  pid="$(
    ps -ax -o pid=,args= \
      | awk '/\/Kartix\.app\/Contents\/MacOS\/kartix/ { pid = $1 } END { if (pid != "") print pid }'
  )"
  if [[ -n "$pid" ]]; then
    printf '%s\n' "$pid"
    return 0
  fi

  return 1
}

refresh_current_pid() {
  local pid

  if [[ -n "${CURRENT_PID:-}" ]] && kill -0 "$CURRENT_PID" >/dev/null 2>&1; then
    return 0
  fi

  for _ in $(seq 1 20); do
    pid="$(probe_current_pid || true)"
    if [[ -n "$pid" ]]; then
      CURRENT_PID="$pid"
      return 0
    fi
    sleep 0.25
  done

  {
    printf 'timestamp=%s\n' "$(date -u +"%Y-%m-%dT%H:%M:%SZ")"
    printf 'app_bundle=%s\n' "$APP_BUNDLE"
    printf 'pgrep_x=\n'
    pgrep -alf kartix 2>/dev/null || true
    printf '\nps_snapshot=\n'
    ps -ax -o pid=,comm=,args= | grep -E 'Kartix|kartix' || true
  } >"$OUT_DIR/pid-probe-failure.txt"

  echo "[native-smoke] Kartix process not running" >&2
  exit 1
}

activate_app() {
  local pid="$1"
  if ! ps -p "$pid" >/dev/null 2>&1; then
    refresh_current_pid
    pid="$CURRENT_PID"
  fi
  swift - "$pid" <<'SWIFT' >/dev/null 2>&1 || true
import AppKit
import Foundation

let pid = pid_t(Int(CommandLine.arguments[1]) ?? 0)
if let app = NSRunningApplication(processIdentifier: pid) {
    _ = app.activate(options: [.activateAllWindows, .activateIgnoringOtherApps])
}
SWIFT
  # AppleScript activation has been observed to hang indefinitely during the
  # native smoke run even when Kartix is already frontmost. The native
  # activation call above plus the System Events frontmost toggle below are
  # sufficient to recover focus without wedging the harness.
  "$RUN_OSA" <<APPLESCRIPT >/dev/null 2>&1 || true
tell application "System Events"
  set frontmost of (first process whose unix id is $pid) to true
end tell
APPLESCRIPT
}

window_bounds() {
  refresh_current_pid
  "$RUN_OSA" <<APPLESCRIPT
tell application "System Events"
  tell (first process whose unix id is $CURRENT_PID)
    tell window 1
      set {xPos, yPos} to position
      set {winWidth, winHeight} to size
      return (xPos as text) & "," & (yPos as text) & "," & (winWidth as text) & "," & (winHeight as text)
    end tell
  end tell
end tell
APPLESCRIPT
}

click_window_point() {
  local target_x="$1"
  local target_y="$2"

  refresh_current_pid
  activate_app "$CURRENT_PID"
  sleep 0.2
  swift - "$target_x" "$target_y" <<'SWIFT'
import CoreGraphics
import Foundation

let x = Double(CommandLine.arguments[1]) ?? 0
let y = Double(CommandLine.arguments[2]) ?? 0

guard let source = CGEventSource(stateID: .hidSystemState) else {
    fputs("unable to create CGEventSource\n", stderr)
    exit(1)
}

let point = CGPoint(x: x, y: y)
let mouseButton = CGMouseButton.left
let eventTypes: [CGEventType] = [.mouseMoved, .leftMouseDown, .leftMouseUp]

for eventType in eventTypes {
    guard let event = CGEvent(mouseEventSource: source, mouseType: eventType, mouseCursorPosition: point, mouseButton: mouseButton) else {
        fputs("unable to create mouse event\n", stderr)
        exit(1)
    }
    event.post(tap: .cghidEventTap)
    usleep(50_000)
}
SWIFT
}

send_shortcut() {
  local key="$1"
  local modifiers="${2:-command}"
  local key_code

  case "$key" in
    a) key_code=0 ;;
    b) key_code=11 ;;
    d) key_code=2 ;;
    f) key_code=3 ;;
    o) key_code=31 ;;
    t) key_code=17 ;;
    v) key_code=9 ;;
    w) key_code=13 ;;
    delete) key_code=51 ;;
    return) key_code=36 ;;
    tab) key_code=48 ;;
    up) key_code=126 ;;
    down) key_code=125 ;;
    0) key_code=29 ;;
    1) key_code=18 ;;
    2) key_code=19 ;;
    3) key_code=20 ;;
    4) key_code=21 ;;
    5) key_code=23 ;;
    6) key_code=22 ;;
    7) key_code=26 ;;
    8) key_code=28 ;;
    9) key_code=25 ;;
    ,) key_code=43 ;;
    *)
      echo "[native-smoke] unsupported shortcut key: $key" >&2
      exit 1
      ;;
  esac

  refresh_current_pid
  activate_app "$CURRENT_PID"
  sleep 0.2
  swift - "$key_code" "$modifiers" <<'SWIFT'
import CoreGraphics
import Foundation

let keyCode = CGKeyCode(Int(CommandLine.arguments[1]) ?? 0)
let rawModifiers = CommandLine.arguments[2]
let modifiers = rawModifiers.isEmpty || rawModifiers == "none"
    ? Set<String>()
    : Set(rawModifiers.split(separator: "+").map(String.init))

func flags(for modifiers: Set<String>) -> CGEventFlags {
    var flags: CGEventFlags = []
    if modifiers.contains("command") {
        flags.insert(.maskCommand)
    }
    if modifiers.contains("shift") {
        flags.insert(.maskShift)
    }
    if modifiers.contains("option") {
        flags.insert(.maskAlternate)
    }
    if modifiers.contains("control") {
        flags.insert(.maskControl)
    }
    return flags
}

guard let source = CGEventSource(stateID: .hidSystemState) else {
    fputs("unable to create CGEventSource\n", stderr)
    exit(1)
}

let eventFlags = flags(for: modifiers)
for isKeyDown in [true, false] {
    guard let event = CGEvent(keyboardEventSource: source, virtualKey: keyCode, keyDown: isKeyDown) else {
        fputs("unable to create keyboard event\n", stderr)
        exit(1)
    }
    event.flags = eventFlags
    event.post(tap: .cghidEventTap)
    usleep(50_000)
}
SWIFT
}

press_key() {
  local key="$1"
  send_shortcut "$key" "none"
}

click_sidebar_toggle() {
  refresh_current_pid
  activate_app "$CURRENT_PID"
  sleep 0.2
  if ! "$RUN_OSA" <<APPLESCRIPT >/dev/null 2>&1
tell application "System Events"
  tell (first process whose unix id is $CURRENT_PID)
    try
      click button "Toggle sidebar" of window 1
    on error
      try
      click button "<" of window 1
      on error
        try
          click button "◀" of window 1
        on error
          click button "☰" of window 1
        end try
      end try
    end try
  end tell
end tell
APPLESCRIPT
  then
    send_shortcut "b"
  fi
}

click_agent_panel_toggle() {
  refresh_current_pid
  activate_app "$CURRENT_PID"
  sleep 0.2
  if ! "$RUN_OSA" <<APPLESCRIPT >/dev/null 2>&1
tell application "System Events"
  tell (first process whose unix id is $CURRENT_PID)
    try
      click button "Toggle operator panel" of window 1
    on error
      try
        click button "Operator" of window 1
      on error
        click button "Agent" of window 1
      end try
    end try
  end tell
end tell
APPLESCRIPT
  then
    if ! accessibility_probe; then
      return 1
    fi
    IFS=, read -r window_x window_y window_w _window_h <<<"$(window_bounds)"
    click_window_point \
      "$((window_x + window_w - 54))" \
      "$((window_y + 18))"
  fi
}

click_menu_item() {
  local menu_name="$1"
  local item_name="$2"
  local shortcut_key=""
  local shortcut_modifiers="command"

  case "${menu_name}:${item_name}" in
    "File:New Tab") shortcut_key="t" ;;
    "File:Close Tab") shortcut_key="w" ;;
    "View:Toggle Sidebar") shortcut_key="b" ;;
    "View:Toggle Operator Panel") shortcut_key="o"; shortcut_modifiers="command+shift" ;;
    "View:Open Settings") shortcut_key="," ;;
    "View:Terminal Workspace") shortcut_key="0" ;;
    "View:Find") shortcut_key="f" ;;
    "View:Split Right") shortcut_key="d" ;;
    "View:Split Down") shortcut_key="d"; shortcut_modifiers="command+shift" ;;
    "Window:Select Tab 1") shortcut_key="1" ;;
    "Window:Select Tab 2") shortcut_key="2" ;;
    "Window:Select Tab 3") shortcut_key="3" ;;
    "Window:Select Tab 4") shortcut_key="4" ;;
    "Window:Select Tab 5") shortcut_key="5" ;;
    "Window:Select Tab 6") shortcut_key="6" ;;
    "Window:Select Tab 7") shortcut_key="7" ;;
    "Window:Select Tab 8") shortcut_key="8" ;;
    "Window:Select Tab 9") shortcut_key="9" ;;
  esac

  if [[ "${KARTIX_NATIVE_FORCE_SHORTCUT:-0}" == "1" ]]; then
    if [[ -n "$shortcut_key" ]]; then
      send_shortcut "$shortcut_key" "$shortcut_modifiers"
      return 0
    fi
    echo "[native-smoke] menu fallback unavailable without shortcut support: ${menu_name} > ${item_name}" >&2
    return 1
  fi

  refresh_current_pid
  activate_app "$CURRENT_PID"
  sleep 0.2
  if ! "$RUN_OSA" <<APPLESCRIPT >/dev/null 2>&1
tell application "System Events"
  tell (first process whose unix id is $CURRENT_PID)
    tell menu bar 1
      tell menu bar item "$menu_name"
        click
        delay 0.1
        click menu item "$item_name" of menu "$menu_name"
      end tell
    end tell
  end tell
end tell
APPLESCRIPT
  then
    if [[ -n "$shortcut_key" ]]; then
      send_shortcut "$shortcut_key" "$shortcut_modifiers"
      return 0
    fi
    echo "[native-smoke] menu fallback unavailable without shortcut support: ${menu_name} > ${item_name}" >&2
    return 1
  fi
}

retry_menu_item_until_store_value() {
  local menu_name="$1"
  local item_name="$2"
  local query="$3"
  local expected="$4"
  local polls="${5:-4}"
  local max_attempts="${6:-24}"
  local retries="${7:-2}"

  for _ in $(seq 1 "$retries"); do
    if click_menu_item "$menu_name" "$item_name" && wait_for_store_value_stable "$query" "$expected" "$polls" "$max_attempts"; then
      return 0
    fi
    if KARTIX_NATIVE_FORCE_SHORTCUT=1 click_menu_item "$menu_name" "$item_name" && wait_for_store_value_stable "$query" "$expected" "$polls" "$max_attempts"; then
      return 0
    fi
    sleep 0.5
  done

  return 1
}

click_window_button() {
  local button_name="$1"
  local fallback_x_offset="${2:-0}"
  local fallback_y_offset="${3:-0}"

  refresh_current_pid
  activate_app "$CURRENT_PID"
  sleep 0.2
  if ! "$RUN_OSA" <<APPLESCRIPT >/dev/null 2>&1
tell application "System Events"
  tell (first process whose unix id is $CURRENT_PID)
    click button "$button_name" of window 1
  end tell
end tell
APPLESCRIPT
  then
    if ! accessibility_probe; then
      return 1
    fi
    if [[ "$fallback_x_offset" == "0" && "$fallback_y_offset" == "0" ]]; then
      echo "[native-smoke] failed to click button: $button_name" >&2
      exit 1
    fi
    IFS=, read -r window_x window_y window_w _window_h <<<"$(window_bounds)"
    click_window_point \
      "$((window_x + window_w - fallback_x_offset))" \
      "$((window_y + fallback_y_offset))"
  fi
}

click_sidebar_nav() {
  local button_name="$1"
  local fallback_y_offset="$2"
  local labeled_name="$button_name"
  local icon_name="$button_name"

  case "$button_name" in
    Sessions)
      icon_name="▶ Sessions"
      ;;
    Settings)
      icon_name="⚙ Settings"
      ;;
  esac

  refresh_current_pid
  activate_app "$CURRENT_PID"
  sleep 0.2
  if ! "$RUN_OSA" <<APPLESCRIPT >/dev/null 2>&1
tell application "System Events"
  tell (first process whose unix id is $CURRENT_PID)
    click button "$button_name" of window 1
  on error
    try
      click button "$labeled_name" of window 1
    on error
      click button "$icon_name" of window 1
    end try
  end tell
end tell
APPLESCRIPT
  then
    if ! accessibility_probe; then
      return 1
    fi
    IFS=, read -r window_x window_y _window_w _window_h <<<"$(window_bounds)"
    click_window_point "$((window_x + 84))" "$((window_y + fallback_y_offset))"
  fi
}

ax_press() {
  local role="$1"
  local title="$2"
  local index="${3:-0}"

  refresh_current_pid
  activate_app "$CURRENT_PID"
  sleep 0.2
  swift - "$CURRENT_PID" "$role" "$title" "$index" <<'SWIFT'
import ApplicationServices
import CoreGraphics
import Foundation

func ax(_ element: AXUIElement, _ attr: String) -> AnyObject? {
    var value: CFTypeRef?
    let result = AXUIElementCopyAttributeValue(element, attr as CFString, &value)
    guard result == .success else { return nil }
    return value
}

func matchesTarget(_ element: AXUIElement, role wantedRole: String, label wantedLabel: String) -> Bool {
    let role = ax(element, kAXRoleAttribute) as? String ?? ""
    guard role == wantedRole else { return false }
    let candidates = [
        ax(element, kAXTitleAttribute) as? String ?? "",
        ax(element, kAXDescriptionAttribute) as? String ?? "",
        ax(element, kAXHelpAttribute) as? String ?? "",
        ax(element, kAXValueAttribute) as? String ?? "",
    ]
    return candidates.contains(wantedLabel)
}

func allChildren(_ element: AXUIElement) -> [AXUIElement] {
    var result = [element]
    if let children = ax(element, kAXChildrenAttribute) as? [AXUIElement] {
        for child in children {
            result.append(contentsOf: allChildren(child))
        }
    }
    return result
}

let pid = pid_t(Int(CommandLine.arguments[1]) ?? 0)
let wantedRole = CommandLine.arguments[2]
let wantedTitle = CommandLine.arguments[3]
let wantedIndex = Int(CommandLine.arguments[4]) ?? 0
let app = AXUIElementCreateApplication(pid)
let windows = ax(app, kAXWindowsAttribute) as? [AXUIElement] ?? []
let matches = windows
    .flatMap(allChildren)
    .filter { element in matchesTarget(element, role: wantedRole, label: wantedTitle) }

guard matches.indices.contains(wantedIndex) else {
    exit(2)
}

let element = matches[wantedIndex]
let enabled = (ax(element, kAXEnabledAttribute) as? Bool) ?? true
if !enabled {
    exit(1)
}
let focus = AXUIElementSetAttributeValue(element, kAXFocusedAttribute as CFString, kCFBooleanTrue)
if wantedRole == kAXTextFieldRole as String || wantedRole == kAXTextAreaRole as String {
    let press = AXUIElementPerformAction(element, kAXPressAction as CFString)
    var clicked = false
    if let frameObject = ax(element, "AXFrame"), CFGetTypeID(frameObject) == AXValueGetTypeID() {
        let frameValue = unsafeBitCast(frameObject, to: AXValue.self)
        var rect = CGRect.zero
        if AXValueGetType(frameValue) == .cgRect, AXValueGetValue(frameValue, .cgRect, &rect) {
            if let source = CGEventSource(stateID: .hidSystemState) {
                let point = CGPoint(x: rect.midX, y: rect.midY)
                for eventType in [CGEventType.mouseMoved, .leftMouseDown, .leftMouseUp] {
                    if let event = CGEvent(mouseEventSource: source, mouseType: eventType, mouseCursorPosition: point, mouseButton: .left) {
                        event.post(tap: .cghidEventTap)
                        usleep(40_000)
                    }
                }
                clicked = true
            }
        }
    }
    exit((focus == .success || press == .success || clicked) ? 0 : 1)
}

let press = AXUIElementPerformAction(element, kAXPressAction as CFString)
exit(press == .success ? 0 : 1)
SWIFT
}

wait_for_ax_press() {
  local role="$1"
  local title="$2"
  local index="${3:-0}"
  local attempts="${4:-20}"

  for _ in $(seq 1 "$attempts"); do
    if ax_press "$role" "$title" "$index"; then
      return 0
    fi
    sleep 0.5
  done

  return 1
}

ax_value() {
  local role="$1"
  local title="$2"
  local index="${3:-0}"

  refresh_current_pid
  swift - "$CURRENT_PID" "$role" "$title" "$index" <<'SWIFT'
import ApplicationServices
import Foundation

func ax(_ element: AXUIElement, _ attr: String) -> AnyObject? {
    var value: CFTypeRef?
    let result = AXUIElementCopyAttributeValue(element, attr as CFString, &value)
    guard result == .success else { return nil }
    return value
}

func matchesTarget(_ element: AXUIElement, role wantedRole: String, label wantedLabel: String) -> Bool {
    let role = ax(element, kAXRoleAttribute) as? String ?? ""
    guard role == wantedRole else { return false }
    let candidates = [
        ax(element, kAXTitleAttribute) as? String ?? "",
        ax(element, kAXDescriptionAttribute) as? String ?? "",
        ax(element, kAXHelpAttribute) as? String ?? "",
        ax(element, kAXValueAttribute) as? String ?? "",
    ]
    return candidates.contains(wantedLabel)
}

func allChildren(_ element: AXUIElement) -> [AXUIElement] {
    var result = [element]
    if let children = ax(element, kAXChildrenAttribute) as? [AXUIElement] {
        for child in children {
            result.append(contentsOf: allChildren(child))
        }
    }
    return result
}

let pid = pid_t(Int(CommandLine.arguments[1]) ?? 0)
let wantedRole = CommandLine.arguments[2]
let wantedTitle = CommandLine.arguments[3]
let wantedIndex = Int(CommandLine.arguments[4]) ?? 0
let app = AXUIElementCreateApplication(pid)
let windows = ax(app, kAXWindowsAttribute) as? [AXUIElement] ?? []
let matches = windows
    .flatMap(allChildren)
    .filter { element in matchesTarget(element, role: wantedRole, label: wantedTitle) }

guard matches.indices.contains(wantedIndex) else {
    exit(1)
}

let value = ax(matches[wantedIndex], kAXValueAttribute) as? String ?? ""
print(value)
SWIFT
}

set_ax_text_value() {
  local role="$1"
  local title="$2"
  local text="$3"
  local index="${4:-0}"

  refresh_current_pid
  activate_app "$CURRENT_PID"
  sleep 0.2
  TEXT="$text" swift - "$CURRENT_PID" "$role" "$title" "$index" <<'SWIFT'
import ApplicationServices
import Foundation

func ax(_ element: AXUIElement, _ attr: String) -> AnyObject? {
    var value: CFTypeRef?
    let result = AXUIElementCopyAttributeValue(element, attr as CFString, &value)
    guard result == .success else { return nil }
    return value
}

func matchesTarget(_ element: AXUIElement, role wantedRole: String, label wantedLabel: String) -> Bool {
    let role = ax(element, kAXRoleAttribute) as? String ?? ""
    guard role == wantedRole else { return false }
    let candidates = [
        ax(element, kAXTitleAttribute) as? String ?? "",
        ax(element, kAXDescriptionAttribute) as? String ?? "",
        ax(element, kAXHelpAttribute) as? String ?? "",
        ax(element, kAXValueAttribute) as? String ?? "",
    ]
    return candidates.contains(wantedLabel)
}

func allChildren(_ element: AXUIElement) -> [AXUIElement] {
    var result = [element]
    if let children = ax(element, kAXChildrenAttribute) as? [AXUIElement] {
        for child in children {
            result.append(contentsOf: allChildren(child))
        }
    }
    return result
}

let text = ProcessInfo.processInfo.environment["TEXT"] ?? ""
let pid = pid_t(Int(CommandLine.arguments[1]) ?? 0)
let wantedRole = CommandLine.arguments[2]
let wantedTitle = CommandLine.arguments[3]
let wantedIndex = Int(CommandLine.arguments[4]) ?? 0
let app = AXUIElementCreateApplication(pid)
let windows = ax(app, kAXWindowsAttribute) as? [AXUIElement] ?? []
let matches = windows
    .flatMap(allChildren)
    .filter { element in matchesTarget(element, role: wantedRole, label: wantedTitle) }

guard matches.indices.contains(wantedIndex) else {
    exit(2)
}

let element = matches[wantedIndex]
let focus = AXUIElementSetAttributeValue(element, kAXFocusedAttribute as CFString, kCFBooleanTrue)
let valueResult = AXUIElementSetAttributeValue(element, kAXValueAttribute as CFString, text as CFString)
exit((focus == .success || valueResult == .success) && valueResult == .success ? 0 : 1)
SWIFT
}

wait_for_ax_value() {
  local role="$1"
  local title="$2"
  local expected="$3"
  local index="${4:-0}"
  local attempts="${5:-40}"

  for _ in $(seq 1 "$attempts"); do
    local current
    current="$(ax_value "$role" "$title" "$index" 2>/dev/null || true)"
    if [[ "$current" == "$expected" ]]; then
      return 0
    fi
    sleep 0.5
  done

  return 1
}

dump_ax_controls() {
  local output_path="$1"

  refresh_current_pid
  swift - "$CURRENT_PID" <<'SWIFT' >"$output_path"
import ApplicationServices
import Foundation

func ax(_ element: AXUIElement, _ attr: String) -> AnyObject? {
    var value: CFTypeRef?
    let result = AXUIElementCopyAttributeValue(element, attr as CFString, &value)
    guard result == .success else { return nil }
    return value
}

func allChildren(_ element: AXUIElement) -> [AXUIElement] {
    var result = [element]
    if let children = ax(element, kAXChildrenAttribute) as? [AXUIElement] {
        for child in children {
            result.append(contentsOf: allChildren(child))
        }
    }
    return result
}

func stringValue(_ value: AnyObject?) -> String {
    switch value {
    case let string as String:
        return string
    case let number as NSNumber:
        return number.stringValue
    case let value?:
        return String(describing: value)
    default:
        return ""
    }
}

let pid = pid_t(Int(CommandLine.arguments[1]) ?? 0)
let app = AXUIElementCreateApplication(pid)
let windows = ax(app, kAXWindowsAttribute) as? [AXUIElement] ?? []

for element in windows.flatMap(allChildren) {
    let role = stringValue(ax(element, kAXRoleAttribute))
    if !["AXButton", "AXRadioButton", "AXTextField", "AXTextArea", "AXPopUpButton", "AXComboBox", "AXCheckBox", "AXStaticText"].contains(role) {
        continue
    }

    let title = stringValue(ax(element, kAXTitleAttribute))
    let description = stringValue(ax(element, kAXDescriptionAttribute))
    let help = stringValue(ax(element, kAXHelpAttribute))
    let value = stringValue(ax(element, kAXValueAttribute))
    let enabled = stringValue(ax(element, kAXEnabledAttribute))
    print("role=\(role)\ttitle=\(title)\tdescription=\(description)\thelp=\(help)\tvalue=\(value)\tenabled=\(enabled)")
}
SWIFT
}

set_clipboard_text() {
  local text="$1"
  printf '%s' "$text" | pbcopy
}

type_text() {
  local text="$1"

  refresh_current_pid
  activate_app "$CURRENT_PID"
  sleep 0.1
  TEXT="$text" swift - <<'SWIFT'
import CoreGraphics
import Foundation

let text = ProcessInfo.processInfo.environment["TEXT"] ?? ""
guard let source = CGEventSource(stateID: .hidSystemState) else {
    fputs("unable to create CGEventSource\n", stderr)
    exit(1)
}

for scalar in text.unicodeScalars {
    var chars = Array(String(scalar).utf16)
    for isKeyDown in [true, false] {
        guard let event = CGEvent(keyboardEventSource: source, virtualKey: 0, keyDown: isKeyDown) else {
            fputs("unable to create keyboard event\n", stderr)
            exit(1)
        }
        event.keyboardSetUnicodeString(stringLength: chars.count, unicodeString: &chars)
        event.post(tap: .cghidEventTap)
        usleep(15_000)
    }
}
SWIFT
}

replace_focused_text() {
  local text="$1"
  send_shortcut "a"
  sleep 0.1
  press_key "delete"
  sleep 0.1
  if [[ -n "$text" ]]; then
    paste_into_focused_text "$text"
  fi
  sleep 0.2
}

replace_focused_text_via_typing() {
  local text="$1"
  send_shortcut "a"
  sleep 0.1
  press_key "delete"
  sleep 0.1
  if [[ -n "$text" ]]; then
    type_text "$text"
  fi
  sleep 0.2
}

replace_and_confirm_ax_text() {
  local role="$1"
  local title="$2"
  local expected="$3"
  local index="${4:-0}"

  if ! wait_for_ax_press "$role" "$title" "$index" 6; then
    return 1
  fi
  if set_ax_text_value "$role" "$title" "$expected" "$index" && wait_for_ax_value "$role" "$title" "$expected" "$index" 8; then
    return 0
  fi

  replace_focused_text "$expected"
  if wait_for_ax_value "$role" "$title" "$expected" "$index" 8; then
    return 0
  fi

  if ! wait_for_ax_press "$role" "$title" "$index" 6; then
    return 1
  fi
  replace_focused_text_via_typing "$expected"
  wait_for_ax_value "$role" "$title" "$expected" "$index" 24
}

paste_into_focused_text() {
  local text="$1"
  set_clipboard_text "$text"
  send_shortcut "v"
  sleep 0.2
}

focus_terminal_region() {
  local sidebar_open terminal_count target_x target_y window_x window_y window_w window_h
  sidebar_open="$(store_value "sidebarOpen")"
  terminal_count="$(store_value "activeTabTerminalCount")"

  refresh_current_pid
  activate_app "$CURRENT_PID"
  IFS=, read -r window_x window_y window_w window_h <<<"$(window_bounds)"
  if [[ "$terminal_count" =~ ^[0-9]+$ ]] && (( terminal_count > 1 )); then
    # Split-right activates the newly-created pane, so bias the click into the
    # right half instead of the generic single-pane focus point.
    target_x=$((window_x + (window_w * 3 / 4)))
  elif [[ "$sidebar_open" == "true" ]]; then
    # Keep the click safely inside the terminal body even as the sidebar width
    # or top chrome shifts. The old fixed x/y pair started landing on chrome
    # instead of the PTY surface once the settings/history layout grew.
    target_x=$((window_x + (window_w * 2 / 3)))
  else
    target_x=$((window_x + (window_w / 2)))
  fi
  target_y=$((window_y + (window_h * 3 / 5)))
  click_window_point "$target_x" "$target_y"
  sleep 0.2
}

run_terminal_command() {
  local command_text="$1"
  focus_terminal_region
  paste_into_focused_text "$command_text"
  press_key "return"
}

config_cli_path() {
  local provider_id="$1"
  python3 - "$CONFIG_PATH" "$provider_id" <<'PY'
import pathlib
import sys
import tomllib

path = pathlib.Path(sys.argv[1])
provider_id = sys.argv[2]
if not path.exists():
    print("")
    raise SystemExit(0)

data = tomllib.loads(path.read_text())
print(data.get("agents", {}).get("cli_paths", {}).get(provider_id, ""))
PY
}

config_detected_cli_path() {
  local provider_id="$1"
  python3 - "$CONFIG_PATH" "$provider_id" <<'PY'
import pathlib
import sys
import tomllib

path = pathlib.Path(sys.argv[1])
provider_id = sys.argv[2]
if not path.exists():
    print("")
    raise SystemExit(0)

data = tomllib.loads(path.read_text())
print(data.get("agents", {}).get("detected_cli_paths", {}).get(provider_id, ""))
PY
}

config_agent_scalar() {
  local key="$1"
  python3 - "$CONFIG_PATH" "$key" <<'PY'
import pathlib
import sys
import tomllib

path = pathlib.Path(sys.argv[1])
key = sys.argv[2]
if not path.exists():
    print("")
    raise SystemExit(0)

data = tomllib.loads(path.read_text())
value = data.get("agents", {}).get(key, "")
print("" if value is None else value)
PY
}

resolve_cli_binary() {
  local command_name="$1"
  local configured_path="${2:-}"
  local candidate=""

  candidate="$(command -v "$command_name" 2>/dev/null || true)"
  if [[ -n "$candidate" && -x "$candidate" ]]; then
    printf '%s\n' "$candidate"
    return 0
  fi

  if [[ -n "$configured_path" ]]; then
    if [[ -x "$configured_path" ]]; then
      python3 - "$configured_path" <<'PY'
import os
import sys

print(os.path.realpath(sys.argv[1]))
PY
      return 0
    fi

    candidate="$(
      python3 - "$configured_path" <<'PY'
import os
import sys

path = sys.argv[1]
resolved = os.path.realpath(path)
if os.path.exists(resolved) and os.access(resolved, os.X_OK):
    print(resolved)
PY
    )"
    if [[ -n "$candidate" ]]; then
      printf '%s\n' "$candidate"
      return 0
    fi
  fi

  return 1
}

wait_for_config_cli_path() {
  local provider_id="$1"
  local expected="$2"
  local attempts="${3:-40}"

  for _ in $(seq 1 "$attempts"); do
    local current
    current="$(config_cli_path "$provider_id")"
    if [[ "$current" == "$expected" ]]; then
      return 0
    fi
    sleep 0.5
  done

  return 1
}

wait_for_nonempty_config_detected_cli_path() {
  local provider_id="$1"
  local attempts="${2:-40}"

  for _ in $(seq 1 "$attempts"); do
    local current
    current="$(config_detected_cli_path "$provider_id")"
    if [[ -n "$current" ]]; then
      printf '%s\n' "$current"
      return 0
    fi
    sleep 0.5
  done

  return 1
}

wait_for_nonempty_config_agent_scalar() {
  local key="$1"
  local attempts="${2:-40}"

  for _ in $(seq 1 "$attempts"); do
    local current
    current="$(config_agent_scalar "$key")"
    if [[ -n "$current" ]]; then
      printf '%s\n' "$current"
      return 0
    fi
    sleep 0.5
  done

  return 1
}

sql_scalar() {
  local query="$1"
  sqlite3 -readonly -cmd '.timeout 1000' "$DB_PATH" "$query"
}

wait_for_completed_agent_run() {
  local prompt="$1"
  local provider_id="$2"
  local attempts="${3:-120}"
  python3 "$NATIVE_SMOKE_HELPER" \
    agent-run \
    --db "$DB_PATH" \
    --prompt "$prompt" \
    --provider-id "$provider_id" \
    --attempts "$attempts"
}

wait_for_completed_workflow_run() {
  local prompt="$1"
  local attempts="${2:-160}"
  python3 "$NATIVE_SMOKE_HELPER" \
    workflow-run \
    --db "$DB_PATH" \
    --prompt "$prompt" \
    --attempts "$attempts"
}

wait_for_crash_state_contains() {
  local sentinel="$1"
  local attempts="$2"
  shift 2
  local args=(
    crash-state
    --path "$CRASH_STATE_PATH"
    --sentinel "$sentinel"
    --attempts "$attempts"
  )
  for expected_cwd in "$@"; do
    args+=(--cwd "$expected_cwd")
  done
  python3 "$NATIVE_SMOKE_HELPER" \
    "${args[@]}"
}

capture_step() {
  local step_dir="$1"
  local notes="$2"
  local app_name="${3:-$APP_NAME}"
  mkdir -p "$step_dir"

  if [[ -n "$app_name" ]]; then
    refresh_current_pid
    activate_app "$CURRENT_PID"
    sleep 0.2
  fi

  local capture_args=(
    --out "$step_dir"
    --log "$LOG_FILE"
    --db "$DB_PATH"
    --notes "$notes"
  )

  if [[ -n "$app_name" ]]; then
    capture_args=(--app "$app_name" "${capture_args[@]}")
  fi

  "$CAPTURE_EVIDENCE" "${capture_args[@]}" >/dev/null
  read_store_json >"$step_dir/store.json"
}

kill_kartix
backup_config
backup_window_state
reset_app_state
rm -f "$CONFIG_PATH"
build_bundle
mkdir -p "$LOG_DIR"

echo "[native-smoke] starting app"
BEFORE_STARTED="$(count_matches '"message":"Kartix started"' "$LOG_FILE")"
BEFORE_CREATED="$(count_matches '"message":"pty session created"' "$LOG_FILE")"
BEFORE_STARTUP_CRASH_REPORT="$(latest_startup_crash_report)"
open -n "$APP_BUNDLE"

LAUNCH_STARTED="$(wait_for_launch_or_crash '"message":"Kartix started"' "$LOG_FILE" "$BEFORE_STARTED" "$BEFORE_STARTUP_CRASH_REPORT")"
LAUNCH_CREATED="$(wait_for_stable_increase '"message":"pty session created"' "$LOG_FILE" "$BEFORE_CREATED")"
CURRENT_PID="$(pgrep -nx kartix)"

wait_for_path "$WEBKIT_ROOT"
wait_for_store_value "savedTabsCount" "1" 80
INITIAL_TITLES="$(store_value "savedTabsTitles")"
assert_titles_equal "$INITIAL_TITLES" '["Terminal 1"]'

STEP_DIR="$OUT_DIR/01-launch"
capture_step "$STEP_DIR" "Scenario: launch Kartix from a clean state and verify startup created one PTY-backed tab."
LAUNCH_SAVED_TABS="$(store_value "savedTabsCount")"
write_lines "$STEP_DIR/assertions.txt" \
  "scenario=launch" \
  "started_delta=$((LAUNCH_STARTED - BEFORE_STARTED))" \
  "startup_pty_delta=$((LAUNCH_CREATED - BEFORE_CREATED))" \
  "saved_tabs=$LAUNCH_SAVED_TABS" \
  "titles=$INITIAL_TITLES"
NATIVE_LAUNCH_STATUS="pass"

echo "[native-smoke] recording post-launch native state"
STEP_DIR="$OUT_DIR/02-launch-state"
capture_step "$STEP_DIR" "Scenario: confirm the packaged native app remains responsive after startup and persists one PTY-backed tab."
LAUNCH_STATE_SIDEBAR="$(store_value "sidebarOpen")"
LAUNCH_STATE_AGENT_PANEL="$(store_value "agentPanelOpen")"
LAUNCH_STATE_SAVED_TABS="$(store_value "savedTabsCount")"
LAUNCH_STATE_TITLES="$(store_value "savedTabsTitles")"
write_lines "$STEP_DIR/assertions.txt" \
  "scenario=launch-state" \
  "sidebarOpen=$LAUNCH_STATE_SIDEBAR" \
  "agentPanelOpen=$LAUNCH_STATE_AGENT_PANEL" \
  "saved_tabs=$LAUNCH_STATE_SAVED_TABS" \
  "titles=$LAUNCH_STATE_TITLES"
assert_workspace_state_stable "launch-state" "1" "Terminal 1" '["Terminal 1"]' "1"
NATIVE_LAUNCH_STATE_STATUS="pass"

echo "[native-smoke] opening the sidebar"
if [[ "$(store_value "sidebarOpen")" == "true" ]]; then
  if ! retry_menu_item_until_store_value "View" "Toggle Sidebar" "sidebarOpen" "false" 4 24 2; then
    fail_blocker "sidebar-open" "View > Toggle Sidebar did not close a pre-opened sidebar"
  fi
fi
if ! retry_menu_item_until_store_value "View" "Toggle Sidebar" "sidebarOpen" "true" 4 24 2; then
  fail_blocker "sidebar-open" "View > Toggle Sidebar did not flip persisted sidebar state"
fi

STEP_DIR="$OUT_DIR/03-sidebar-open"
capture_step "$STEP_DIR" "Scenario: open the sidebar from the native View menu and confirm persisted layout state flips to sidebarOpen=true."
SIDEBAR_STEP_OPEN="$(store_value "sidebarOpen")"
SIDEBAR_STEP_VIEW="$(store_value "workspaceView")"
write_lines "$STEP_DIR/assertions.txt" \
  "scenario=sidebar-open" \
  "sidebarOpen=$SIDEBAR_STEP_OPEN" \
  "workspaceView=$SIDEBAR_STEP_VIEW"
SIDEBAR_STATUS="pass"

echo "[native-smoke] opening settings from the native menu"
if ! retry_menu_item_until_store_value "View" "Open Settings" "workspaceView" "settings" 4 24 2; then
  fail_blocker "settings-surface" "View > Open Settings did not reach the settings surface"
fi
assert_workspace_state_stable "settings-surface" "1" "Terminal 1" '["Terminal 1"]' "1"

STEP_DIR="$OUT_DIR/04-settings-surface"
capture_step "$STEP_DIR" "Scenario: open the Settings surface from the native View menu and confirm the persisted workspace view switches to settings."
SETTINGS_STEP_SIDEBAR="$(store_value "sidebarOpen")"
SETTINGS_STEP_VIEW="$(store_value "workspaceView")"
write_lines "$STEP_DIR/assertions.txt" \
  "scenario=settings-surface" \
  "sidebarOpen=$SETTINGS_STEP_SIDEBAR" \
  "workspaceView=$SETTINGS_STEP_VIEW"
SETTINGS_SURFACE_STATUS="pass"

CLAUDE_BIN="$(command -v claude || true)"
CONFIGURED_CLAUDE_BIN="$(config_cli_path "claude_code_cli")"
CONFIGURED_CODEX_BIN="$(config_cli_path "codex_cli")"
CONFIGURED_GEMINI_BIN="$(config_cli_path "gemini_cli")"
CLAUDE_BIN="$(resolve_cli_binary "claude" "$CONFIGURED_CLAUDE_BIN" || true)"
CODEX_BIN="$(resolve_cli_binary "codex" "$CONFIGURED_CODEX_BIN" || true)"
GEMINI_BIN="$(resolve_cli_binary "gemini" "$CONFIGURED_GEMINI_BIN" || true)"

echo "[native-smoke] verifying first-launch CLI bootstrap"
BOOTSTRAP_COMPLETED_AT="$(wait_for_nonempty_config_agent_scalar "bootstrap_completed_at" 40 || true)"
if [[ -z "$BOOTSTRAP_COMPLETED_AT" ]]; then
  fail_blocker "install-bootstrap" "kartix.toml did not record bootstrap_completed_at on first launch"
fi
if ! grep -Fq "[agents.install_checks.claude_code_cli]" "$CONFIG_PATH"; then
  fail_blocker "install-bootstrap" "kartix.toml did not persist the Claude install-check block"
fi
if ! grep -Fq "[agents.install_checks.codex_cli]" "$CONFIG_PATH"; then
  fail_blocker "install-bootstrap" "kartix.toml did not persist the Codex install-check block"
fi
if ! grep -Fq "[agents.install_checks.gemini_cli]" "$CONFIG_PATH"; then
  fail_blocker "install-bootstrap" "kartix.toml did not persist the Gemini install-check block"
fi

BOOTSTRAP_CLAUDE_PATH="$(config_detected_cli_path "claude_code_cli")"
BOOTSTRAP_CODEX_PATH="$(config_detected_cli_path "codex_cli")"
BOOTSTRAP_GEMINI_PATH="$(config_detected_cli_path "gemini_cli")"

if [[ -n "$CLAUDE_BIN" ]]; then
  if [[ -z "$BOOTSTRAP_CLAUDE_PATH" ]]; then
    fail_blocker "install-bootstrap" "kartix.toml did not persist the Claude bootstrap path"
  fi
  if [[ ! -x "$BOOTSTRAP_CLAUDE_PATH" ]]; then
    fail_blocker "install-bootstrap" "the saved Claude bootstrap path is not executable"
  fi
fi

if [[ -n "$CODEX_BIN" ]]; then
  if [[ -z "$BOOTSTRAP_CODEX_PATH" ]]; then
    fail_blocker "install-bootstrap" "kartix.toml did not persist the Codex bootstrap path"
  fi
  if [[ ! -x "$BOOTSTRAP_CODEX_PATH" ]]; then
    fail_blocker "install-bootstrap" "the saved Codex bootstrap path is not executable"
  fi
fi

if [[ -n "$GEMINI_BIN" ]]; then
  if [[ -z "$BOOTSTRAP_GEMINI_PATH" ]]; then
    fail_blocker "install-bootstrap" "kartix.toml did not persist the Gemini bootstrap path"
  fi
  if [[ ! -x "$BOOTSTRAP_GEMINI_PATH" ]]; then
    fail_blocker "install-bootstrap" "the saved Gemini bootstrap path is not executable"
  fi
fi

STEP_DIR="$OUT_DIR/04b-install-bootstrap"
capture_step "$STEP_DIR" "Scenario: first launch from a clean config automatically detects installed CLIs, persists the bootstrap snapshot in kartix.toml, and records install checks before any manual remediation."
cp "$CONFIG_PATH" "$STEP_DIR/kartix.toml"
write_lines "$STEP_DIR/assertions.txt" \
  "scenario=install-bootstrap" \
  "bootstrap_completed_at=$BOOTSTRAP_COMPLETED_AT" \
  "claude_detected_path=$BOOTSTRAP_CLAUDE_PATH" \
  "codex_detected_path=$BOOTSTRAP_CODEX_PATH" \
  "gemini_detected_path=$BOOTSTRAP_GEMINI_PATH"
INSTALL_BOOTSTRAP_STATUS="pass"

LIVE_PROVIDER_BLOCKER=""
if [[ -z "$CLAUDE_BIN" ]]; then
  LIVE_PROVIDER_BLOCKER="claude binary is required for the live smoke path"
  STEP_DIR="$OUT_DIR/05-settings-roundtrip"
  record_env_blocked_step \
    "$STEP_DIR" \
    "settings-roundtrip" \
    "Scenario: save explicit CLI path remediation from the packaged Settings surface, persist it to kartix.toml, return to Sessions, and reopen Settings to confirm the saved overrides reload in-app." \
    "$LIVE_PROVIDER_BLOCKER"
  SETTINGS_SAVE_STATUS="env-blocked"
else
  SMOKE_CLAUDE_BIN="$OUT_DIR/claude-smoke-link"
  ln -sf "$CLAUDE_BIN" "$SMOKE_CLAUDE_BIN"
  OPERATOR_TOKEN="KARTIX_OPERATOR_SMOKE_$(date +%H%M%S)"
  WORKFLOW_STAGE1_TOKEN="KARTIX_WORKFLOW_STAGE1_$(date +%H%M%S)"
  WORKFLOW_STAGE2_TOKEN="KARTIX_WORKFLOW_STAGE2_$(date +%H%M%S)"
  CLAUDE_EXPLICIT_PATTERN="\"cli_id\":\"claude_code_cli\",\"path\":\"$SMOKE_CLAUDE_BIN\",\"tier\":\"ExplicitPath\""
  CODEX_EXPLICIT_PATTERN="\"cli_id\":\"codex_cli\",\"path\":\"$CODEX_BIN\",\"tier\":\"ExplicitPath\""
  BEFORE_CLAUDE_EXPLICIT_COUNT="$(count_matches "$CLAUDE_EXPLICIT_PATTERN" "$LOG_FILE")"
  BEFORE_CODEX_EXPLICIT_COUNT="$(count_matches "$CODEX_EXPLICIT_PATTERN" "$LOG_FILE")"
  CODEX_SETTINGS_PROVED=0

  echo "[native-smoke] saving provider remediation paths from the packaged Settings surface"
  if ! wait_for_ax_press "AXRadioButton" "Agents" 0 24 && ! wait_for_ax_press "AXButton" "Agents" 0 24; then
    fail_blocker "settings-save" "Settings did not expose the Agents section switcher"
  fi
  if ! wait_for_ax_press "AXTextField" "Claude Code (CLI) explicit path override" 0 24; then
    fail_blocker "settings-save" "Claude settings override field was not reachable through AX"
  fi
  if ! replace_and_confirm_ax_text "AXTextField" "Claude Code (CLI) explicit path override" "$SMOKE_CLAUDE_BIN" 0; then
    fail_blocker "settings-save" "Claude settings override field did not update to the remediation path"
  fi
  if [[ -n "$CODEX_BIN" ]]; then
    if wait_for_ax_press "AXTextField" "Codex CLI explicit path override" 0 24; then
      if replace_and_confirm_ax_text "AXTextField" "Codex CLI explicit path override" "$CODEX_BIN" 0; then
        CODEX_SETTINGS_PROVED=1
      else
        echo "[native-smoke] warning: Codex settings override field did not update to the remediation path" >&2
      fi
    else
      echo "[native-smoke] warning: Codex settings override field was not reachable through AX" >&2
    fi
  fi
  if ! wait_for_ax_press "AXButton" "Save Changes" 0 24 && ! wait_for_ax_press "AXButton" "Save Settings" 0 24; then
    fail_blocker "settings-save" "Save Changes button was not reachable through AX"
  fi
  if ! wait_for_config_cli_path "claude_code_cli" "$SMOKE_CLAUDE_BIN" 80; then
    fail_blocker "settings-save" "kartix.toml did not persist the Claude explicit path override"
  fi
  if [[ "$CODEX_SETTINGS_PROVED" == "1" ]]; then
    if ! wait_for_config_cli_path "codex_cli" "$CODEX_BIN" 80; then
      fail_blocker "settings-save" "kartix.toml did not persist the Codex explicit path override"
    fi
  fi
  if ! wait_for_log_increase_maybe "$CLAUDE_EXPLICIT_PATTERN" "$LOG_FILE" "$BEFORE_CLAUDE_EXPLICIT_COUNT" 80; then
    fail_blocker "settings-save" "detection did not refresh Claude from the saved explicit path"
  fi
  if [[ "$CODEX_SETTINGS_PROVED" == "1" ]]; then
    if ! wait_for_log_increase_maybe "$CODEX_EXPLICIT_PATTERN" "$LOG_FILE" "$BEFORE_CODEX_EXPLICIT_COUNT" 80; then
      fail_blocker "settings-save" "detection did not refresh Codex from the saved explicit path"
    fi
  fi

  echo "[native-smoke] reloading the saved Settings form to prove the remediation roundtrip"
  if ! wait_for_ax_press "AXButton" "Back to Sessions" 0 24 || ! wait_for_store_value_stable "workspaceView" "sessions" 4 24; then
    fail_blocker "settings-save" "Back to Sessions did not return to the terminal workspace"
  fi
  assert_workspace_state_stable "settings-reload" "1" "Terminal 1" '["Terminal 1"]' "1"
  if ! retry_menu_item_until_store_value "View" "Open Settings" "workspaceView" "settings" 4 24 2; then
    fail_blocker "settings-save" "reopening Settings did not return to the settings surface"
  fi
  if ! wait_for_ax_press "AXRadioButton" "Agents" 0 24 && ! wait_for_ax_press "AXButton" "Agents" 0 24; then
    fail_blocker "settings-save" "reopened Settings did not expose the Agents section switcher"
  fi
  if ! wait_for_ax_press "AXTextField" "Claude Code (CLI) explicit path override" 0 24; then
    fail_blocker "settings-save" "reopened Settings did not expose the Claude remediation field"
  fi
  if [[ "$CODEX_SETTINGS_PROVED" == "1" ]]; then
    if ! wait_for_ax_press "AXTextField" "Codex CLI explicit path override" 0 24; then
      fail_blocker "settings-save" "reopened Settings did not expose the Codex remediation field"
    fi
  fi

  STEP_DIR="$OUT_DIR/05-settings-roundtrip"
  capture_step "$STEP_DIR" "Scenario: save explicit CLI path remediation from the packaged Settings surface, persist it to kartix.toml, return to Sessions, and reopen Settings to confirm the saved overrides reload in-app."
  cp "$CONFIG_PATH" "$STEP_DIR/kartix.toml"
  CLAUDE_CONFIG_PATH_VALUE="$(config_cli_path "claude_code_cli")"
  if [[ "$CODEX_SETTINGS_PROVED" == "1" ]]; then
    CODEX_CONFIG_PATH_VALUE="$(config_cli_path "codex_cli")"
    CODEX_EXPLICIT_LOG_COUNT="$(count_matches "$CODEX_EXPLICIT_PATTERN" "$LOG_FILE")"
  else
    CODEX_CONFIG_PATH_VALUE="not-proven-this-run"
    CODEX_EXPLICIT_LOG_COUNT="not-proven-this-run"
  fi
  CLAUDE_EXPLICIT_LOG_COUNT="$(count_matches "$CLAUDE_EXPLICIT_PATTERN" "$LOG_FILE")"
  write_lines "$STEP_DIR/assertions.txt" \
    "scenario=settings-roundtrip" \
    "claude_path=$CLAUDE_CONFIG_PATH_VALUE" \
    "codex_path=$CODEX_CONFIG_PATH_VALUE" \
    "claude_explicit_log_count=$CLAUDE_EXPLICIT_LOG_COUNT" \
    "codex_explicit_log_count=$CODEX_EXPLICIT_LOG_COUNT"
  SETTINGS_SAVE_STATUS="pass"
fi

echo "[native-smoke] returning to the terminal workspace from the Settings surface"
if ! wait_for_ax_press "AXButton" "Back to Sessions" 0 24 || ! wait_for_store_value_stable "workspaceView" "sessions" 4 24; then
  fail_blocker "settings-save" "Back to Sessions did not return to the terminal workspace"
fi
assert_workspace_state_stable "terminal-workspace" "1" "Terminal 1" '["Terminal 1"]' "1"

echo "[native-smoke] recording a terminal command and opening the History surface"
HISTORY_TOKEN="KARTIX_HISTORY_SMOKE_$(date +%H%M%S)"
run_terminal_command "printf '%s\\n' '$HISTORY_TOKEN'"
if ! python3 "$NATIVE_SMOKE_HELPER" command-history --db "$DB_PATH" --substring "$HISTORY_TOKEN" --attempts 80 >"$OUT_DIR/05b-command-history-row.txt"; then
  fail_blocker "history-surface" "the terminal command was not persisted to command_history"
fi
if ! retry_menu_item_until_store_value "View" "Open History" "workspaceView" "history" 4 24 2; then
  fail_blocker "history-surface" "View > Open History did not reach the history surface"
fi
assert_workspace_state_stable "history-surface" "1" "Terminal 1" '["Terminal 1"]' "1"
if ! wait_for_ax_press "AXTextField" "Search command history" 0 24; then
  fail_blocker "history-surface" "the history search field was not reachable through AX"
fi
HISTORY_SEARCH_PROVEN="yes"
if ! replace_and_confirm_ax_text "AXTextField" "Search command history" "$HISTORY_TOKEN" 0; then
  HISTORY_SEARCH_PROVEN="no"
  echo "[native-smoke] warning: history search field was reachable, but AX text entry could not prove the token" >&2
fi
HISTORY_EXPORT_PROVEN="yes"
if ! wait_for_ax_press "AXButton" "Generate Export Preview" 0 24; then
  HISTORY_EXPORT_PROVEN="no"
  echo "[native-smoke] warning: history export button was not reachable through AX" >&2
fi

STEP_DIR="$OUT_DIR/05b-history-surface"
capture_step "$STEP_DIR" "Scenario: run a real terminal command, confirm it persists into SQLite command_history, then open the packaged History surface from the View menu and query that command token from the search field."
dump_ax_controls "$STEP_DIR/ax-controls.txt"
IFS='|' read -r HISTORY_SESSION_ID HISTORY_COMMAND_TEXT HISTORY_EXIT_CODE HISTORY_WORKING_DIR < "$OUT_DIR/05b-command-history-row.txt"
HISTORY_WORKSPACE_VIEW="$(store_value "workspaceView")"
HISTORY_SEARCH_VALUE="$(ax_value "AXTextField" "Search command history" 0 2>/dev/null || true)"
write_lines "$STEP_DIR/assertions.txt" \
  "scenario=history-surface" \
  "workspaceView=$HISTORY_WORKSPACE_VIEW" \
  "search_token_proven=$HISTORY_SEARCH_PROVEN" \
  "export_button_proven=$HISTORY_EXPORT_PROVEN" \
  "session_id=$HISTORY_SESSION_ID" \
  "search_value=$HISTORY_SEARCH_VALUE" \
  "recorded_command=$HISTORY_COMMAND_TEXT" \
  "exit_code=$HISTORY_EXIT_CODE" \
  "working_dir=$HISTORY_WORKING_DIR"
cp "$OUT_DIR/05b-command-history-row.txt" "$STEP_DIR/command-history-row.txt"
if [[ "$HISTORY_SEARCH_PROVEN" == "yes" && "$HISTORY_EXPORT_PROVEN" == "yes" ]]; then
  HISTORY_SURFACE_STATUS="pass"
else
  HISTORY_SURFACE_STATUS="pass-with-caveat"
fi

echo "[native-smoke] returning from the History surface to the terminal workspace"
if ! wait_for_ax_press "AXButton" "Back to Sessions" 0 24 || ! wait_for_store_value_stable "workspaceView" "sessions" 4 24; then
  if ! retry_menu_item_until_store_value "View" "Terminal Workspace" "workspaceView" "sessions" 4 24 2; then
    if ! click_sidebar_nav "Sessions" 136 || ! wait_for_store_value_stable "workspaceView" "sessions" 4 24; then
    fail_blocker "history-surface" "View > Terminal Workspace did not return from History to sessions"
    fi
  fi
fi
assert_workspace_state_stable "terminal-workspace-post-history" "1" "Terminal 1" '["Terminal 1"]' "1"

echo "[native-smoke] opening the operator panel from the native menu"
if [[ "$(store_value "agentPanelOpen")" == "true" ]]; then
  if ! click_menu_item "View" "Toggle Operator Panel" || ! wait_for_store_value_stable "agentPanelOpen" "false" 4 24; then
    fail_blocker "agent-panel-open" "View > Toggle Operator Panel did not close a pre-opened operator panel"
  fi
fi
if ! click_menu_item "View" "Toggle Operator Panel"; then
  fail_blocker "agent-panel-open" "View > Toggle Operator Panel was unavailable"
fi
if ! wait_for_store_value_stable "agentPanelOpen" "true" 4 24; then
  fail_blocker "agent-panel-open" "View > Toggle Operator Panel did not flip persisted operator state"
fi
assert_workspace_state_stable "agent-panel-open" "1" "Terminal 1" '["Terminal 1"]' "1"

STEP_DIR="$OUT_DIR/06-agent-panel-open"
capture_step "$STEP_DIR" "Scenario: open the operator panel from the native View menu and confirm the persisted layout state reflects the panel."
AGENT_PANEL_STEP_OPEN="$(store_value "agentPanelOpen")"
AGENT_PANEL_STEP_VIEW="$(store_value "workspaceView")"
write_lines "$STEP_DIR/assertions.txt" \
  "scenario=agent-panel-open" \
  "agentPanelOpen=$AGENT_PANEL_STEP_OPEN" \
  "workspaceView=$AGENT_PANEL_STEP_VIEW"
AGENT_PANEL_STATUS="pass"

echo "[native-smoke] running a real packaged operator task"
if [[ -n "$LIVE_PROVIDER_BLOCKER" ]]; then
  STEP_DIR="$OUT_DIR/07-agent-live"
  record_env_blocked_step \
    "$STEP_DIR" \
    "agent-live" \
    "Scenario: submit a real Claude operator run from the packaged app and confirm the run plus transcript were persisted in SQLite." \
    "$LIVE_PROVIDER_BLOCKER"
  AGENT_LIVE_STATUS="env-blocked"
else
  OPERATOR_PROMPT="Reply with exactly $OPERATOR_TOKEN and stop. Do not modify files."
  if ! replace_and_confirm_ax_text "AXTextArea" "Natural-Language Task" "$OPERATOR_PROMPT" 0; then
    fail_blocker "agent-live" "Natural-Language Task editor was not reachable through AX"
  fi
  if ! wait_for_ax_press "AXButton" "Run" 0 24; then
    fail_blocker "agent-live" "Run button was not reachable through AX"
  fi
  AGENT_RUN_DETAIL="$(wait_for_completed_agent_run "$OPERATOR_PROMPT" "claude_code_cli" 160)" || {
    fail_blocker "agent-live" "packaged operator run did not complete successfully"
  }
  IFS='|' read -r AGENT_RUN_ID AGENT_RUN_STATUS AGENT_EXIT_CODE AGENT_RUN_ERROR AGENT_RUN_CWD <<<"$AGENT_RUN_DETAIL"
  AGENT_ASSISTANT_EVENTS="$(sql_scalar "SELECT count(*) FROM agent_events WHERE run_id = '$AGENT_RUN_ID' AND event_type = 'assistant_output';")"
  AGENT_COMPLETION_EVENTS="$(sql_scalar "SELECT count(*) FROM agent_events WHERE run_id = '$AGENT_RUN_ID' AND event_type = 'completion';")"
  AGENT_LAST_OUTPUT="$(sql_scalar "SELECT text FROM agent_events WHERE run_id = '$AGENT_RUN_ID' AND event_type = 'assistant_output' ORDER BY seq DESC LIMIT 1;")"
  AGENT_TOKEN_MATCHES="$(sql_scalar "SELECT count(*) FROM agent_events WHERE run_id = '$AGENT_RUN_ID' AND event_type = 'assistant_output' AND instr(text, '$OPERATOR_TOKEN') > 0;")"
  if [[ "$AGENT_RUN_STATUS" != "completed" || "${AGENT_EXIT_CODE:-}" != "0" || "$AGENT_ASSISTANT_EVENTS" -lt 1 || "$AGENT_COMPLETION_EVENTS" -lt 1 || "$AGENT_TOKEN_MATCHES" -lt 1 ]]; then
    fail_blocker "agent-live" "operator run DB assertions did not prove a completed live Claude run"
  fi

  STEP_DIR="$OUT_DIR/07-agent-live"
  capture_step "$STEP_DIR" "Scenario: submit a real Claude operator run from the packaged app and confirm the run plus transcript were persisted in SQLite."
  write_lines "$STEP_DIR/assertions.txt" \
    "scenario=agent-live" \
    "run_id=$AGENT_RUN_ID" \
    "status=$AGENT_RUN_STATUS" \
    "exit_code=$AGENT_EXIT_CODE" \
    "assistant_event_count=$AGENT_ASSISTANT_EVENTS" \
    "completion_event_count=$AGENT_COMPLETION_EVENTS" \
    "token_match_count=$AGENT_TOKEN_MATCHES" \
    "cwd=$AGENT_RUN_CWD" \
    "last_output=$AGENT_LAST_OUTPUT"
  AGENT_RUN_ROW_QUERY="SELECT id, provider_id, status, approval_mode, cwd, exit_code, COALESCE(error, '') FROM agent_runs WHERE id = '$AGENT_RUN_ID';"
  AGENT_EVENTS_QUERY="SELECT seq, event_type, stream, text FROM agent_events WHERE run_id = '$AGENT_RUN_ID' ORDER BY seq ASC;"
  sql_scalar "$AGENT_RUN_ROW_QUERY" >"$STEP_DIR/agent-run-row.txt"
  sql_scalar "$AGENT_EVENTS_QUERY" >"$STEP_DIR/agent-events.txt"
  AGENT_LIVE_STATUS="pass"
fi

echo "[native-smoke] running the packaged sequential workflow"
if [[ -n "$LIVE_PROVIDER_BLOCKER" ]]; then
  STEP_DIR="$OUT_DIR/08-workflow-live"
  record_env_blocked_step \
    "$STEP_DIR" \
    "workflow-live" \
    "Scenario: run the packaged sequential workflow and confirm the workflow run plus step handoff rows were persisted in SQLite." \
    "$LIVE_PROVIDER_BLOCKER"
  WORKFLOW_LIVE_STATUS="env-blocked"
else
  # Keep the workflow smoke prompt shaped like a normal baton handoff. The
  # earlier "internal automated QA" / exact-line contract started tripping
  # Claude's prompt-injection heuristics and left the packaged workflow stuck in
  # a running state long enough to fail the native smoke timeout.
  WORKFLOW_PROMPT="Create a one-line baton for the next stage. It must include the exact text $WORKFLOW_STAGE1_TOKEN and tell the next stage: do not edit files; reply with exactly $WORKFLOW_STAGE2_TOKEN and nothing else. Output only that baton line."
  if ! replace_and_confirm_ax_text "AXTextArea" "Workflow goal" "$WORKFLOW_PROMPT" 0; then
    fail_blocker "workflow-live" "Workflow goal editor was not reachable through AX"
  fi
  if ! wait_for_ax_press "AXButton" "Run Workflow" 0 24; then
    fail_blocker "workflow-live" "Run Workflow button was not reachable through AX"
  fi
  WORKFLOW_RUN_DETAIL="$(wait_for_completed_workflow_run "$WORKFLOW_PROMPT" 240)" || {
    fail_blocker "workflow-live" "packaged workflow run did not complete successfully"
  }
  IFS='|' read -r WORKFLOW_RUN_ID WORKFLOW_RUN_STATUS WORKFLOW_RUN_ERROR WORKFLOW_RUN_CWD <<<"$WORKFLOW_RUN_DETAIL"
  WORKFLOW_STEP_COUNT="$(sql_scalar "SELECT count(*) FROM workflow_steps WHERE workflow_run_id = '$WORKFLOW_RUN_ID';")"
  WORKFLOW_COMPLETED_STEP_COUNT="$(sql_scalar "SELECT count(*) FROM workflow_steps WHERE workflow_run_id = '$WORKFLOW_RUN_ID' AND status = 'completed';")"
  WORKFLOW_AGENT_LINK_COUNT="$(sql_scalar "SELECT count(*) FROM workflow_steps WHERE workflow_run_id = '$WORKFLOW_RUN_ID' AND agent_run_id IS NOT NULL;")"
  WORKFLOW_OUTPUT_COUNT="$(sql_scalar "SELECT count(*) FROM workflow_steps WHERE workflow_run_id = '$WORKFLOW_RUN_ID' AND output_summary IS NOT NULL AND trim(output_summary) != '';")"
  WORKFLOW_STAGE1_MATCHES="$(sql_scalar "SELECT count(*) FROM workflow_steps WHERE workflow_run_id = '$WORKFLOW_RUN_ID' AND instr(output_summary, '$WORKFLOW_STAGE1_TOKEN') > 0;")"
  WORKFLOW_STAGE2_MATCHES="$(sql_scalar "SELECT count(*) FROM workflow_steps WHERE workflow_run_id = '$WORKFLOW_RUN_ID' AND instr(output_summary, '$WORKFLOW_STAGE2_TOKEN') > 0;")"
  WORKFLOW_RUN_ROW_QUERY="SELECT id, status, COALESCE(error, ''), cwd FROM workflow_runs WHERE id = '$WORKFLOW_RUN_ID';"
  WORKFLOW_STEPS_QUERY="SELECT stage_index, step_index, provider_id, status, COALESCE(agent_run_id, ''), COALESCE(output_summary, '') FROM workflow_steps WHERE workflow_run_id = '$WORKFLOW_RUN_ID' ORDER BY stage_index ASC, step_index ASC;"
  if [[ "$WORKFLOW_RUN_STATUS" != "completed" || "$WORKFLOW_STEP_COUNT" -lt 2 || "$WORKFLOW_COMPLETED_STEP_COUNT" -lt 2 || "$WORKFLOW_AGENT_LINK_COUNT" -lt 2 || "$WORKFLOW_OUTPUT_COUNT" -lt 2 ]]; then
    STEP_DIR="$OUT_DIR/08-workflow-live"
    capture_step "$STEP_DIR" "Scenario: run the packaged sequential workflow and confirm the workflow run plus step handoff rows were persisted in SQLite."
    write_lines "$STEP_DIR/assertions.txt" \
      "scenario=workflow-live" \
      "status=failed-assertion" \
      "run_id=$WORKFLOW_RUN_ID" \
      "workflow_status=$WORKFLOW_RUN_STATUS" \
      "step_count=$WORKFLOW_STEP_COUNT" \
      "completed_step_count=$WORKFLOW_COMPLETED_STEP_COUNT" \
      "agent_link_count=$WORKFLOW_AGENT_LINK_COUNT" \
      "output_count=$WORKFLOW_OUTPUT_COUNT" \
      "stage1_token_matches=$WORKFLOW_STAGE1_MATCHES" \
      "stage2_token_matches=$WORKFLOW_STAGE2_MATCHES" \
      "cwd=$WORKFLOW_RUN_CWD"
    sql_scalar "$WORKFLOW_RUN_ROW_QUERY" >"$STEP_DIR/workflow-run-row.txt"
    sql_scalar "$WORKFLOW_STEPS_QUERY" >"$STEP_DIR/workflow-steps.txt"
    fail_blocker "workflow-live" "workflow SQLite assertions did not prove a completed live packaged workflow"
  fi
  WORKFLOW_HANDOFF_PROVEN="yes"
  if [[ "$WORKFLOW_STAGE1_MATCHES" -lt 1 || "$WORKFLOW_STAGE2_MATCHES" -lt 1 ]]; then
    WORKFLOW_HANDOFF_PROVEN="no"
    echo "[native-smoke] warning: workflow completed, but token-based handoff proof was not present in every step summary" >&2
  fi

  STEP_DIR="$OUT_DIR/08-workflow-live"
  capture_step "$STEP_DIR" "Scenario: run the packaged sequential workflow and confirm the workflow run plus step handoff rows were persisted in SQLite."
  write_lines "$STEP_DIR/assertions.txt" \
    "scenario=workflow-live" \
    "run_id=$WORKFLOW_RUN_ID" \
    "status=$WORKFLOW_RUN_STATUS" \
    "step_count=$WORKFLOW_STEP_COUNT" \
    "completed_step_count=$WORKFLOW_COMPLETED_STEP_COUNT" \
    "agent_link_count=$WORKFLOW_AGENT_LINK_COUNT" \
    "output_count=$WORKFLOW_OUTPUT_COUNT" \
    "stage1_token_matches=$WORKFLOW_STAGE1_MATCHES" \
    "stage2_token_matches=$WORKFLOW_STAGE2_MATCHES" \
    "handoff_proven=$WORKFLOW_HANDOFF_PROVEN" \
    "cwd=$WORKFLOW_RUN_CWD"
  sql_scalar "$WORKFLOW_RUN_ROW_QUERY" >"$STEP_DIR/workflow-run-row.txt"
  sql_scalar "$WORKFLOW_STEPS_QUERY" >"$STEP_DIR/workflow-steps.txt"
  if [[ "$WORKFLOW_HANDOFF_PROVEN" == "yes" ]]; then
    WORKFLOW_LIVE_STATUS="pass"
  else
    WORKFLOW_LIVE_STATUS="pass-with-caveat"
  fi
fi

echo "[native-smoke] closing the operator panel from the native menu"
if [[ "$(store_value "agentPanelOpen")" == "true" ]]; then
  if ! click_menu_item "View" "Toggle Operator Panel"; then
    fail_blocker "agent-panel-close" "View > Toggle Operator Panel was unavailable for closing"
  fi
  if ! wait_for_store_value_stable "agentPanelOpen" "false" 4 24; then
    fail_blocker "agent-panel-close" "View > Toggle Operator Panel did not settle closed"
  fi
fi
assert_workspace_state_stable "agent-panel-close" "1" "Terminal 1" '["Terminal 1"]' "1"

echo "[native-smoke] creating a second tab"
BEFORE_TAB_CREATE_CREATED="$(count_matches '"message":"pty session created"' "$LOG_FILE")"
if ! click_menu_item "File" "New Tab"; then
  fail_blocker "tab-create" "File > New Tab was unavailable"
fi
if ! wait_for_log_increase_maybe '"message":"pty session created"' "$LOG_FILE" "$BEFORE_TAB_CREATE_CREATED" 24; then
  if ! click_menu_item "File" "New Tab" || ! wait_for_log_increase_maybe '"message":"pty session created"' "$LOG_FILE" "$BEFORE_TAB_CREATE_CREATED" 24; then
    fail_blocker "tab-create" "native menu path did not create a second PTY-backed tab"
  fi
fi
if ! wait_for_store_value_maybe "savedTabsCount" "2" 40; then
  fail_blocker "tab-create" "native menu shortcut path did not produce a second tab"
fi
TAB_TITLES="$(store_value "savedTabsTitles")"
assert_unique_titles "$TAB_TITLES"
assert_workspace_state_stable "tab-create" "2" "Terminal 2" '["Terminal 1", "Terminal 2"]' "1"

STEP_DIR="$OUT_DIR/09-tab-create"
capture_step "$STEP_DIR" "Scenario: create a second tab from the native File menu and confirm the saved tab metadata updates."
TAB_CREATE_SAVED_TABS="$(store_value "savedTabsCount")"
TAB_CREATE_ACTIVE_TAB="$(store_value "activeTabTitle")"
write_lines "$STEP_DIR/assertions.txt" \
  "scenario=tab-create" \
  "saved_tabs=$TAB_CREATE_SAVED_TABS" \
  "active_tab=$TAB_CREATE_ACTIVE_TAB" \
  "titles=$TAB_TITLES"
TAB_CREATE_STATUS="pass"

echo "[native-smoke] switching to tab 1"
if ! click_menu_item "Window" "Select Tab 1"; then
  fail_blocker "tab-switch" "Window > Select Tab 1 was unavailable"
fi
if ! wait_for_store_value_maybe "activeTabTitle" "Terminal 1" 40; then
  fail_blocker "tab-switch" "native menu shortcut path did not activate Terminal 1"
fi
assert_workspace_state_stable "tab-switch" "2" "Terminal 1" '["Terminal 1", "Terminal 2"]' "1"

STEP_DIR="$OUT_DIR/10-tab-switch"
capture_step "$STEP_DIR" "Scenario: switch back to the first tab with the native Window menu and confirm the active saved tab changes."
TAB_SWITCH_SAVED_TABS="$(store_value "savedTabsCount")"
TAB_SWITCH_ACTIVE_TAB="$(store_value "activeTabTitle")"
TAB_SWITCH_TITLES="$(store_value "savedTabsTitles")"
write_lines "$STEP_DIR/assertions.txt" \
  "scenario=tab-switch" \
  "saved_tabs=$TAB_SWITCH_SAVED_TABS" \
  "active_tab=$TAB_SWITCH_ACTIVE_TAB" \
  "titles=$TAB_SWITCH_TITLES"
TAB_SWITCH_STATUS="pass"

echo "[native-smoke] switching back to tab 2"
if ! click_menu_item "Window" "Select Tab 2"; then
  fail_blocker "tab-switch" "Window > Select Tab 2 was unavailable"
fi
if ! wait_for_store_value_maybe "activeTabTitle" "Terminal 2" 40; then
  fail_blocker "tab-switch" "native menu shortcut path did not reactivate Terminal 2"
fi

echo "[native-smoke] closing the active tab"
if ! click_menu_item "File" "Close Tab"; then
  fail_blocker "tab-close" "File > Close Tab was unavailable"
fi
if ! wait_for_store_value_maybe "savedTabsCount" "1" 40; then
  fail_blocker "tab-close" "native menu shortcut path did not close the active tab"
fi
assert_workspace_state_stable "tab-close" "1" "Terminal 1" '["Terminal 1"]' "1"

STEP_DIR="$OUT_DIR/11-tab-close"
capture_step "$STEP_DIR" "Scenario: close the active tab from the native File menu and confirm the workspace returns to a single saved tab."
TAB_CLOSE_SAVED_TABS="$(store_value "savedTabsCount")"
TAB_CLOSE_ACTIVE_TAB="$(store_value "activeTabTitle")"
TAB_CLOSE_TITLES="$(store_value "savedTabsTitles")"
write_lines "$STEP_DIR/assertions.txt" \
  "scenario=tab-close" \
  "saved_tabs=$TAB_CLOSE_SAVED_TABS" \
  "active_tab=$TAB_CLOSE_ACTIVE_TAB" \
  "titles=$TAB_CLOSE_TITLES"
TAB_CLOSE_STATUS="pass"

echo "[native-smoke] creating a fresh second tab for split validation"
BEFORE_SPLIT_SETUP_CREATED="$(count_matches '"message":"pty session created"' "$LOG_FILE")"
if ! click_menu_item "File" "New Tab"; then
  fail_blocker "split-right" "File > New Tab was unavailable during split setup"
fi
if ! wait_for_log_increase_maybe '"message":"pty session created"' "$LOG_FILE" "$BEFORE_SPLIT_SETUP_CREATED" 24; then
  if ! click_menu_item "File" "New Tab" || ! wait_for_log_increase_maybe '"message":"pty session created"' "$LOG_FILE" "$BEFORE_SPLIT_SETUP_CREATED" 24; then
    fail_blocker "split-right" "native menu path did not recreate the split-setup tab"
  fi
fi
if ! wait_for_store_value_maybe "savedTabsCount" "2" 40; then
  fail_blocker "split-right" "split setup did not recreate a second tab"
fi
SPLIT_SETUP_ACTIVE_TITLE="$(store_value "activeTabTitle")"
SPLIT_SETUP_TITLES="$(store_value "savedTabsTitles")"
if [[ -z "$SPLIT_SETUP_ACTIVE_TITLE" || "$SPLIT_SETUP_ACTIVE_TITLE" == "null" ]]; then
  fail_blocker "split-right" "split setup did not leave an active tab selected"
fi
assert_unique_titles "$SPLIT_SETUP_TITLES"
assert_workspace_state_stable "split-right-setup" "2" "$SPLIT_SETUP_ACTIVE_TITLE" "$SPLIT_SETUP_TITLES" "1"

echo "[native-smoke] splitting the active tab to the right"
BEFORE_SPLIT_RIGHT_CREATED="$(count_matches '"message":"pty session created"' "$LOG_FILE")"
if ! click_menu_item "View" "Split Right"; then
  fail_blocker "split-right" "View > Split Right was unavailable"
fi
if ! wait_for_log_increase_maybe '"message":"pty session created"' "$LOG_FILE" "$BEFORE_SPLIT_RIGHT_CREATED" 24; then
  if ! click_menu_item "View" "Split Right" || ! wait_for_log_increase_maybe '"message":"pty session created"' "$LOG_FILE" "$BEFORE_SPLIT_RIGHT_CREATED" 24; then
    fail_blocker "split-right" "native menu path did not create the split PTY"
  fi
fi
if ! wait_for_store_value_maybe "activeTabTerminalCount" "2" 40; then
  fail_blocker "split-right" "split-right did not create a second pane in the active tab"
fi
assert_workspace_state_stable "split-right" "2" "$SPLIT_SETUP_ACTIVE_TITLE" "$SPLIT_SETUP_TITLES" "2"

STEP_DIR="$OUT_DIR/12-split-right"
capture_step "$STEP_DIR" "Scenario: split the active tab from the native View menu and confirm the active saved tab now contains two terminal panes."
SPLIT_RIGHT_SAVED_TABS="$(store_value "savedTabsCount")"
SPLIT_RIGHT_ACTIVE_TAB="$(store_value "activeTabTitle")"
SPLIT_RIGHT_TERMINALS="$(store_value "activeTabTerminalCount")"
SPLIT_RIGHT_TITLES_STEP="$(store_value "savedTabsTitles")"
write_lines "$STEP_DIR/assertions.txt" \
  "scenario=split-right" \
  "saved_tabs=$SPLIT_RIGHT_SAVED_TABS" \
  "active_tab=$SPLIT_RIGHT_ACTIVE_TAB" \
  "active_tab_terminal_count=$SPLIT_RIGHT_TERMINALS" \
  "titles=$SPLIT_RIGHT_TITLES_STEP"
SPLIT_RIGHT_STATUS="pass"

RESTORE_CWD_ALIAS="/tmp/kartix-native-restore-$(date +%H%M%S)"
RESTORE_CWD_CANONICAL="$(
  python3 - "$RESTORE_CWD_ALIAS" <<'PY'
import os
import sys

print(os.path.realpath(sys.argv[1]))
PY
)"
RESTORE_SENTINEL="KARTIX_RESTORE_SCROLLBACK_$(date +%H%M%S)"
RESTORE_COMMAND="mkdir -p $RESTORE_CWD_ALIAS && cd $RESTORE_CWD_ALIAS && printf '%s\\n' $RESTORE_SENTINEL"

echo "[native-smoke] writing restore cwd and scrollback state through the terminal"
run_terminal_command "$RESTORE_COMMAND"
if ! wait_for_store_value_any "activeTabWorkingDir" 80 "$RESTORE_CWD_ALIAS" "$RESTORE_CWD_CANONICAL"; then
  fail_blocker "crash-restore" "terminal command did not move the active pane into the restore cwd"
fi
if ! wait_for_crash_state_contains "$RESTORE_SENTINEL" 80 "$RESTORE_CWD_ALIAS" "$RESTORE_CWD_CANONICAL" >/dev/null; then
  fail_blocker "crash-restore" "crash_state.json did not capture the restore cwd and scrollback sentinel before relaunch"
fi

if [[ "$(store_value "sidebarOpen")" != "true" ]]; then
  if ! click_menu_item "View" "Toggle Sidebar" || ! wait_for_store_value_stable "sidebarOpen" "true" 4 24; then
    fail_blocker "crash-restore" "failed to re-open the sidebar before the restore scenario"
  fi
fi

if [[ "$(store_value "agentPanelOpen")" != "true" ]]; then
  if ! click_menu_item "View" "Toggle Operator Panel" || ! wait_for_store_value_stable "agentPanelOpen" "true" 4 24; then
    fail_blocker "crash-restore" "failed to re-open the operator panel before the restore scenario"
  fi
fi

echo "[native-smoke] relaunching app to prove restore"
BEFORE_RESTORE_STARTED="$(count_matches '"message":"Kartix started"' "$LOG_FILE")"
BEFORE_RESTORE_CREATED="$(count_matches '"message":"pty session created"' "$LOG_FILE")"
BEFORE_RESTORE_DETECTED="$(count_matches '"message":"previous crash state detected"' "$LOG_FILE")"
wait_for_path "$CRASH_STATE_PATH" 40
pkill -9 -x kartix >/dev/null 2>&1 || true
for _ in $(seq 1 20); do
  if ! pgrep -x kartix >/dev/null 2>&1; then
    break
  fi
  sleep 0.5
done
if pgrep -x kartix >/dev/null 2>&1; then
  fail_blocker "crash-restore" "failed to force-stop kartix before restore"
fi
sleep 1
open -n "$APP_BUNDLE"

RESTORE_STARTED="$(wait_for_stable_increase '"message":"Kartix started"' "$LOG_FILE" "$BEFORE_RESTORE_STARTED")"
RESTORE_CREATED="$(wait_for_stable_increase '"message":"pty session created"' "$LOG_FILE" "$BEFORE_RESTORE_CREATED")"
RESTORE_DETECTED="$(wait_for_stable_increase '"message":"previous crash state detected"' "$LOG_FILE" "$BEFORE_RESTORE_DETECTED")"
CURRENT_PID="$(pgrep -nx kartix)"

wait_for_store_value "savedTabsCount" "2" 80
wait_for_store_value "activeTabTitle" "$SPLIT_SETUP_ACTIVE_TITLE" 80
wait_for_store_value "activeTabTerminalCount" "2" 80
wait_for_store_value_any "activeTabWorkingDir" 80 "$RESTORE_CWD_ALIAS" "$RESTORE_CWD_CANONICAL"
if ! wait_for_store_value_stable "sidebarOpen" "true" 4 24; then
  fail_blocker "crash-restore" "restored sidebar state did not settle to open"
fi
if ! wait_for_store_value_stable "agentPanelOpen" "true" 4 24; then
  fail_blocker "crash-restore" "restored operator panel state did not settle to open"
fi
assert_workspace_state_stable "crash-restore" "2" "$SPLIT_SETUP_ACTIVE_TITLE" "$SPLIT_SETUP_TITLES" "2"
if ! wait_for_crash_state_contains "$RESTORE_SENTINEL" 120 "$RESTORE_CWD_ALIAS" "$RESTORE_CWD_CANONICAL" >/dev/null; then
  fail_blocker "crash-restore" "restored crash_state.json did not preserve the cwd and scrollback sentinel after relaunch"
fi

RESTORE_PTY_DELTA="$((RESTORE_CREATED - BEFORE_RESTORE_CREATED))"
if [[ "$RESTORE_PTY_DELTA" != "3" ]]; then
  fail_blocker "crash-restore" "expected restore to recreate 3 PTYs, got $RESTORE_PTY_DELTA"
fi

RESTORE_STARTED_DELTA="$((RESTORE_STARTED - BEFORE_RESTORE_STARTED))"
RESTORE_DETECTION_DELTA="$((RESTORE_DETECTED - BEFORE_RESTORE_DETECTED))"
RESTORE_SAVED_TABS="$(store_value "savedTabsCount")"
RESTORE_ACTIVE_TAB="$(store_value "activeTabTitle")"
RESTORE_ACTIVE_TERMINALS="$(store_value "activeTabTerminalCount")"
RESTORE_ACTIVE_WORKING_DIR="$(store_value "activeTabWorkingDir")"
RESTORE_SIDEBAR="$(store_value "sidebarOpen")"
RESTORE_AGENT_PANEL="$(store_value "agentPanelOpen")"
RESTORE_TITLES="$(store_value "savedTabsTitles")"
wait_for_crash_state_contains "$RESTORE_SENTINEL" 1 "$RESTORE_CWD_ALIAS" "$RESTORE_CWD_CANONICAL" >"$OUT_DIR/13-crash-restore-state.json"

STEP_DIR="$OUT_DIR/13-crash-restore"
capture_step "$STEP_DIR" "Scenario: force-stop Kartix after saving a two-tab workspace with a split pane, changed cwd, and scrollback sentinel, then relaunch and confirm restore rebuilds layout, cwd, and scrollback."
cp "$OUT_DIR/13-crash-restore-state.json" "$STEP_DIR/crash-state-post-restore.json"
write_lines "$STEP_DIR/assertions.txt" \
  "scenario=crash-restore" \
  "started_delta=$RESTORE_STARTED_DELTA" \
  "restore_detection_delta=$RESTORE_DETECTION_DELTA" \
  "restore_pty_delta=$RESTORE_PTY_DELTA" \
  "saved_tabs=$RESTORE_SAVED_TABS" \
  "active_tab=$RESTORE_ACTIVE_TAB" \
  "active_tab_terminal_count=$RESTORE_ACTIVE_TERMINALS" \
  "active_tab_working_dir=$RESTORE_ACTIVE_WORKING_DIR" \
  "sidebarOpen=$RESTORE_SIDEBAR" \
  "agentPanelOpen=$RESTORE_AGENT_PANEL" \
  "titles=$RESTORE_TITLES" \
  "restore_sentinel=$RESTORE_SENTINEL"
CRASH_RESTORE_STATUS="pass"

echo "[native-smoke] shutting down app"
kill_kartix
sleep 1

OVERALL_STATUS="pass"
write_final_summary

echo "[native-smoke] PASS"
echo "[native-smoke] artifacts: $OUT_DIR"
