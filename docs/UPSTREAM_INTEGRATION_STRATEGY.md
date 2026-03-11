# Upstream Integration Strategy

This document answers a specific product question:

How should Kartix use adjacent open-source projects without turning into an incoherent pile of synced applications?

It is based on:

- local upstream mirrors under `research/upstreams/`
- current upstream README/license/manifests as of `2026-03-09`
- peer review from architecture, product-capability, and devil's-advocate agents

## Executive Decision

Kartix should **not** use any of the cloned upstream products as its base layer.

The correct layering is:

- `base`: Kartix-native Rust/Tauri terminal core
- `provider sidecars`: official CLIs such as Claude Code, Codex, and Gemini CLI
- `optional power-user sidecars`: Claude Code Mux, then OpenFang post-alpha
- `reference-only products`: WaveTerm, LibreChat, OpenClaw
- `do not integrate`: Opcode source code

The user request to "clone everything, upstream-sync it all, and build one larger product out of it" is **not** the right strategy. These are overlapping products with different control planes, auth models, session models, update cadences, and trust boundaries.

## Evidence Base

The following local mirrors were cloned for this analysis:

| Project | Origin | Local SHA |
| --- | --- | --- |
| `waveterm` | `https://github.com/wavetermdev/waveterm.git` | `e6e559c1` |
| `opcode` | `https://github.com/getAsterisk/opcode.git` | `70c16d8` |
| `LibreChat` | `https://github.com/danny-avila/LibreChat.git` | `cfbe812d6` |
| `codex` | `https://github.com/openai/codex.git` | `831ee51c8` |
| `gemini-cli` | `https://github.com/google-gemini/gemini-cli.git` | `ab64b15d5` |
| `claude-code-mux` | `https://github.com/9j/claude-code-mux.git` | `f3f5fd7` |
| `openclaw` | `https://github.com/openclaw/openclaw.git` | `8e3f3bc3c` |
| `openfang` | `https://github.com/RightNow-AI/openfang.git` | `3e06979` |

Peer-review consensus:

- `Kuhn`: none of these should be the base; OpenFang is the only large framework that fits a post-alpha sidecar story cleanly
- `Nash`: cloning and upstream-syncing all of them would import six products' churn and multiple incompatible control planes
- `Zeno`: the first capabilities that matter are terminal correctness, repo-aware agent execution, provider portability, and safety

## Project-by-Project Capability Map

### WaveTerm

**License:** Apache-2.0  
**Stack:** Electron + Go + TypeScript

**Upstream capabilities**

- AI-integrated terminal
- durable SSH sessions with automatic reconnection
- drag/drop block workspace
- built-in remote editor
- inline file previews for markdown, images, video, PDFs, CSVs, directories
- browser blocks
- AI chat widget with multiple model providers
- `wsh` CLI for workspace/file operations
- local secret storage

**What this proves**

- there is real demand for a terminal that combines SSH, previews, editors, browser surfaces, and AI in one workspace
- workspace composition and remote file workflows are worth shipping

**Kartix recommendation**

- `reference-only`

**Why not the base**

- wrong architecture for Kartix's thesis: Electron + Go + TypeScript instead of Rust/Tauri
- already a full product with its own terminal/session/workspace model
- "use WaveTerm as base and improve it" would collapse Kartix's architecture discipline

**What Kartix should borrow**

- workspace composition ideas
- preview/editor surface patterns
- CLI-assisted workspace actions similar to `wsh`

### Opcode

**License:** AGPL-3.0  
**Stack:** Tauri 2 + Rust + frontend UI

**Upstream capabilities**

- visual browser for Claude Code projects and sessions
- custom agents and agent library
- background agent execution
- execution history
- usage analytics dashboard
- MCP server management
- timeline and checkpoints
- CLAUDE.md management

**What this proves**

- there is strong UX value in session history, checkpoints, and a GUI around Claude Code

**Kartix recommendation**

- `do not integrate`
- `study behavior only`

**Why**

- AGPL is a hard stop for source reuse inside a permissively licensed desktop product
- tight coupling to Claude Code makes it a reference for UX, not a reusable subsystem

**What Kartix should borrow**

- timeline/checkpoint UX patterns
- session browser ideas
- background-run status indicators

