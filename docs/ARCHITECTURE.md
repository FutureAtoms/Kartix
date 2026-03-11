# Kartix: Rust-First Open-Source Terminal with Agent Integration (CLI + SDK)

## Context

**Problem:** No open-source terminal combines native performance with first-class AI coding-agent integration. Warp does this well but is closed-source, requires mandatory login, and locks users into vendor subscriptions.

**Goal:** Build the best open-source Rust desktop terminal with first-class coding-agent integration.

**Approach:** Rust-first with Tauri 2.0 + xterm.js. Design for cross-platform portability from day 1. Ship macOS alpha first, then Linux beta, then Windows experimental preview. Ship the single-agent operator loop first, then a narrow local workflow engine for registered providers, then layer richer routing and external orchestration only after the core is solid.

**Launch thesis:** "Best open-source Rust desktop terminal with first-class coding-agent integration."

**Team model:** 1-2 developers + AI coding agents (Claude Code, Codex, Gemini CLI) as development tools.

**Platform rollout:** macOS alpha -> Linux beta -> Windows experimental preview.

---

## Non-Goals (Alpha Scope -- macOS)

These are explicitly out of scope for the macOS alpha.

- Linux/Windows parity. Linux beta is Phase F. Windows experimental preview is Phase G.
- Browser/web view blocks. Phase E4+.
- Workflow templates / parameterized commands. Phase E4+.
- External orchestration daemons, consensus engines, and arbitrary user-defined DAGs. Phase E.
- OpenFang integration. Phase E.
- Parallel multi-writer agent editing in one checkout.
- Native SSH via `russh`. System `ssh` via PTY is sufficient for alpha.
- Claude Code Mux as default routing. Optional post-alpha.
- Full widget framework / plugin system. Only if 3+ surfaces justify it.
- Block-based terminal output (Warp-style command grouping). Post-alpha.
- Performance parity with Warp's native GPU renderer. Not a goal at any phase.

---

## Architecture

```text
+-------------------------------------------------------------+
| FRONTEND (Tauri 2.0 WebView -- React + TypeScript + Tailwind)|
|  - xterm.js (+ WebGL addon) for terminal emulation          |
|  - Terminal pane, Agent panel, Session history surface      |
|  - Full widget framework deferred until 3+ surfaces justify |
|    shared lifecycle/control logic                           |
+-------------------------------------------------------------+
| KARTIX CORE (Rust -- Tauri backend)                         |
|  Platform abstraction layer (day 1, all traits):            |
|  - PtyBackend: Unix PTY (macOS/Linux), ConPTY (Windows)     |
|  - ShellAdapter: zsh/bash/fish (Unix), pwsh (Windows)       |
|  - SecretStore: Keychain/libsecret/CredentialManager        |
|  - SidecarDetector: explicit path -> bootstrap snapshot ->  |
|    repaired PATH -> scan                                    |
|  - PathEnv: separators, quoting, home/temp dirs, eol        |
|                                                             |
|  Core services:                                             |
|  - PTY transport: chunked IPC, backpressure, resize         |
|    coalescing, paste handling, transcript/load tests        |
|  - Sidecar supervisor (lifecycle, health, restart)          |
|  - Secrets: OS keychain for app-owned secrets + BYOK        |
|  - Config model + migration                                 |
|  - SQLite persistence (sqlx)                                |
|  - Logging + crash recovery + redacted audit log            |
|  - SSH (system ssh via PTY initially)                       |
+-------------------------------------------------------------+
| AGENT INTEGRATION (two tiers -- CLI sidecars + SDK)         |
|                                                             |
|  Tier 1: CLI Sidecars (BYO -- user installs, we detect)     |
|  - Claude Code CLI / Codex CLI / Gemini CLI                 |
|  - OpenFang daemon (optional, post-alpha)                   |
|  - Claude Code Mux (optional, power-user only)              |
|                                                             |
|  Tier 2: Programmatic SDKs (BYOK API key, post-alpha)       |
|  Agent-level SDKs:                                          |
|  - Claude Agent SDK (TypeScript bridge)                     |
|  - Codex TypeScript SDK                                     |
|  Model/API-level SDKs:                                      |
|  - Google AI SDK / Vertex AI                                |
+-------------------------------------------------------------+
```

### Key Architectural Principles

