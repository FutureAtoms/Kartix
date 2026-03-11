# Kartix

<p align="center">
  <img src="docs/assets/readme/kartix-banner.svg" alt="Kartix banner showing a terminal-first native workspace connected to provider CLIs and local workflow orchestration." width="100%" />
</p>

<p align="center">
  <strong>A Rust-first, Tauri-native terminal workspace for real coding-agent workflows.</strong>
</p>

<p align="center">
  Kartix keeps the terminal primary, runs official provider CLIs beside it, and stays explicit about what is shipped now versus what is still planned.
</p>

<p align="center">
  <img alt="License MIT" src="https://img.shields.io/badge/license-MIT-a6e3a1?style=flat-square">
  <img alt="Desktop Tauri 2" src="https://img.shields.io/badge/desktop-Tauri%202-89b4fa?style=flat-square">
  <img alt="Frontend React 19" src="https://img.shields.io/badge/frontend-React%2019-f9e2af?style=flat-square">
  <img alt="Backend Rust" src="https://img.shields.io/badge/backend-Rust-fab387?style=flat-square">
  <img alt="Status macOS alpha" src="https://img.shields.io/badge/status-macOS%20alpha-f38ba8?style=flat-square">
</p>

## What Kartix Is

Kartix is a native desktop terminal workspace that:

- launches into a real PTY-backed shell
- keeps tabs, panes, history, and crash recovery local to the app
- runs official provider CLIs through an explicit operator surface
- treats provider compatibility as data, not hand-written marketing text
- uses a verification contract so docs do not overclaim shipped behavior

Kartix is not a generic chat shell, a browser-first assistant, or a vague wrapper around third-party agent products. The terminal stays primary.

## Product Snapshot

| Area | Current state |
| --- | --- |
| Native shell | PTY-backed terminal workspace is implemented |
| Layout | Tabs, splits, search, sidebar, agent panel, settings, history |
| Operator flow | Claude Code CLI, Codex CLI, and Gemini CLI run through a shared native surface |
| Workflow flow | Sequential baton and parallel read-only fan-out are covered in backend tests |
| Provider registry | Generated capability guides come from `src-tauri/providers.toml` |
| Recovery | Crash-state restore and workspace persistence are wired |
| Platform rollout | macOS first; Linux and Windows are not release-complete yet |

## Why It Exists

Most agent tooling still asks developers to leave the terminal, flatten providers into one fake backend, or trust README claims that are not tied to proofs. Kartix takes a narrower approach:

- keep the shell as the center of gravity
- integrate official provider CLIs instead of hiding them
- make workflow orchestration explicit and local
- separate implemented surfaces from planned work
- make verification part of the product contract

## Architecture

```mermaid
flowchart LR
    U[Developer] --> W[React Workspace]
    W --> T[Tauri IPC Bridge]
    T --> R[Rust Core]
    R --> P[PTY + Session Transport]
    R --> O[Operator + Workflow Runtime]
    R --> V[Provider Registry + Detection]
    R --> D[SQLite + Config + Logs + Recovery]
    V --> C1[Claude Code CLI]
    V --> C2[Codex CLI]
    V --> C3[Gemini CLI]
    O --> V
    P --> W
    D --> W
```

```mermaid
sequenceDiagram
    participant Dev as Developer
    participant Kartix as Kartix
    participant Provider as Provider CLI
    participant Store as Local State

    Dev->>Kartix: Choose provider, mode, and task
    Kartix->>Provider: Spawn official CLI with validated argv/env
    Provider-->>Kartix: Stream output and status events
    Kartix-->>Dev: Render transcript beside the terminal
    Kartix->>Store: Persist run history, workspace state, and recovery data
```

## What Works Today

- Native PTY terminal startup in the Tauri app
- Tab creation, tab switching, tab close, and split layouts
- Settings, provider remediation, and operator defaults
- Agent detection for Claude Code CLI, Codex CLI, and Gemini CLI
- Local run history, transcript loading, and crash recovery plumbing
- Provider capability docs generated from one registry
- Backend-tested workflow orchestration for sequential and read-only parallel stages

The exact proof bar for each feature lives in [docs/USE_CASES.md](docs/USE_CASES.md), [docs/VERIFICATION_MATRIX.md](docs/VERIFICATION_MATRIX.md), and [docs/PLAN_TRACEABILITY.md](docs/PLAN_TRACEABILITY.md).

## Honest Status

