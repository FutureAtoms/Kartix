# Kartix Use Cases

This document answers a practical question: what can Kartix actually be used for?

It does not treat every planned feature as already usable. Each use case is labeled so the reader can distinguish between:

- `verified-now`: exercised in the current repo or native app run
- `implemented-surface`: present in the codebase, but not fully proven as native desktop E2E
- `planned`: explicitly in the Kartix architecture and phase plan, but not usable yet
- `reference-pattern`: not a current Kartix commitment; included as an adjacent agentic pattern seen in current tools such as OpenClaw

Upstream capability and integration decisions live in [UPSTREAM_INTEGRATION_STRATEGY.md](/Users/abhilashchadhar/uncloud/taurminal/docs/UPSTREAM_INTEGRATION_STRATEGY.md). This file stays focused on Kartix use rather than upstream product comparison.

## End-to-End Truth Today

As of `2026-03-10`, the strongest current evidence is:

- `verified-now`: the packaged macOS Tauri app launches from the debug bundle
- `verified-now`: native startup creates one PTY-backed terminal tab automatically
- `verified-now`: the native smoke harness now proves sidebar open, Settings navigation, operator-panel visibility, crash restore, plus menu-driven tab create, tab switch, tab close, and split-right flows in the packaged app
- `implemented-surface`: settings-based provider remediation and operator defaults load/save through Tauri IPC, refresh detection immediately, and are covered by frontend tests
- `implemented-surface`: agent availability rendering, operator run shell, shell integration, workspace recovery, session history, and layout chrome are wired in the app and covered by shared tests
- `implemented-surface`: backend workflow orchestration for sequential baton and parallel read-only fan-out is covered by deterministic Rust smoke tests
- `not yet fully proven`: live-provider operator and workflow runs from the packaged app

Why the last item is still open:

- the latest native smoke proves launch, startup PTY creation, sidebar open, Settings navigation, operator-panel visibility, menu-driven tab lifecycle, split-right, and crash restore in the packaged app
- browser-only tests still cannot prove Tauri IPC, PTY creation, or sidecar flows because `@tauri-apps/api` is unavailable in a plain browser tab
- crash-state restore now rebuilds tabs, working directories, and captured xterm scrollback; the session history surface is now separate from crash recovery, while checkpoint restore remains a later surface
- real-provider operator/workflow runs still depend on locally installed/authenticated CLIs and were not exercised in this cycle

Current evidence artifacts:

- latest compliance summary: [coverage-summary.md](/Users/abhilashchadhar/uncloud/taurminal/output/arch-compliance/coverage-summary.md)
- latest truthfulness audit: [truthfulness-audit.json](/Users/abhilashchadhar/uncloud/taurminal/output/arch-compliance/truthfulness-audit.json)
- latest UX proof and blocker log: [ux-report.md](/Users/abhilashchadhar/uncloud/taurminal/output/arch-compliance/ux-report.md)

## What You Can Use Today

These are the current practical uses of the app in this repo.

### 1. Launch a Native Desktop Terminal Shell

Status: `verified-now`

You can:

- start the real macOS Tauri app
- land in an auto-created local shell session
- use a PTY-backed terminal instead of a fake frontend stub

Operational meaning:

- Kartix already works as a native shell host, not just a mocked UI shell
- the startup path exercises logging, database init, PTY creation, and initial app wiring

### 2. See Agent Availability Inside the App

Status: `implemented-surface`

You can:

- let Kartix detect installed Claude Code, Codex, and Gemini CLIs
- verify detection logic and metadata through Rust tests plus startup logs
- render agent status surfaces in the UI shell

Operational meaning:

- Kartix already has the backend and UI scaffolding for a local "agent readiness" dashboard
- it is not yet a full agent chat surface, but the remediation path now ships through the Settings panel instead of a dead-end placeholder

### 3. Use the Terminal UI Shell

Status: `implemented-surface`

You can:

- open the app into the main workspace layout
- see the top bar, status bar, tab bar, sidebar, and agent panel shell
- use the terminal renderer path based on `xterm.js`
- rely on WebGL rendering when available and canvas fallback when not

Operational meaning:

- the desktop shell and renderer foundation are real
- the UI is not yet a full multi-surface product, but it is far beyond a wireframe

### 4. Open and Close Terminal Tabs

Status: `verified-now`

You can:

- create terminal tabs
- close terminal tabs
- switch active tabs

Operational meaning:

- Kartix can already behave like a real terminal workspace, not only a single embedded console
- the latest packaged-app smoke proves create, switch, and close through the native menu path

### 5. Toggle Navigation and Agent Surfaces

Status: `implemented-surface`

You can:

- open and close the left sidebar
- open and close the right agent panel
- inspect the current empty-state messaging for both

Operational meaning:

- layout chrome and surface toggling already exist
- the app can host multiple coordinated surfaces, which matters for future terminal + agent + history workflows
- packaged-app proof now covers the left sidebar, Settings navigation, and operator-panel visibility in the latest smoke run

### 6. Use Safe Terminal Input Plumbing

Status: `implemented-surface`

You can rely on:

- PTY writes going to the backend instead of living only in frontend state
- resize events being debounced and sent to the backend
- large paste requests going through a backend pipeline with confirmation behavior

Operational meaning:

- Kartix already treats the terminal data plane as infrastructure, not as casual UI wiring
- this is one of the most important foundations for daily-driver credibility

### 7. Persist UI Preferences

Status: `implemented-surface`

You can:

- retain theme, font size, font family, sidebar visibility, and agent panel visibility through Zustand persistence

Operational meaning:

- Kartix already remembers user preferences at the UI layer
- pane-tree and per-session working-directory recovery are now wired and the latest packaged-app smoke re-opened the saved split workspace after relaunch

### 8. Inspect Provider Metadata and Compatibility Surfaces

Status: `implemented-surface`

You can:

- keep provider metadata in one manifest: [providers.toml](/Users/abhilashchadhar/uncloud/taurminal/src-tauri/providers.toml)
- generate compatibility and provider docs from that manifest
- inspect which capabilities are currently `supported` vs `unknown`

Operational meaning:

- Kartix already has a real provider registry story instead of hardcoded per-provider UI text
- the Settings flow already wires explicit-path remediation and operator defaults, and the latest packaged-app smoke now proves the native navigation path into that surface

## What Kartix Is Designed to Be Used For Next

These are explicit planned uses from the current architecture, not current usage claims.

### 9. Claude Code as the First In-Terminal AI Assistant

Status: `planned`

Primary use:

- ask Claude Code for help without leaving the terminal workspace

Concrete workflows:

- explain failing commands
- translate natural language into shell commands
- stream agent output into an agent panel
- pass terminal context and errors to the assistant

Why this matters:

- this is the first step from "terminal with agent status" to "terminal with real coding assistance"

### 10. Terminal-Centered Codebase Workflows

Status: `planned`

Primary use:

- keep the terminal as the main surface while the agent assists with repo tasks

Concrete workflows:

- inspect a repo
- draft edits
- propose commands
- explain test failures
- summarize output without context-switching to a browser tab

Why this matters:

- the app becomes a coding cockpit rather than a shell with a side widget

### 11. Provider-Aware Agent Selection and Visibility

Status: `planned`

Primary use:

- see what each installed provider can actually do before using it

Concrete workflows:

- compare Claude, Codex, and Gemini CLI surfaces
- see auth state and version state
- inspect known limits and capability support
- understand which surfaces are shipped vs planned

Why this matters:

- it reduces mystery and mismatched expectations between providers

### 12. Session History as an Engineering Timeline

Status: `implemented-surface`

Primary use:

- revisit what happened during development work

Concrete workflows:

- search old commands
- inspect exit codes, durations, and working directories
- reconstruct how a debugging session unfolded
- export a session as Markdown for handoff or documentation

Why this matters:

- Kartix becomes useful for memory, not just execution
- the new History workspace surface can search persisted commands and render export previews, but the packaged native smoke for that surface still needs one more stabilization pass

### 13. Conservative Checkpoints for Risky Agent Work

Status: `planned`

Primary use:

- create recoverable milestones before or after agent edits in a git-backed project

Concrete workflows:

- checkpoint before asking an agent to refactor
- checkpoint before a risky shell command
- compare diff before restore
- recover to a known point after an undesirable change

Why this matters:

- safe rollback is one of the strongest differentiators for agent-assisted local development

### 14. SSH and Remote Development

Status: `planned`

Primary use:

- use Kartix as a local and remote dev terminal

Concrete workflows:

- open system `ssh` inside PTY-backed tabs
- store connection bookmarks
- reconnect with a desktop-native shell workspace

Why this matters:

- a terminal becomes much more useful when it spans local and remote work without changing tools

### 15. File Preview and Context Surfaces

Status: `planned`

Primary use:

- stay inside one app while previewing common artifacts

Concrete workflows:

- preview Markdown
- preview images
- preview code with syntax highlighting

Why this matters:

- it reduces the number of context switches around terminal-driven workflows

## Advanced Agentic Use Cases in the Kartix Plan

These are deeper agentic surfaces in the architecture. Some are now implemented in the backend and smoke-tested, while others remain planned.

### 16. Sequential Registered-Provider Workflows