1. **BYO CLI sidecar model.** Users install CLI agents themselves. Kartix performs a first-launch install bootstrap, then resolves CLIs via: explicit path override in Settings -> saved bootstrap snapshot -> login-shell PATH repair -> known-location scan. If auto-detection fails, the supported answer is: set the exact binary path in Settings.
2. **Delegated auth vs app-owned secrets.** CLI agents own their own login state. Kartix detects auth status and surfaces it in the UI. Kartix stores only app-owned secrets and optional BYOK API keys.
3. **Runtime foundation before features.** Sidecar supervision, keychain, logging, config, health checks, crash recovery, and permission design come first.
4. **macOS alpha -> Linux beta -> Windows preview.** Platform abstraction traits exist from day 1. CI builds all 3 platforms from week 1.
5. **Tauri is multi-process by design.** Core process + WebView process(es) + sidecars. Kartix optimizes for low memory and fast startup, not a fixed process count.
6. **Permissive runtime and shipped source.** MIT repo, no AGPL runtime dependencies, no vendored AGPL product source. AGPL research mirrors may exist under `research/upstreams/` only and must stay out of the runtime path.
7. **Performance is a goal, not a guarantee.** Tauri + xterm.js WebGL narrows the gap vs Warp but does not remove the WebView ceiling. The target is "fast enough for daily use," not "Warp parity."
8. **Terminal data plane is not generic IPC.** The xterm.js <-> Rust PTY bridge requires chunked transfer, backpressure, resize coalescing, paste handling, and load tests from Phase A1.
9. **Provider capability registry, not hardcoded vendor knowledge.** Kartix models integration surfaces generically via a manifest-driven registry. Each integration surface carries a `last_verified` date. Individual capabilities carry `level`, `how_to_use`, `limits`, and `source_url`.
10. **Two-tier agent integration.** Tier 1 CLI is the required alpha path. Tier 2 SDK is post-alpha only. CLI must be boring before SDK work starts.
11. **Single-agent operator loop before broad orchestration.** Natural-language control of one installed provider from inside Kartix is part of the core product loop. Narrow local workflows may build on that path, but broad routing, consensus, and OpenFang stay deferred until the operator loop is solid.
12. **Config single source of truth.** KartixConfig (Rust TOML) owns all settings. Frontend hydrates from Rust via `get_general_config` / `save_general_config` IPC. Zustand holds transient runtime state only, not persisted to localStorage for config-owned values.
13. **Decorated overlay titlebar.** macOS uses `titleBarStyle: "overlay"` with native traffic lights. Controlled by `appearance.window_decorations` config. Restart-required to toggle.
14. **Structured IPC errors.** All Tauri commands return `CommandError` with code, message, severity, and retry_hint. Frontend error handling is category-aware (fatal vs recoverable vs info).
15. **Lazy-init state.** AppState uses `OnceCell` for DB pool and shell resolution. DB-dependent commands return `db_initializing` structured error during startup window. PTY and config commands are unaffected.
16. **Theme system.** Supports dark/light/system. CSS custom properties define two palettes (Catppuccin Mocha dark, Catppuccin Latte light). xterm theme is dynamically switched.

### Settings Architecture

KartixConfig (Rust, TOML file) is the single source of truth for all settings:
- **Config flow:** `kartix.toml` → Rust IPC → Frontend Zustand (transient) → UI
- **General settings** (terminal, appearance): `get_general_config` / `save_general_config`
- **Agent settings** (CLI paths, providers, approval mode): `get_agent_settings` / `save_agent_settings`
- Frontend no longer persists theme, fontSize, or fontFamily to localStorage. These values are hydrated from Rust on launch.

### Operator Loop

The source-of-truth flow is [docs/OPERATOR_FLOW.md](/Users/abhilashchadhar/uncloud/taurminal/docs/OPERATOR_FLOW.md).

Kartix must support this path before any orchestration work is promoted:

1. keep the terminal as the main surface
2. open the right-side operator panel
3. choose Claude Code, Codex, or Gemini CLI explicitly
4. submit a natural-language task against the active working directory
5. stream normalized provider output in the panel
6. persist run history and transcript
7. re-open and inspect prior runs

This is intentionally different from:

- multi-agent fan-out
- consensus or adjudication
- OpenFang workflows
- SDK-native agent loops

### Workflow Loop

The source-of-truth flow is [docs/WORKFLOW_FLOW.md](/Users/abhilashchadhar/uncloud/taurminal/docs/WORKFLOW_FLOW.md).

The first workflow cut inside Kartix is:

1. local and Rust-controlled
2. limited to registered CLI providers
3. stage-based instead of arbitrary DAG-based
4. capable of sequential baton execution
5. capable of parallel read-only fan-out followed by a later join step
6. backed by durable workflow run and step history