Kartix is in a macOS-first alpha phase.

- Supported now: native Tauri desktop workflow, terminal shell, operator panel, provider detection, recovery, verification tooling
- In progress: broader packaged-app proof for live provider runs and workflow UI coverage
- Planned later: SDK-mode providers, richer workspace surfaces, optional routing layers, post-alpha orchestration sidecars
- Not release-complete yet: Linux and Windows platform parity

If you want the phase boundaries, read [docs/NON_GOALS.md](docs/NON_GOALS.md) before assuming a represented surface is already shipped.

## Supported Provider Surfaces

| Surface | Availability | Transport | Notes |
| --- | --- | --- | --- |
| Claude Code CLI | Experimental | CLI | Current operator path |
| Codex CLI | Experimental | CLI | Current operator path |
| Gemini CLI | Experimental | CLI | Current operator path |
| Claude Agent SDK | Planned | SDK | Not a shipped runtime path |
| Codex TypeScript SDK | Planned | SDK | Not a shipped runtime path |
| Gemini SDK | Planned | SDK | Not a shipped runtime path |

Generated details live in [docs/PROVIDER_GUIDES/CAPABILITY_MATRIX.md](docs/PROVIDER_GUIDES/CAPABILITY_MATRIX.md).

## Quick Start

### Prerequisites

- Node.js 20+
- npm
- Rust stable toolchain
- Tauri desktop prerequisites for your operating system
- On macOS, Xcode Command Line Tools and Accessibility permission if you plan to run the native smoke harness

### Development

```bash
npm install
bash scripts/dev.sh
```

This generates provider docs and launches the Tauri dev app.

### Build

```bash
bash scripts/build.sh
```

### Verification

```bash
bash scripts/verify.sh
```

The verification contract includes:

- generated provider-guide checks
- verification-doc consistency checks
- frontend tests and production build
- Rust format, clippy, unit, transport, and e2e suites
- packaged macOS smoke when run on Darwin and not explicitly skipped

For task-runner users, equivalent commands are also available in [Taskfile.yml](Taskfile.yml).

## Repo Layout

```text
.
|-- src/                # React UI, state stores, workspace surfaces
|-- src-tauri/          # Rust core, PTY/session/provider/workflow runtime
|-- docs/               # architecture, product, verification, provider guides
|-- scripts/            # verify, build, smoke, drift, and sync automation
|-- compatibility/      # provider-specific compatibility probes
|-- research/upstreams/ # upstream mirrors for reference-only research
|-- .agents/skills/     # local Codex skills used to audit and verify the repo
`-- .github/workflows/  # CI, smoke, docs drift, compat, nightly soak
```

## Documentation Map

| Topic | File |
| --- | --- |
| Architecture | [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) |
| Product goal and execution plan | [docs/PRODUCT_GOAL_EXECUTION_PLAN.md](docs/PRODUCT_GOAL_EXECUTION_PLAN.md) |
| Use cases and proof status | [docs/USE_CASES.md](docs/USE_CASES.md) |
| Operator UX contract | [docs/OPERATOR_FLOW.md](docs/OPERATOR_FLOW.md) |
| Workflow UX contract | [docs/WORKFLOW_FLOW.md](docs/WORKFLOW_FLOW.md) |
| Verification contract | [docs/VERIFICATION_CONTRACT.md](docs/VERIFICATION_CONTRACT.md) |
| Verification matrix | [docs/VERIFICATION_MATRIX.md](docs/VERIFICATION_MATRIX.md) |
| Plan traceability | [docs/PLAN_TRACEABILITY.md](docs/PLAN_TRACEABILITY.md) |
| Upstream integration strategy | [docs/UPSTREAM_INTEGRATION_STRATEGY.md](docs/UPSTREAM_INTEGRATION_STRATEGY.md) |
| Provider capability guides | [docs/PROVIDER_GUIDES/CAPABILITY_MATRIX.md](docs/PROVIDER_GUIDES/CAPABILITY_MATRIX.md) |

## Contributing

Contribution expectations live in [CONTRIBUTING.md](CONTRIBUTING.md).

Short version:

- keep claims honest and tied to verification
- update generated provider docs when `providers.toml` changes
- run the relevant verification commands before opening a PR
- do not blur current alpha scope with planned future phases

## Security

Security policy lives in [SECURITY.md](SECURITY.md).

## License

Kartix is available under the [MIT License](LICENSE).