### Claude Code Mux

**License:** MIT  
**Stack:** Rust proxy + admin UI

**Upstream capabilities**

- Anthropic-compatible proxy for Claude Code
- intelligent model routing by task type
- provider failover
- full SSE streaming
- OAuth-based subscription access for Claude Pro/Max, ChatGPT Plus/Pro, and Google AI Pro/Ultra
- admin UI for providers/models/routing/tests
- multi-agent model switching hints

**What this proves**

- there is power-user demand for routing Claude-shaped traffic across multiple providers
- subscription-backed routing is technically possible through a third-party proxy

**Kartix recommendation**

- `optional power-user sidecar`
- `never default`

**Why**

- it is a separate proxy/control plane
- it should not become Kartix's default provider architecture
- if used at all, it belongs behind an explicit opt-in setting and clear support boundary

**What Kartix should borrow**

- routing UI ideas
- live provider test surface ideas
- model failover configuration patterns

### LibreChat

**License:** MIT  
**Stack:** self-hosted multi-user web app

**Upstream capabilities**

- multi-provider AI chat
- custom agents
- MCP support
- code interpreter
- web search
- artifacts / generative UI
- multimodal files
- conversation branching/forking/search
- multi-user auth and deployment surfaces

**What this proves**

- agents + tools + artifacts + search can coexist coherently in a mature UI
- provider breadth and MCP tooling need good visibility and discoverability

**Kartix recommendation**

- `reference-only`

**Why not integrate**

- wrong product boundary: chat platform, not terminal core
- multi-user and deployment concerns do not belong inside Kartix's local desktop terminal

**What Kartix should borrow**

- provider/agent selection UX
- MCP/tool visibility patterns
- artifact/result presentation patterns

### OpenClaw

**License:** MIT  
**Stack:** TypeScript/Node gateway and companion surfaces

**Upstream capabilities**

- local-first personal assistant with a gateway control plane
- multi-channel inbox across messaging platforms
- live canvas
- browser control
- cron/webhook automation
- skills platform
- multi-agent routing and broadcast groups
- sessions/subagents
- model/provider routing
- docs show CLI backend integration for `claude`, `codex`, and Gemini-related providers

**What this proves**

- a gateway can coordinate multiple agents, tools, and channels under one control plane
- session trees, broadcast groups, and skills are useful multi-agent patterns

**Kartix recommendation**

- `reference-only`

**Why not the chosen orchestrator**

- wrong product boundary: personal assistant/gateway across messaging channels, not a terminal workspace
- huge surface area unrelated to Kartix's initial thesis
- it can operate Claude/Codex-style backends, but it is much broader than what Kartix needs

**What Kartix should borrow**

- multi-agent routing patterns
- skill discovery/install patterns
- gateway health/doctor/runbook patterns

### OpenFang

**License:** Apache-2.0 OR MIT  
**Stack:** Rust, single-binary agent OS, multi-crate workspace

**Upstream capabilities**

- autonomous scheduled agents ("Hands")
- workflows, scheduler, triggers, background execution
- browser automation hand
- REST/WS/SSE API
- OpenAI-compatible API
- MCP client and server
- A2A client and server
- SQLite + vector memory
- approval gates and security systems
- CLI + TUI/dashboard
- channel adapters and extension system

**What this proves**

- a Rust-native orchestration/control plane can be compact, capability-rich, and automatable
- post-alpha orchestration can stay in a Rust ecosystem without importing a JS gateway as the main control plane

**Kartix recommendation**

- `best post-alpha orchestration sidecar candidate`

**Why not the base**

- it is still its own operating system/product, not a terminal-first workspace
- Kartix should consume it over API/sidecar boundaries, not fuse codebases

**What Kartix should borrow**

- A2A + MCP layering
- approval-gated automation patterns
- background workflows and scheduler ideas
- Rust-first orchestration patterns

### Codex

**License:** Apache-2.0  
**Stack:** official CLI plus large Rust workspace; official TypeScript SDK also exists

**Upstream capabilities**

- local coding agent CLI
- ChatGPT plan sign-in or API-key use
- packaged binaries plus npm install
- app / app-server surfaces
- approvals and sandbox docs
- MCP client/server-related components in workspace
- hooks, skills, AGENTS.md behavior
- TypeScript SDK