This is intentionally different from:

- arbitrary unknown CLIs
- parallel multi-writer editing
- consensus/adjudication systems
- OpenFang as the default controller

### Hot-Path State Boundary

These rules are hard constraints:

- React/Zustand must not own high-frequency terminal output, transcript streams, or agent stream data.
- PTY output flows `Rust -> Tauri event -> xterm.write()` directly.
- Incremental agent render flows `Rust -> Tauri event -> imperative DOM update` in the agent panel.
- Zustand stores only UI-level state: layout, theme, settings, panel visibility.
- Under sustained overload:
  - PTY output is never dropped. Apply backpressure to PTY reads.
  - CLI stdout is buffered in Rust up to a fixed bound, then oldest events are persisted to transcript storage and dropped from the live queue.
  - Post-alpha SDK JSON-RPC events use the same policy as CLI stdout.
  - The user is told when degradation occurs via a non-blocking banner in the affected surface.

---

## Verification Contract

Kartix does not treat "implemented" as "complete." A feature is complete only when all of the following are true:

- it is implemented in the production path
- it is wired into the running app, not just available as a helper library
- it has deterministic automated evidence
- its failure paths are tested
- it is covered by required CI checks
- its release claim matches the evidence on disk

Verification is therefore a graph, not a single test suite:

`static checks -> unit tests -> contract tests -> integration tests -> packaged-app smoke -> soak / flake detection -> release gate`

Important rules:

- Deterministic gates are the source of truth. Agent loops, evaluators, and repair workflows are advisory only.
- A failing required check always blocks merge, even if an agent or evaluator thinks the output "looks right."
- Anything not covered is explicitly `unknown`, never silently promoted to `done`.
- Parallel-harness pass is required. A suite that only passes serially is flaky until proven otherwise.
- Release claims must map to a traceability row in [docs/VERIFICATION_MATRIX.md](/Users/abhilashchadhar/uncloud/taurminal/docs/VERIFICATION_MATRIX.md).

Initial required checks implemented in-repo:

- `traceability-docs`: verification docs exist and remain internally consistent
- `frontend-test`: Vitest + jsdom coverage for frontend logic surfaces
- `frontend-build`: production frontend build must succeed
- `rust-fmt`: formatting gate
- `rust-clippy`: lint gate with warnings treated as failures
- `rust-test`: default Rust harness pass
- `transport-serial`: serial transport suite pass to distinguish deterministic correctness from parallel flake
- `nightly-soak`: repeated transport runs for flake detection and regression surfacing

Coverage policy:

- Requirement coverage: every in-scope phase item must map to a test or an explicit `unknown`
- Failure-path coverage: PTY failure, missing CLI, bad version, unknown auth, cache corruption, DB/keychain unavailability
- Branch coverage targets: backend core >= 85%, frontend logic/stores >= 75%
- Mutation-style pressure: spawn policy, PTY transport, detection, redaction, and config migration are treated as safety-critical

Implementation artifacts:

- Contract details: [docs/VERIFICATION_CONTRACT.md](/Users/abhilashchadhar/uncloud/taurminal/docs/VERIFICATION_CONTRACT.md)
- Traceability matrix: [docs/VERIFICATION_MATRIX.md](/Users/abhilashchadhar/uncloud/taurminal/docs/VERIFICATION_MATRIX.md)
- Plan traceability: [docs/PLAN_TRACEABILITY.md](/Users/abhilashchadhar/uncloud/taurminal/docs/PLAN_TRACEABILITY.md)
- Local verification entrypoint: [scripts/verify.sh](/Users/abhilashchadhar/uncloud/taurminal/scripts/verify.sh)
- Nightly soak entrypoint: [scripts/soak_transport.sh](/Users/abhilashchadhar/uncloud/taurminal/scripts/soak_transport.sh)
- CI enforcement: [.github/workflows/ci.yml](/Users/abhilashchadhar/uncloud/taurminal/.github/workflows/ci.yml), [.github/workflows/smoke.yml](/Users/abhilashchadhar/uncloud/taurminal/.github/workflows/smoke.yml), [.github/workflows/nightly-soak.yml](/Users/abhilashchadhar/uncloud/taurminal/.github/workflows/nightly-soak.yml)

---

## Two-Tier Agent Integration Model

Alpha ships Tier 1 only. Tier 2 is post-alpha.

### Tier 1: CLI Sidecars (Alpha)