Status: `implemented-surface`

Primary use:

- chain multiple registered providers so each stage can consume the prior stage handoff

Concrete workflows:

- ask one provider to inspect a repo
- pass Kartix's stage handoff to the next provider
- keep raw provider runs linked under one workflow run

### 17. Parallel Agent Dispatch

Status: `implemented-surface`

Primary use:

- compare multiple read-only agent approaches before a later join step

Concrete workflows:

- fan out the same review task to multiple providers
- wait for all branches to finish
- feed the combined handoff to a later sequential step

### 18. Test/Eval-Based Adjudication

Status: `planned`

Primary use:

- rank agent outputs by objective evidence instead of vibe

Concrete workflows:

- run test suites on competing outputs
- use lint/typecheck as part of scoring
- fall back to structured diff review when tests do not exist

Why this matters:

- it replaces shallow majority-vote thinking with engineering-grade evaluation

### 19. SDK Mode for Programmatic Agents

Status: `planned`

Primary use:

- run providers through SDK mode when CLI mode is not the right fit

Concrete workflows:

- choose `CLI mode` vs `SDK mode` per provider
- use BYOK API credentials for programmatic surfaces
- adopt agent-level SDK features such as richer tool loops and subagents

### 20. Richer Permissioned Agent Execution

Status: `planned`

Primary use:

- expose different autonomy levels and approval modes for SDK-driven agents

Concrete workflows:

- use plan-only mode for safe review
- allow edit-only automation in isolated repos
- reserve bypass-style autonomy for tightly controlled environments

Why this matters:

- agent usefulness depends on permission design as much as model quality

## Adjacent Agentic Opportunity Set

These are not current Kartix promises. They are patterns from adjacent systems that matter when deciding how far Kartix should go.

### 21. OpenClaw-Style Always-On Gateway

Status: `reference-pattern`

What it suggests:

- a background service can keep an assistant available continuously
- scheduled tasks and heartbeats can run even when the UI is not active
- message routing and tool orchestration can happen outside the visible app shell

Potential Kartix adaptation:

- background local agents
- proactive reminders tied to repos or sessions
- status and notifications surfaced in the terminal workspace

### 22. OpenClaw-Style Channel and Inbox Workflows

Status: `reference-pattern`

What it suggests:

- AI assistants can live across channels such as Telegram, Discord, Slack, and email
- one assistant can bridge communication, tasking, and tool execution

Potential Kartix adaptation:

- not a messaging-client clone
- but potentially a local execution hub that accepts tasks from external channels or companion tools

### 23. OpenClaw-Style Secrets and Integrations

Status: `reference-pattern`

What it suggests:

- assistants become more useful when they can retrieve credentials safely and operate across other systems
- integrations like 1Password, Google Workspace, Raycast, Home Assistant, and Obsidian turn an agent into a real operator, not only a chat bot

Potential Kartix adaptation:

- keep the base product focused on terminal, provider, safety, and local orchestration first
- expand integrations only when they strengthen those core workflows rather than turning Kartix into a broad automation gateway

### 24. Provider-Native Agentic Capabilities

Status: `reference-pattern`

What it suggests:

- official CLIs and SDKs increasingly ship richer permissioning, background execution, and subagent patterns

Potential Kartix adaptation:

- use official provider tools as sidecars or later SDK bridges instead of rebuilding their entire control planes inside Kartix

## Comprehensive Use Case Catalog

For architecture, verification, and roadmap truth, also see:

- [docs/ARCHITECTURE.md](/Users/abhilashchadhar/uncloud/taurminal/docs/ARCHITECTURE.md)
- [docs/VERIFICATION_CONTRACT.md](/Users/abhilashchadhar/uncloud/taurminal/docs/VERIFICATION_CONTRACT.md)
- [docs/VERIFICATION_MATRIX.md](/Users/abhilashchadhar/uncloud/taurminal/docs/VERIFICATION_MATRIX.md)
- [docs/PLAN_TRACEABILITY.md](/Users/abhilashchadhar/uncloud/taurminal/docs/PLAN_TRACEABILITY.md)
- [docs/NON_GOALS.md](/Users/abhilashchadhar/uncloud/taurminal/docs/NON_GOALS.md)
- [docs/PRODUCT_GOAL_PLAN.md](/Users/abhilashchadhar/uncloud/taurminal/docs/PRODUCT_GOAL_PLAN.md)

## Sources for the Agentic Opportunity Set

- `research/upstreams/openclaw/README.md`
- `research/upstreams/openfang/README.md`
- `research/upstreams/codex/README.md`
- `research/upstreams/gemini-cli/README.md`
- official provider docs mirrored under `docs/provider_snapshots/`