**What this proves**

- an official local coding agent can be integrated as a first-class external tool
- subscription-backed usage through official login flows is the right contract

**Kartix recommendation**

- `official external sidecar`
- later `official SDK surface`

**Why not vendored**

- it is an official fast-moving client/toolchain
- Kartix should adapt to it, not become responsible for its packaging/auth internals

**What Kartix should borrow**

- official CLI integration
- app-server patterns if useful later
- skills/AGENTS.md affordance ideas

### Gemini CLI

**License:** Apache-2.0  
**Stack:** official terminal-first agent CLI

**Upstream capabilities**

- terminal-first Gemini agent
- free OAuth flow with Google login and API-key modes
- built-in tools: shell, file ops, web fetch/search
- MCP support
- non-interactive scripting
- `stream-json` structured streaming
- checkpointing/session resume
- `GEMINI.md` project context
- hooks
- custom and remote subagents
- sandboxing modes

**What this proves**

- a provider can expose rich tool use, checkpoints, hooks, and subagents directly in a CLI
- remote-subagent and stream-json patterns are worth planning for in Kartix

**Kartix recommendation**

- `official external sidecar`

**Why not vendored**

- same reason as Codex: fast-moving official provider tool
- Kartix should detect, adapt, supervise, and verify it instead of internalizing it

**What Kartix should borrow**

- `stream-json` style structured event handling
- hook model ideas
- checkpoint/subagent UI affordances

## Uncloned or Non-Reusable Surfaces

### Claude Code CLI / Agent SDK

Claude Code is central to the Kartix product story, but it is not one of the cloned open-source repos in this analysis.

Kartix should treat it as:

- `alpha`: external official CLI
- `post-alpha`: optional official Agent SDK bridge

### Claude Canvas

There is no open-source codebase here to adopt as a product dependency.

Kartix should treat Canvas-like ideas as:

- `reference-only`
- optional inspiration for later browser/canvas surfaces

WaveTerm browser blocks and OpenClaw Canvas are sufficient public references for this UI direction.

## Recommended Kartix Capability List

These are the capabilities Kartix should actually own as a product.

### 1. Native terminal and workspace core

- PTY-backed terminal
- tabs, splits, resize correctness
- shell integration
- SSH via system `ssh`
- search and scrollback correctness
- preview surfaces

Primary reference: WaveTerm  
Proof: daily-driver terminal gauntlet in the native app

### 2. Provider compatibility layer

- detect installed Claude Code, Codex, Gemini CLI
- explicit path override
- version gating
- auth-state probing with `authenticated / unauthenticated / unknown`
- provider guide and capability registry

Primary references: official CLIs, LibreChat provider visibility patterns  
Proof: configure and use each provider from the app without shelling out manually

### 3. In-terminal coding agent workflows

- single-agent prompt surface
- terminal-context plumbing
- streaming output
- command suggestions
- error explanation
- repo-aware execution

Primary references: official CLIs, Opcode UX patterns  
Proof: user completes a real repo task through the app

### 4. Safety and memory

- session history
- export
- git-aware checkpoints
- diff-before-restore
- audit trail

Primary references: Opcode session/timeline/checkpoint UX  
Proof: user can checkpoint, inspect, refuse unsafe restores, and recover work

### 5. Multi-agent orchestration

- fan-out to 2-3 providers or sidecars
- isolated transcripts/worktrees
- adjudication by tests/linters/diffs
- background execution

Primary references: OpenFang, OpenClaw patterns, LibreChat sequencing ideas  
Proof: one task runs across multiple agents, then Kartix shows why one result won

### 6. Optional expert routing layer

- optional `claude-code-mux` sidecar
- subscription-backed power-user routing
- failover and task-type routing

Primary reference: Claude Code Mux  
Proof: route a Claude-shaped request through the configured sidecar and show the chosen backend

### 7. Optional orchestration daemon

- optional OpenFang sidecar
- workflows, A2A, MCP, background tasks

Primary reference: OpenFang  
Proof: Kartix dispatches a task to OpenFang over API, streams status, and records the result locally

## Autonomy Envelope

Kartix should be able to operate **its own product surface autonomously**.

That means:

- it can detect providers
- run providers
- supervise providers
- pass context into providers
- persist agent results and history
- fan out to multiple providers
- adjudicate results with deterministic checks
- optionally delegate to a sidecar orchestrator

It does **not** mean:

- Kartix must replicate every OpenClaw messaging channel
- Kartix must ship every OpenFang Hand
- Kartix must absorb LibreChat as an internal subsystem
- Kartix must sync and re-ship full upstream products

The correct autonomy claim is:

> Kartix can autonomously operate the terminal, provider adapters, safety layer, and post-alpha orchestration surfaces **inside the Kartix app boundary**.

That is the honest and achievable version of "operate everything autonomously."

## Proof-by-App Scenarios

Every major Kartix claim should have an in-app proof scenario.

| Capability claim | In-app proof | Expected evidence |
| --- | --- | --- |
| Native terminal works | Launch Kartix, run `git status`, `rg`, `tail -f`, `less`, large paste, resize storm | native smoke artifact + PTY transport tests |
| Provider detection works | Open Settings, detect `claude`, `codex`, `gemini`, then override one path manually | UI screenshot + structured detection log |
| Claude Code works | Ask Claude Code to explain a failing command and suggest a fix | streamed output transcript + repo diff / command result |
| Codex works | Run the same repo task via Codex | provider transcript + deterministic result |
| Gemini works | Run the same repo task via Gemini CLI or `stream-json` mode | structured event log + transcript |
| Provider portability works | Switch the same task across Claude, Codex, and Gemini without changing the main app workflow | side-by-side transcript comparison |
| Checkpoints are safe | Create checkpoint in a clean repo, show diff, restore behind flag, refuse dirty repo | checkpoint log + refusal evidence for unsafe repo state |
| Multi-agent fan-out works | Dispatch one task to 2-3 providers, isolate outputs, run tests, choose winner | adjudication report + test artifacts |
| Mux routing works | Enable `claude-code-mux`, route a request, show selected provider/model and fallback path | routing log + sidecar health panel |
| OpenFang sidecar works | Connect OpenFang, dispatch workflow/A2A/MCP-backed task, stream status into Kartix | sidecar transcript + returned job summary |

These proofs should live in the app, not only in shell scripts or README claims.

## Upstream Sync Policy

Kartix does track upstreams, but only as **research mirrors**, not as product source dependencies.

Rules:

1. Clone upstreams only under `research/upstreams/`.
2. Never vendor full upstream product repos into the Kartix runtime source tree.
3. Record origin URL + current SHA in `research/upstreams/upstreams.lock.tsv`.
4. Update mirrors with `scripts/sync-upstreams.sh`.
5. Promote an upstream feature into Kartix only through:
   - a narrow adapter contract
   - a design decision in docs
   - a verification scenario in the app
6. `Opcode` remains excluded from code reuse regardless of sync status.

This is the difference between:

- `research sync`: acceptable
- `source fusion`: rejected

## Recommended Final Architecture Choice

If the product goal is "better than Warp, open-source, Rust-first, agent-native", the best strategy is:

- keep Kartix's terminal/session/workspace core native and Rust-first
- integrate official coding agents as external tools
- borrow UI and workflow ideas clean-room from adjacent products
- add OpenFang later as the preferred post-alpha orchestration sidecar
- keep Claude Code Mux optional for expert users
- do not make WaveTerm the base
- do not integrate Opcode source
- do not upstream-sync whole applications into the shipped product

## Sources Used

Primary local sources:

- `research/upstreams/waveterm/README.md`
- `research/upstreams/opcode/README.md`
- `research/upstreams/opcode/LICENSE`
- `research/upstreams/LibreChat/README.md`
- `research/upstreams/LibreChat/LICENSE`
- `research/upstreams/openclaw/README.md`
- `research/upstreams/openfang/README.md`
- `research/upstreams/openfang/Cargo.toml`
- `research/upstreams/codex/README.md`
- `research/upstreams/codex/codex-rs/Cargo.toml`
- `research/upstreams/gemini-cli/README.md`
- `research/upstreams/claude-code-mux/README.md`

Peer-review inputs:

- architecture review: `Kuhn`
- capability review: `Zeno`
- devil's-advocate review: `Nash`