- User installs CLI agents through official channels.
- Kartix detects, version-gates, and supervises them.
- Auth is CLI-owned and delegated.
- Interaction is subprocess-based through stdin/stdout/stderr.
- Per-CLI metadata lives in `providers.toml` and generated docs, not in hardcoded UI logic.

### Tier 2: Programmatic SDKs (Post-Alpha, Phase E4)

- Not in alpha. Not in Phase B.
- Two subcategories exist:
  - Agent-level SDKs: Claude Agent SDK, Codex TypeScript SDK.
  - Model/API-level SDKs: Google AI SDK / Vertex AI.
- These are not the same class and require different adapter designs and UX.
- Detailed packaging, supervision, hot-path, and performance design lives in the appendix.

### Alpha Hot Path

Alpha has two concurrent high-frequency streams:

1. PTY output
2. CLI agent stdout

Each stream has its own bounded queue. PTY is always prioritized.

---

## Provider Capability Registry

### Problem

CLI agents and post-alpha SDK surfaces evolve independently. Hardcoded vendor knowledge drifts, and assuming parity across tools creates broken UX.

### Solution

One machine-readable manifest, `src-tauri/providers.toml`, is the single source of truth for provider metadata.

Source-of-truth chain:

`providers.toml -> build -> Rust registry -> IPC -> UI Provider Guide`

Generated docs are derived artifacts. `docs-drift.yml` opens review issues when upstream docs change but never changes runtime behavior automatically.

### Example Manifest Shape

```toml
[claude_code_cli]
provider = "claude"
transport = "cli"
display_name = "Claude Code (CLI)"
install_channels = ["native_installer", "npm_legacy"]
auth_modes = ["oauth_claude_login"]
doc_url = "https://code.claude.com/docs"
last_verified = "2026-03-09"
availability = "shipped"

[claude_code_cli.capabilities.session_scoped_scheduling]
level = "supported"
since_version = "1.0"
how_to_use = "/loop for recurring prompts; CronCreate/CronList/CronDelete for cron-style tasks"
limits = "Session-scoped only, 3-day expiry, low-priority with jitter. Does not survive restart."
source_url = "https://code.claude.com/docs/en/scheduled-tasks"

[claude_agent_sdk]
provider = "claude"
transport = "sdk"
display_name = "Claude Agent SDK"
install_channels = ["npm"]
auth_modes = ["api_key"]
doc_url = "https://platform.claude.com/docs/en/agent-sdk/overview"
last_verified = "2026-03-09"
requires_node = true
availability = "planned"

[codex_cli]
provider = "codex"
transport = "cli"
display_name = "Codex (CLI)"
doc_url = "https://github.com/openai/codex"
last_verified = "2026-03-09"
availability = "planned"

[gemini_cli]
provider = "gemini"
transport = "cli"
display_name = "Gemini CLI"
doc_url = "https://github.com/google-gemini/gemini-cli"
last_verified = "2026-03-09"
availability = "planned"
```

### Example Rust Model

```rust
enum SupportLevel {
    Supported { since_version: String },
    Unsupported,
    Experimental { note: String },
    Unknown,
}

struct CapabilityInfo {
    level: SupportLevel,
    how_to_use: Option<String>,
    limits: Option<String>,
    source_url: Option<String>,
}

enum Transport {
    Cli,
    Sdk,
}

enum Availability {
    Shipped,
    Experimental,
    Planned,
}

struct IntegrationSurface {
    provider: String,
    transport: Transport,
    availability: Availability,
    capabilities: Capabilities,
    auth_modes: Vec<String>,
    install_channels: Vec<String>,
}

struct Capabilities {
    session_scoped_scheduling: CapabilityInfo,
    noninteractive_scripting: CapabilityInfo,
    streaming_output: CapabilityInfo,
    structured_output: CapabilityInfo,
    mcp_support: CapabilityInfo,
    hooks_or_plugins: CapabilityInfo,
    context_compression: CapabilityInfo,
    durable_session_checkpoint: CapabilityInfo,
    subagent_spawning: CapabilityInfo,
    tool_execution: CapabilityInfo,
}
```

### Design Rules

1. No collapsed capabilities. Unlike features are not merged into one bucket.
2. Unknown is the default for anything not verified from primary official docs.
3. UI gating comes only from shipped adapter metadata, not scraped docs.
4. Planned surfaces stay hidden in alpha UI and in alpha-generated guides.

### Docs Drift

`docs-drift.yml` should track specific upstream pages, not whole repos.

