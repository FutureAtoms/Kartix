# Kartix Product Goal Plan

This document translates the broad product ambition into an executable plan that stays consistent with the current Kartix architecture and upstream strategy.

## Goal

Build a Rust-first, agent-native terminal workspace that can credibly outperform Warp on openness, provider portability, safety, and multi-agent execution, without turning Kartix into a pile of upstream-synced applications.

## Product Boundary

Kartix should not become a source-fused combination of WaveTerm, LibreChat, OpenClaw, Opcode, Claude Code Mux, OpenFang, Codex, and Gemini CLI.

The shipped product boundary is:

- native Kartix Rust/Tauri terminal and workspace core
- external provider sidecars for Claude Code, Codex, and Gemini CLI
- optional expert routing through Claude Code Mux
- optional post-alpha orchestration through OpenFang
- research-only upstream sync and comparison under `research/upstreams/`

Reference-only inputs:

- WaveTerm for workspace composition and preview patterns
- LibreChat for provider, agent, and tool visibility patterns
- OpenClaw for orchestration and skills patterns
- Claude Canvas and similar browser surfaces for future UI ideas

Excluded from code reuse:

- Opcode source code
- any AGPL runtime source
- vendored full upstream applications

## Non-Negotiable Rules

1. Keep the base layer Kartix-native and Rust-first.
2. Treat upstream clones as research mirrors only.
3. Promote upstream ideas only through clean-room implementation, narrow adapters, and explicit verification.
4. Do not let post-alpha orchestration work derail terminal correctness, provider portability, or safety basics.
5. Require central verification and user-style proof for every major capability claim.

## Capability Ladder

### 1. Native terminal and workspace core

Own directly:

- PTY-backed terminal correctness
- tabs, splits, resize correctness
- shell integration
- search and scrollback correctness
- preview and workspace surfaces

Proof:

- native smoke and UX gauntlet in the packaged app

### 2. Provider compatibility layer

Own directly:

- detect installed Claude Code, Codex, and Gemini CLI
- explicit path overrides
- version gating
- auth-state probing
- capability registry and provider guides

Proof:

- configure and use each provider from the app without manual shell setup

### 3. In-terminal coding-agent workflows

Own directly:

- prompt surface
- terminal-context plumbing
- streaming output
- repo-aware execution
- command explanation and suggestion flow

Proof:

- complete a real repository task through the Kartix app

### 4. Safety and memory

Own directly:

- session history
- export
- crash recovery and restore safety guards
- audit trail

Later, behind an explicit safety gate:

- checkpoint creation, inspection, and restore

Proof now:

- recover work in-app, reopen persisted history, and prove the restore path stays honest

Later proof:

- checkpoint, inspect, refuse unsafe restore, and recover work in-app

### 5. Multi-agent orchestration

Own directly inside Kartix before sidecars:

- sequential baton workflows across registered providers
- read-only fan-out to multiple providers
- isolated transcripts or worktrees
- deterministic adjudication by tests, linters, or diffs
- background execution visibility

Proof:

- one task runs across multiple registered providers and Kartix persists the stage history
- later adjudication explains why one result won

### 6. Optional expert routing layer

Integrate optionally:

- Claude Code Mux
- subscription-backed routing
- failover and task-type routing

Proof:

- route a Claude-shaped request and show the chosen backend and fallback path

### 7. Optional orchestration daemon

Integrate post-alpha:

- OpenFang workflows
- A2A or MCP-backed dispatch
- background orchestration status

Proof:

- dispatch a task to OpenFang from Kartix, stream status, and persist the result locally

## Upstream Strategy

Follow `docs/UPSTREAM_INTEGRATION_STRATEGY.md`.

Practical implications:

- do not make WaveTerm the base
- do not absorb LibreChat as a subsystem
- do not replicate OpenClaw's full gateway and channel model
- keep Claude Code Mux optional
- prefer OpenFang over a broad JS gateway when post-alpha orchestration becomes necessary
- keep upstream sync under `research/upstreams/` and a lock file, not in shipped runtime code

## Review model

Use multiple review lanes whenever this plan is applied to real implementation work.

Minimum lanes:

1. `architecture/parser lane`
   Walk the architecture and product-goal docs completely and extract obligations.

2. `implementation lane`
   Compare the repo to those obligations, implement the in-scope gaps, and wire the result into the shipped app.

3. `verification lane`
   Add tests, central verification coverage, and end-to-end feature proof.

4. `devil's advocate lane`
   Challenge scope drift, bad upstream assumptions, licensing mistakes, hidden control-plane complexity, and roadmap inflation.

5. `upstream/licensing lane`
   Confirm the chosen path still respects the research-mirror policy and permissive-license boundary.

## Proof Standard

Every major capability claim must have all three:

1. user action path
2. authoritative assertion
3. saved evidence

The minimum verification ladder is:

- block-level tests
- integration tests
- central verification path
- user-style end-to-end UX proof

Claims that cannot be proven should be downgraded rather than hand-waved.

## Role of the Arch-Compliance Skill

The `arch-compliance` skill is the enforcement loop for this plan.

Each full-cycle run should:

- scan architecture and current implementation
- identify gaps against both the current architecture and this product goal
- implement in-scope fixes
- add tests and central verification
- run user-style proof flows
- distinguish runtime-real status, deterministic proof, packaged native UX proof, and live-provider proof
- report remaining deltas for future phases

This keeps Kartix honest about what is real now, what is implemented-surface, and what remains roadmap work.

## Immediate Program Priority

Prioritize in this order:

1. native terminal and workspace correctness
2. provider compatibility and settings truth
3. single-agent coding workflows
4. safety, memory, and recovery/history proof; checkpoint restore only after the safety contract is implemented for real
5. multi-agent adjudication inside Kartix
6. optional expert routing
7. optional OpenFang orchestration

If a later step threatens the stability of an earlier one, stabilize the earlier layer first.
