# Kartix Operator Flow

This document is the product contract for the core Kartix operator experience.

It answers a simple question:

How does a user stay inside Kartix, use natural language, keep the terminal primary, and operate official provider CLIs without bouncing to browser tabs?

## Product Boundary

Kartix is not a generic chat shell.

Kartix is a native terminal workspace with a right-side operator surface that runs official provider CLIs against the active workspace and keeps their output, run state, and history visible beside the terminal.

Current provider path:

- Claude Code CLI
- Codex CLI
- Gemini CLI

This document covers only the single-provider operator surface.

Multi-provider local workflows are defined separately in [docs/WORKFLOW_FLOW.md](/Users/abhilashchadhar/uncloud/taurminal/docs/WORKFLOW_FLOW.md).

Deferred from this flow:

- multi-agent orchestration
- consensus/adjudication across several providers
- OpenFang workflows
- SDK-mode agents

## Primary User Loop

1. Open Kartix into a real PTY-backed terminal session.
2. Keep the terminal as the main work surface.
3. Open the right-side operator panel.
4. Choose a detected provider.
5. Choose a run mode:
   - `review`
   - `edit`
   - `full_auto`
6. Type a natural-language task.
7. Run the provider against the active working directory.
8. Watch provider output stream in the operator panel while the terminal remains usable.
9. Stop the run if needed.
10. Re-open recent runs and inspect transcript history.

## Required UX Rules

- The terminal stays primary. Agent UX assists from the side instead of replacing the shell.
- Provider choice is explicit. Kartix should not flatten Claude, Codex, and Gemini into a fake generic backend.
- The active working directory is visible before execution.
- Run mode is visible before execution.
- Output streaming goes to the operator panel, not through terminal state stores.
- Run history and transcript persistence are durable, not just in-memory.
- A user should be able to switch providers and retry the same task without leaving Kartix.

## First Vertical Slice

The first operator slice must prove these behaviors:

- detect installed providers
- choose provider from the panel
- submit a natural-language task
- execute the provider CLI headlessly
- stream normalized output into the panel
- stop an active run
- persist run metadata and transcript to SQLite
- reload recent runs from history

## Implementation Notes

- PTY hot path remains separate from agent output.
- Agent output should follow the same backend-event -> imperative render pattern used by terminal output.
- SQLite is the source of truth for agent runs and transcript events.
- Audit logs track security-sensitive invocation facts; they are not the canonical transcript store.

## Verification Expectations

A flow is only considered complete when all of the following are true:

- the operator panel can launch a provider run in the native app
- output is visible while the run is active
- stop/cancel works
- the finished run appears in history
- transcript history survives a panel refresh or app restart
- provider-specific failures surface clearly instead of failing silently