- Claude Code CLI: setup, scheduled tasks.
- Claude Agent SDK: overview, changelog, quickstart.
- Codex: repo README and SDK docs.
- Gemini CLI: repo README.
- Post-alpha Google AI SDK: official SDK docs separate from CLI docs.

---

## Provider Guide Panel

Phase B introduces a Provider Guide surface generated from compiled manifest data.

- It is per integration surface, not per vendor brand.
- In alpha, only shipped CLI surfaces are shown.
- Planned surfaces may appear in Settings as non-actionable "coming later" entries, but they are not interactive.
- Unknown badges appear only in Settings and guide surfaces, not in primary workflow UI.

---

## Repository Structure

```text
kartix/
├── Cargo.toml
├── package.json
├── tauri.conf.json
├── Taskfile.yml
├── LICENSE
│
├── docs/
│   ├── ARCHITECTURE.md
│   ├── CHECKPOINT_SAFETY.md
│   ├── SIDECAR_COMPAT.md
│   ├── NON_GOALS.md
│   └── PROVIDER_GUIDES/
│       ├── CLAUDE_CODE_CLI.md
│       ├── CODEX_CLI.md
│       ├── GEMINI_CLI.md
│       ├── CAPABILITY_MATRIX.md
│       └── SDK/planned guides may exist in-repo for traceability, but alpha UI exposes only shipped surfaces
│
├── src-tauri/
│   ├── Cargo.toml
│   ├── providers.toml
│   ├── src/
│   │   ├── main.rs
│   │   ├── lib.rs
│   │   ├── platform/
│   │   ├── provider/
│   │   ├── supervisor/
│   │   ├── secrets/
│   │   ├── transport/
│   │   ├── pty/
│   │   ├── session/
│   │   ├── config/
│   │   ├── db/
│   │   ├── logging/
│   │   └── commands.rs
│   ├── capabilities/
│   └── icons/
│
├── src/
│   ├── components/
│   │   ├── layout/
│   │   ├── terminal/
│   │   ├── agents/
│   │   ├── session/
│   │   └── settings/
│   ├── hooks/
│   ├── stores/
│   ├── lib/
│   └── styles/
│
├── sdk-bridge/   # Phase E4 only; not created in alpha
├── compatibility/
├── tests/
├── scripts/
├── .github/workflows/
└── AGENTS.md
```

Note: No `vendor/` directory exists until post-alpha, and no reference repos are cloned into this repo.

---

## Dependency Strategy

All mutable per-surface facts live in `providers.toml`. This section documents only the architectural relationship.

| Dependency | Relationship | Notes |
| --- | --- | --- |
| Provider CLIs | BYO sidecar | Phase, install, auth, capabilities live in `providers.toml` |
| Provider SDKs | Post-alpha only | Details live in appendix + manifest |
| OpenFang | Post-alpha sidecar over REST/WS | Never vendored |
| Claude Code Mux | Optional external binary | Not installed by default |
| Opcode | Study behavior only | AGPL; clean-room rewrite only |
| WaveTerm / LibreChat / MCO | Study public docs only | Pattern references only |

---

## Implementation Phases

### Phase A1: Runtime Foundation + Single Terminal (Week 1-5)

Goal: one working terminal pane in a Tauri window, backed by solid runtime infrastructure.

Runtime foundation:

1. Initialize repo, Cargo workspace, Tauri 2.0, React + TypeScript + Tailwind.
2. Define platform traits on day 1:
   - `PtyBackend`
   - `ShellAdapter`
   - `SecretStore`
   - `SidecarDetector`
   - `PathEnv`
3. Implement macOS first. Keep Linux/Windows compiling against the trait layer with stubs.
4. Build cross-platform CI from week 1:
   - macOS: build + full smoke.
   - Ubuntu: build/compile only until Phase F.
   - Windows: build/compile only until Phase G.
5. Sidecar supervisor:
   - lifecycle
   - lazy detection
   - version gating
   - best-effort auth probing
   - remediation UX
   - spawn policy
6. Secrets via OS keychain only.
7. Typed config model with migration.
8. Structured logging and audit trail.
9. SQLite persistence for preferences and history.

Terminal data plane:

10. PTY sessions via `portable-pty`.
11. Terminal transport:
    - chunked binary transfer
    - backpressure
    - resize coalescing
    - paste handling
12. xterm.js integration with one terminal pane.
13. Crash recovery for layout and working-directory state only.

#### PTY Lifecycle Rules

