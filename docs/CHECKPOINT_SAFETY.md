# Checkpoint Safety Model

This document expands the checkpoint safety section in [ARCHITECTURE.md](/Users/abhilashchadhar/uncloud/taurminal/docs/ARCHITECTURE.md).

## Core Principle

A checkpoint restore must never silently destroy work. For alpha, Kartix prefers refusing to act over taking a risky restore path.

## Alpha Safety Matrix

| Scenario | Alpha behavior | Verification expectation |
| --- | --- | --- |
| Clean git repo | Create branch + commit. Restore shows diff and requires double confirmation. | Command-level tests for validation and restore gating once implemented. |
| Dirty git repo | Refuse. Require stash or commit first. | Unit tests for dirty-state detection and UI copy review. |
| Non-git directory | Snapshot file hashes. Read-only diff only. No restore. | Filesystem fixture tests once checkpoint feature is wired. |
| Submodules present | Warn and refuse by default. Explicit opt-in required. | Repo-fixture tests for submodule detection. |
| Worktrees present | Warn and refuse by default. | Repo-fixture tests for worktree detection. |
| LFS-tracked files | Warn and refuse. | Repo-fixture tests for LFS detection. |
| Sparse checkout | Warn and refuse. | Repo-fixture tests for sparse-checkout detection. |
| Git hooks that mutate commits | Warn and refuse. | Hook-fixture tests once restore flow exists. |
| Large repo (`.git > 1GB`) | Warn about slowness. Still full-repo checkpoint if otherwise clean. | Non-blocking soak/manual validation. |
| Agent-modified files | Require explicit confirmation and log which agent changed them. | Session metadata + UI confirmation tests in Phase C. |
| Any restore action | Always create pre-restore backup. Always show full diff. Always double-confirm. | End-to-end restore test in a clean repo fixture. |

## Alpha Defaults

- `checkpoints.restore_enabled = false` by default.
- Checkpoint creation is not read-only. The UI must say it creates a `kartix/checkpoint/...` branch in the user repo.
- Restore remains the first feature cut if terminal stability or Claude CLI integration is still noisy.

## Current Repo Status

- Architecture contract: present
- Safety matrix: present
- Session checkpoint implementation: placeholder code only
- Verification status: `planned`, not `green`

The existence of this document does not mean checkpoint restore is implemented. It means the safety contract is explicit before implementation begins.
