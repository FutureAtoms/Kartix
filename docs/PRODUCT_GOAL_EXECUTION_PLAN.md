# Product Goal Execution Plan

This document turns the broad aspiration for Kartix into an executable plan that stays aligned
with the actual architecture.

## Goal

Build a better-than-Warp, open-source, Rust-first, agent-native developer workspace.

That means:

- native terminal correctness and responsiveness
- first-class Claude Code, Codex, and Gemini CLI support
- strong local UX for sessions, tabs, panes, history, and recovery
- provider portability without rewriting the main workflow
- room for later orchestration and richer agent workflows

## Non-Negotiable Architecture Choices

These are the current operating decisions. If any of them changes, update
`docs/ARCHITECTURE.md` and `docs/UPSTREAM_INTEGRATION_STRATEGY.md` first.

- Kartix remains the base layer. Do not make WaveTerm, LibreChat, OpenClaw, OpenFang, or any other upstream the product core.
- Keep the terminal, session model, and workspace shell native and Rust/Tauri-first.
- Use official provider CLIs as external tools instead of embedding third-party product control planes.
- Treat upstream clones under `research/upstreams/` as research mirrors, not vendored runtime dependencies.
- Treat automatic upstream sync as research maintenance only, not as a shipped product capability.
- Do not reuse Opcode source code.
- Keep Claude Code Mux optional and explicitly opt-in.
- Prefer OpenFang over OpenClaw if Kartix later adopts a dedicated orchestration sidecar.

## What To Borrow From Adjacent Projects

### WaveTerm

Borrow:

- workspace composition patterns
- preview/editor/browser surface ideas
- remote-workflow and file-surface interaction ideas

Do not borrow:

- its product base layer
- its session model wholesale
- its Electron/Go architecture

### Opcode / Claudia-Like UX

Borrow:

- session browser patterns
- checkpoint and timeline UX
- background run status presentation

Do not borrow:

- source code
- Claude-only product boundaries

### Claude Code Mux

Borrow:

- optional subscription-backed routing ideas
- routing diagnostics and provider health UI patterns

Ship only as:

- an optional power-user sidecar

### LibreChat

Borrow:

- provider and tool visibility patterns
- artifact/result presentation patterns
- multi-agent UX ideas where they fit a local desktop app

Do not borrow:

- self-hosted web-app control plane
- deployment and multi-user product surface

### OpenClaw

Borrow:

- gateway and skills mental models
- session tree and coordination patterns
- operational health/runbook ideas

Keep as:

- reference-only

### OpenFang

Borrow:

- Rust-native orchestration and workflow ideas
- background execution model
- approval and sidecar patterns

Use as:

- preferred post-alpha orchestration sidecar candidate

### Codex And Gemini Upstreams

Borrow:

- compatibility knowledge
- provider behavior expectations
- integration patterns that help Kartix remain portable

Do not:

- turn their repos into fused product subsystems

## Product Layering

The intended layering is:

1. `base`: Kartix-native Rust/Tauri terminal and workspace shell
2. `provider sidecars`: Claude Code CLI, Codex CLI, Gemini CLI
3. `optional power-user routing`: Claude Code Mux
4. `optional post-alpha orchestration`: OpenFang
5. `reference-only pattern library`: WaveTerm, LibreChat, OpenClaw, Opcode UX study

## Milestones

### M0: Native Core Confidence

Focus:

- terminal correctness
- PTY lifecycle
- tabs, panes, search, resize, paste, persistence, crash recovery
- centralized verification and native smoke coverage

Exit proof:

- `scripts/verify.sh` is green
- native app smoke is green
- `verified-now` claims in `docs/USE_CASES.md` are backed by tests and artifacts

### M1: Strong Single-Agent Workspace

Focus:

- the operator flow in [docs/OPERATOR_FLOW.md](/Users/abhilashchadhar/uncloud/taurminal/docs/OPERATOR_FLOW.md) is real inside Kartix
- the local workflow flow in [docs/WORKFLOW_FLOW.md](/Users/abhilashchadhar/uncloud/taurminal/docs/WORKFLOW_FLOW.md) is smoke-tested in the backend
- high-quality Claude Code in-terminal flow
- Codex and Gemini run through the same operator surface with parity where the architecture allows it
- session history and status UX inspired by Opcode-like patterns
- checkpoint UX remains deferred until the repo-safety contract in [docs/CHECKPOINT_SAFETY.md](/Users/abhilashchadhar/uncloud/taurminal/docs/CHECKPOINT_SAFETY.md) is implemented for real
- provider visibility and selection surfaces

Exit proof:

- the same natural-language task can be run from Kartix through supported providers with clear UX and deterministic verification
- recent operator runs and transcripts persist locally and can be reopened from the UI
- session history/search/export surfaces are expected to meet the same standard: runtime-real, deterministic-proof green, and packaged native proof only when the desktop harness stays stable

### M2: Optional Routing Layer

Focus:

- optional subscription-backed routing through Claude Code Mux
- explicit opt-in settings, health checks, diagnostics, and verification

Guardrails:

- never default
- never become the only supported provider path

### M3: Rich Workspace Surfaces

Focus:

- preview/editor/browser-style surfaces inspired by WaveTerm
- artifact/result surfaces inspired by LibreChat
- canvas-style UI only where it improves the terminal workflow instead of replacing it

Guardrails:

- no uncontrolled UI sprawl
- keep the terminal workflow primary

### M4: Post-Alpha Orchestration

Focus:

- evaluate OpenFang as the first orchestration sidecar
- allow Kartix to dispatch higher-level workflows while remaining the local control UI
- treat OpenClaw patterns as inspiration, not a source dependency

Guardrails:

- keep orchestration behind explicit boundaries
- do not import unrelated assistant/channel/inbox product surfaces

## Upstream Sync Policy

Use upstream sync only as research support.

Rules:

- keep mirrors only under `research/upstreams/`
- record origin URL and SHA in `research/upstreams/upstreams.lock.tsv`
- update mirrors with `scripts/sync-upstreams.sh`
- keep any automatic sync loop scoped to those research mirrors; never describe it as an end-user runtime feature
- promote upstream ideas into Kartix only through:
  - an explicit architecture or plan decision
  - a narrow adapter contract
  - tests and UX verification inside Kartix

## What The Arch-Compliance Skill Must Do

Every full-cycle run should:

- scan the full architecture, not only the active implementation
- identify real gaps in code, tests, docs, central verification, and UX proof
- implement the highest-value in-scope gaps
- add tests for every changed behavior
- add new verification to `scripts/verify.sh` when appropriate
- run user-style feature flows with authoritative assertions
- separate runtime-real status, deterministic verification, packaged native UX proof, and live-provider proof instead of collapsing them into one "green" claim
- produce coverage and gap reports
- update this plan if roadmap truth changed

## Required Devil's-Advocate Questions

Before promoting a major roadmap item, challenge it with at least these questions:

- does this collapse the clean product boundaries defined in the architecture?
- are we borrowing a pattern or importing a whole product?
- does this violate `docs/NON_GOALS.md`?
- is this a real in-scope milestone or just aspiration creep?
- do we have a central verification path for the new behavior?
- can the feature be expressed as a narrow adapter or sidecar instead of a subsystem transplant?

## Success Definition

Kartix is on-plan when:

- the shipped product remains native and Rust-first
- provider portability is real and verified
- upstream ideas are translated into clean-room Kartix implementations
- verification is centralized, repeatable, and artifact-backed
- later-phase orchestration remains deliberate instead of leaking into the base product

## Current Decision Summary

Use this sentence as the default tie-breaker:

Kartix should be a native Rust/Tauri terminal workspace that integrates official coding agents directly, borrows ideas clean-room from adjacent products, keeps routing optional, and adopts OpenFang later as a sidecar if orchestration becomes worth the added complexity.