- Each pane owns exactly one PTY child.
- On graceful exit, terminate owned child groups.
- On next launch after a crash, verify start times before orphan cleanup.
- Alternate screen content is excluded from scrollback and search.
- Live buffer, transcript store, and searchable transcript index are separate layers.

#### MILESTONE 0

Before Phase A2:

- sustained throughput test without OOM
- resize storm without corruption
- 100KB paste without hang
- concurrent PTY output + agent streaming without deadlock
- session ownership and orphan cleanup correctness

If Tauri events are insufficient, the transport architecture changes before work continues.

### Phase A2: Tabs, Splits, Persistence, Shell Integration (Week 6-9)

- multiple tabs and split panes
- theming, keybindings
- xterm.js search addon
- shell integration via OSC 133
- persistent layout restoration
- scrollback correctness
- clipboard edge cases

Search UX is intentionally separated into:

1. live scrollback search
2. persisted transcript/history search
3. session timeline search

### Phase A3: SSH + File Preview Polish (Week 10-12)

- system `ssh` inside PTY
- connection bookmarks
- file preview for markdown/images/code
- IME basics
- target cold start under 3 seconds

### Phase B: Single-Provider AI Integration (Week 13-18)

Goal: AI chat and command assistance through one official CLI agent.

Scope:

1. Populate `claude_code_cli` in `providers.toml` from official docs.
2. Agent panel for Claude Code CLI streaming.
3. CLI detection + auth status.
4. Provider Guide panel using shipped integration surfaces only.
5. Terminal-to-agent context plumbing.
6. Inline command suggestions.
7. Error explanation affordance.
8. Optional Codex CLI stretch if everything above is solid.

Out of scope in Phase B:

- SDK integration
- subscription proxy/routing
- multi-agent dispatch
- consensus logic
- OpenFang

### Phase C: Session History + Safe Checkpoints (Week 19-24)

- command history with timestamps, exit codes, cwd, duration
- session timeline UI
- cross-session search
- markdown export
- conservative checkpoint creation/restore, behind a feature flag

Checkpoint restore remains warning-heavy and opt-in. If terminal stability or CLI integration is still noisy by Phase D, cut checkpoints from alpha.

### Phase D: Alpha Hardening on macOS (Week 25-34)

- IME, compose, clipboard edge cases
- crash recovery hardening for layout and working-directory restore
- memory profiling
- updater
- settings migration
- packaging, signing, notarization
- docs, FAQ, bug bash
- optional Codex CLI stretch only if Phase B finished cleanly

### Phase E: Post-Alpha Differentiation (Week 35+)

E1. OpenFang single-agent integration  
E2. Parallel agent dispatch  
E3. Adjudication and consensus  
E4. Agent SDK integration  
E5. Advanced features: widget framework, templates, browser blocks

### Phase F: Linux Beta

- fill in `linux.rs`
- Ubuntu first, Fedora second wave
- `.AppImage` + `.deb` in initial beta
- `.rpm` only after Ubuntu stability
- WebKitGTK prerequisites documented
- Secret Service fallback policy enforced

### Phase G: Windows Experimental Preview

- fill in `windows.rs`
- ConPTY, PowerShell, WebView2
- MSI or NSIS packaging
- native provider support re-verified near implementation time

---

## Platform-Specific Tauri Capabilities

Use platform-specific capability files:

```text
src-tauri/capabilities/
├── default.json
├── macos.json
├── linux.json
└── windows.json
```

---

## Checkpoint Safety Model

Core principle: a restore must never silently destroy work.

| Scenario | Alpha behavior |
| --- | --- |
| Clean git repo | Create branch + commit. Restore shows diff + double confirm |
| Dirty git repo | Refuse. Require stash or commit first |
| Non-git directory | Snapshot hashes. Read-only diff only. No restore |
| Submodules | Warn + refuse by default |
| Worktrees | Warn + refuse by default |
| LFS | Warn + refuse |
| Sparse checkout | Warn + refuse |
| Commit-mutating hooks | Warn + refuse |
| Large repo | Warn about slowness; still full-repo checkpoint |
| Agent-modified files | Require explicit confirmation |
| Any restore | Always create pre-restore backup and show full diff |

---

## Security Model

This is supervised process policy, not sandboxing.

### Sidecar Spawn Policy

- argv-based spawning only
- absolute executable paths
- environment allowlist by category
- working directory set explicitly
- timeout + exponential backoff
- no hard confinement claims

### Secrets

- OS secret store only
- no secrets in config files, SQLite, or logs
- CLI auth remains owned by the CLI
- BYOK keys stored in system keychain only when the user explicitly opts in

