#!/usr/bin/env bash
set -euo pipefail

usage() {
  cat <<'EOF'
Usage:
  sqlite-assert.sh DB_PATH SQL [--equals VALUE | --contains VALUE | --min N | --max N]
EOF
}

if [[ $# -lt 2 ]]; then
  usage >&2
  exit 1
fi

db_path="$1"
sql="$2"
shift 2

mode=""
expected=""

while (($#)); do
  case "$1" in
    --equals|--contains|--min|--max)
      mode="${1#--}"
      expected="${2:-}"
      shift 2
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

if ! command -v sqlite3 >/dev/null 2>&1; then
  echo "sqlite3 is required" >&2
  exit 1
fi

if [[ ! -f "$db_path" ]]; then
  echo "Database file not found: $db_path" >&2
  exit 1
fi

result="$(sqlite3 -readonly -batch -noheader "$db_path" "$sql")"
if [[ -z "$result" ]]; then
  row_count=0
  first_line=""
else
  row_count="$(printf '%s\n' "$result" | wc -l | tr -d ' ')"
  first_line="$(printf '%s\n' "$result" | head -n 1)"
fi

case "$mode" in
  "")
    printf '%s\n' "$result"
    ;;
  equals)
    (( row_count == 1 )) || {
      echo "Expected exactly 1 row for --equals, got $row_count" >&2
      exit 1
    }
    [[ "$first_line" == "$expected" ]]
    ;;
  contains)
    [[ "$result" == *"$expected"* ]]
    ;;
  min)
    (( row_count == 1 )) || {
      echo "Expected exactly 1 row for --min, got $row_count" >&2
      exit 1
    }
    [[ "$first_line" =~ ^-?[0-9]+$ ]] || {
      echo "Query result is not numeric: $first_line" >&2
      exit 1
    }
    (( first_line >= expected ))
    ;;
  max)
    (( row_count == 1 )) || {
      echo "Expected exactly 1 row for --max, got $row_count" >&2
      exit 1
    }
    [[ "$first_line" =~ ^-?[0-9]+$ ]] || {
      echo "Query result is not numeric: $first_line" >&2
      exit 1
    }
    (( first_line <= expected ))
    ;;
  *)
    echo "Unsupported mode: $mode" >&2
    exit 1
    ;;
esac

printf '%s\n' "$result"
