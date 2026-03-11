# Non-Goals by Phase

This document is the explicit non-goal companion to [ARCHITECTURE.md](/Users/abhilashchadhar/uncloud/taurminal/docs/ARCHITECTURE.md).

## macOS Alpha Non-Goals

These are out of scope for the first public macOS alpha:

- Linux parity. Linux is Phase F.
- Windows parity. Windows is Phase G and remains experimental first.
- Browser or embedded web blocks.
- Workflow templates and parameterized command systems.
- Arbitrary workflow DAG builders or consensus engines.
- OpenFang integration.
- Parallel multi-writer editing against one checkout.
- Native SSH via `russh`.
- Claude Code Mux as the default routing path.
- Full widget framework or plugin system.
- Warp-style block-grouped command output.
- Performance parity with Warp's native renderer.
- SDK mode for provider integrations.
- Subscription proxying or billing-layer routing.

## Scope Guards

- Alpha requires the CLI path to be boring before any SDK work starts.
- Single-agent natural-language control of the official provider CLIs is in scope for the core product loop.
- Local workflow orchestration across registered CLI providers is in scope when it stays stage-based, deterministic, and Rust-controlled.
- Parallel workflow stages are read-only until worktree isolation exists.
- Post-alpha orchestration does not back-propagate scope into A1, A2, A3, or Phase B.
- Repo artifacts may represent future phases, but future-phase representation is not the same as implementation completion.

## Promotion Rules

- An item leaves this document only when its implementation path exists and its verification row is green.
- If a feature is represented in docs but not implemented, it stays a non-goal for the active release phase.