### Logging and Audit

- redaction by default
- opt-in verbose mode with warning
- rotation capped
- audit events for sidecar spawns, keychain reads, agent invocations

### Local HTTP Servers

- loopback-only binding
- randomized ephemeral ports
- auth tokens required

---

## Sidecar Model: BYO CLI with Detection + Gating

Kartix does not download or manage vendor binaries.

### GUI PATH Problem

GUI apps on macOS and Linux do not inherit shell PATH from dotfiles reliably.

### Install Bootstrap + Discovery

1. Explicit path override in Settings. This is the primary supported path.
2. Saved bootstrap snapshot from first launch. This is an app-owned absolute-path cache, not a user override.
3. Login-shell PATH repair. Convenience heuristic only.
4. Known-location scan. Convenience heuristic only.

Kartix performs a one-time install bootstrap on first launch for shipped CLI providers. That bootstrap:

- detects the binary
- records the absolute path when found
- runs deterministic install checks for path/executability/version classification
- runs auth probing only where the upstream CLI exposes a stable non-interactive command

After the bootstrap, normal detection remains cached and demand-driven. The saved snapshot is reused before repaired `PATH` and scan fallbacks so the app opens with a deterministic known path whenever one was previously verified.

### Auth Detection

Auth probing is best-effort:

- `authenticated`
- `unauthenticated`
- `unknown`

Unknown is a supported state, not an error.

Cross-platform truthfulness:

- Deterministic path, executability, and version checks are possible on macOS, Linux, and Windows.
- Deterministic auth checks are only possible when the provider exposes a stable non-interactive probe. Otherwise Kartix must report `unknown`.
- User-level packaged-app proof is still phase-gated by platform rollout: macOS alpha now, Linux beta later, Windows experimental preview later.

### Version Policy

- `known-good`
- `unknown-but-newer` -> allow with warning
- `known-bad` -> block
- `too-old` -> block with upgrade instructions

### Compatibility Matrix Contract

- CLI surfaces: allow unknown-but-newer, best-effort auth probing.
- SDK surfaces: post-alpha only, semver tracked, BYOK auth.
- External sidecars: pinned release model.

CI layers:

- PR CI: build + macOS smoke
- fixture tests: authless deterministic checks
- authenticated canary: scheduled/manual, not every PR

---

## Success Criteria

### Alpha Floor

- stable terminal on macOS after 2 weeks of dogfooding
- one AI agent panel via Claude Code CLI with streaming responses
- session history persists across restarts
- no known data-loss bugs
- sidecar detection + version gating works correctly

### Alpha Prerequisite

- MILESTONE 0 PTY transport gate passed before Phase A2 proceeds

### Alpha Targets

- cold start under 2 seconds on macOS, CLI-only baseline
- under 300MB baseline with one terminal tab + one CLI agent panel
- user guide + FAQ
- signed `.dmg`
- optional Codex CLI stretch only if Phase B lands cleanly
- checkpoints are last-priority stretch and first to cut

### Easy Cuts

1. Checkpoint restore
2. Rich Provider Guide polish
3. Codex stretch integration
4. File preview
5. Inline command suggestions
6. Error explanation affordance

Already deferred to post-alpha:

- SDK bridge
- Gemini CLI
- OpenFang

---

## What We Study (But Do Not Clone or Vendor)

Project-by-project upstream capability, licensing, and integration decisions are tracked in [UPSTREAM_INTEGRATION_STRATEGY.md](/Users/abhilashchadhar/uncloud/taurminal/docs/UPSTREAM_INTEGRATION_STRATEGY.md).

From WaveTerm:

- block/widget registry pattern
- `wsh` command system
- Wave object store pattern

From Opcode:

- session timeline UX
- checkpoint creation/restore flow
- background execution status indicators

From LibreChat:

- agent chain / mixture-of-agents sequencing
- multi-model switching UX

From MCO:

- parallel CLI dispatch patterns
- structured output aggregation

---

## Risk Register

