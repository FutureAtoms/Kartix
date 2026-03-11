#!/usr/bin/env python3

import argparse
import json
import pathlib
import sqlite3
import sys
import time


def wait_for_agent_run(db_path: str, prompt: str, provider_id: str, attempts: int) -> int:
    connection = sqlite3.connect(db_path)
    connection.row_factory = sqlite3.Row

    for _ in range(attempts):
        row = connection.execute(
            """
            SELECT id, status, COALESCE(exit_code, ''), COALESCE(error, ''), cwd
            FROM agent_runs
            WHERE prompt = ? AND provider_id = ?
            ORDER BY started_at DESC
            LIMIT 1
            """,
            (prompt, provider_id),
        ).fetchone()
        if row is not None and row["status"] != "running":
            print("|".join(str(row[index]) for index in range(len(row))))
            return 0 if row["status"] == "completed" else 1
        time.sleep(0.5)

    return 1


def wait_for_workflow_run(db_path: str, prompt: str, attempts: int) -> int:
    connection = sqlite3.connect(db_path)
    connection.row_factory = sqlite3.Row

    for _ in range(attempts):
        row = connection.execute(
            """
            SELECT id, status, COALESCE(error, ''), cwd
            FROM workflow_runs
            WHERE prompt = ?
            ORDER BY started_at DESC
            LIMIT 1
            """,
            (prompt,),
        ).fetchone()
        if row is not None and row["status"] != "running":
            print("|".join(str(row[index]) for index in range(len(row))))
            return 0 if row["status"] == "completed" else 1
        time.sleep(0.5)

    return 1


def wait_for_crash_state(path_str: str, expected_cwds: list[str], sentinel: str, attempts: int) -> int:
    path = pathlib.Path(path_str)
    normalized_sentinel = sentinel.replace("\r", "").replace("\n", "")

    for _ in range(attempts):
        if path.exists():
            try:
                payload = json.loads(path.read_text())
            except json.JSONDecodeError:
                time.sleep(0.5)
                continue

            working_dirs = payload.get("workingDirs", {})
            scrollback = payload.get("scrollbackBySession", {})
            has_cwd = any(expected_cwd in working_dirs.values() for expected_cwd in expected_cwds)
            matching_sessions = [
                session_id
                for session_id, text in scrollback.items()
                if normalized_sentinel
                in str(text).replace("\r", "").replace("\n", "")
            ]
            if has_cwd and matching_sessions:
                print(
                    json.dumps(
                        {
                            "matchingSessions": matching_sessions,
                            "workingDirCount": len(working_dirs),
                        }
                    )
                )
                return 0
        time.sleep(0.5)

    return 1


def wait_for_command_history(db_path: str, substring: str, attempts: int) -> int:
    connection = sqlite3.connect(db_path)
    connection.row_factory = sqlite3.Row

    for _ in range(attempts):
        row = connection.execute(
            """
            SELECT session_id, command, COALESCE(exit_code, ''), working_dir
            FROM command_history
            WHERE command LIKE ?
            ORDER BY started_at DESC
            LIMIT 1
            """,
            (f"%{substring}%",),
        ).fetchone()
        if row is not None:
            print("|".join(str(row[index]) for index in range(len(row))))
            return 0
        time.sleep(0.5)

    return 1


def main() -> int:
    parser = argparse.ArgumentParser()
    subparsers = parser.add_subparsers(dest="command", required=True)

    agent_parser = subparsers.add_parser("agent-run")
    agent_parser.add_argument("--db", required=True)
    agent_parser.add_argument("--prompt", required=True)
    agent_parser.add_argument("--provider-id", required=True)
    agent_parser.add_argument("--attempts", type=int, default=120)

    workflow_parser = subparsers.add_parser("workflow-run")
    workflow_parser.add_argument("--db", required=True)
    workflow_parser.add_argument("--prompt", required=True)
    workflow_parser.add_argument("--attempts", type=int, default=160)

    crash_parser = subparsers.add_parser("crash-state")
    crash_parser.add_argument("--path", required=True)
    crash_parser.add_argument("--cwd", dest="cwds", action="append", required=True)
    crash_parser.add_argument("--sentinel", required=True)
    crash_parser.add_argument("--attempts", type=int, default=40)

    history_parser = subparsers.add_parser("command-history")
    history_parser.add_argument("--db", required=True)
    history_parser.add_argument("--substring", required=True)
    history_parser.add_argument("--attempts", type=int, default=80)

    args = parser.parse_args()

    if args.command == "agent-run":
        return wait_for_agent_run(args.db, args.prompt, args.provider_id, args.attempts)
    if args.command == "workflow-run":
        return wait_for_workflow_run(args.db, args.prompt, args.attempts)
    if args.command == "crash-state":
        return wait_for_crash_state(args.path, args.cwds, args.sentinel, args.attempts)
    if args.command == "command-history":
        return wait_for_command_history(args.db, args.substring, args.attempts)

    return 1


if __name__ == "__main__":
    sys.exit(main())