| Risk | Severity | Mitigation |
| --- | --- | --- |
| Terminal emulation edge cases | High | Use xterm.js, transport tests, alpha label |
| CLI auth/API drift | High | Version-gate, weekly compat checks, graceful failure |
| PTY/WebView transport | High | Explicit transport layer + tests from A1 |
| Scope creep | High | Strict phase gates and cuts |
| 1-2 devs not enough | Medium | Narrow scope, macOS first, AI-assisted dev |
| Git-based checkpoints | High | Conservative safety model, refuse risky cases |
| OpenFang API drift | Medium | Sidecar-only, post-alpha, re-verify near implementation |
| Audit logs leak secrets | Medium | Redaction by default, retention limits |
| WebView rendering ceiling | Medium | Accept trade-off, target "fast enough" |
| Cross-platform portability | Medium | Traits from day 1, CI on all 3 platforms |
| Linux WebKitGTK quirks | Medium | Ubuntu first, X11 + Wayland testing |
| Windows ConPTY/path quoting | Medium | Dedicated platform testing |
| SDK bridge Node/memory cost | Medium | Post-alpha only, opt-in overhead documented |
| Claude Agent SDK API changes | Medium | Track semver, pin major, watch changelog |

---

## Tech Stack Summary

| Component | Technology | Justification |
| --- | --- | --- |
| Desktop shell | Tauri 2.0 | Native WebView, Rust backend, lighter than Electron |
| Terminal emulation | xterm.js + WebGL addon | Battle-tested VT handling |
| Backend | Rust | Type safety, performance |
| Frontend | React + TypeScript + Tailwind | Fast iteration, large ecosystem |
| State management | Zustand | Lightweight, TS-friendly |
| Database | SQLite (`sqlx`) | Embedded, no external dependency |
| Secrets | `keyring` crate | Cross-platform native secret storage |
| SSH | System `ssh` via PTY | Maximum compatibility |
| Logging | `tracing` | Structured, redaction-friendly |
| Build | Taskfile | Simple orchestration |
| CI/CD | GitHub Actions | Standard OSS workflow |

Post-alpha SDK bridge tech is defined in the appendix, not in the alpha core stack.

---

## First Execution Steps (Day 1)

```sh
# 1. Initialize the project
cd /Users/abhilashchadhar/uncloud/kartix
git init
git add AGENTS.md .agents/
git commit -m "Initial commit: existing agent skills"

# 2. Create Tauri 2 + React project
npm create tauri-app@latest . -- --template react-ts

# 3. Set up Cargo workspace
# Edit root Cargo.toml to define workspace members

# 4. Create directory structure
mkdir -p docs/PROVIDER_GUIDES scripts compatibility/{claude-code,codex,gemini-cli} \
  tests/{transport,sidecar}

# 5. Copy this plan to docs/ARCHITECTURE.md

# 6. Begin Phase A1: supervisor + transport + single PTY pane
# sdk-bridge/ is created in Phase E, not on day 1
```

No git subtrees are added during alpha. No reference repos are cloned into this repo.

---

## Appendix: SDK Bridge Architecture (Phase E4 -- Post-Alpha)

Nothing in this section affects alpha.

### SDK Availability

| Provider | SDK | Category | Status |
| --- | --- | --- | --- |
| Claude | Claude Agent SDK | Agent-level | Verified; primary SDK target |
| OpenAI/Codex | Codex TypeScript SDK | Agent-level | Documented and supported |
| Google/Gemini | Google AI SDK / Vertex AI | Model/API-level | Separate UX needed |

### Packaging Decision

Before Phase E4 begins:

- choose bundled Node vs user-installed Node
- evaluate installer size, signing, offline use, Windows packaging, support burden

### Bridge Architecture

- Rust backend spawns a thin Node.js bridge process
- communication is stdin/stdout JSON-RPC
- uniform bridge interface:
  - `start_session`
  - `send_prompt`
  - `stream_response`
  - `list_tools`
  - `get_capabilities`

### SDK Bridge Supervision

- start/stop/restart with backoff
- periodic ping health checks
- same env allowlist model as CLI sidecars
- BYOK key via env var, never args
- per-query timeout + idle reap
- log redaction by default
- bridge crash never crashes the app

### User-Facing Integration Mode

- CLI/SDK mode toggle applies only to providers that have both a CLI surface and an agent-level SDK surface
- Google AI SDK is not a Gemini CLI mode toggle; it is its own integration surface and UX
- `claude_code_cli` and `claude_agent_sdk` stay separate manifest entries

### E4 Verification Lane

When Phase E4 starts, add:

- `sdk-bridge` build/package tests
- JSON-RPC contract smoke tests
- bridge lifecycle/startup failure tests
- three-stream concurrency smoke tests

### Performance Budget

- SDK bridge adds measurable opt-in RSS overhead
- SDK bridge spawn time is excluded from alpha cold-start targets
- maintain separate baselines for CLI-only and SDK-enabled modes
