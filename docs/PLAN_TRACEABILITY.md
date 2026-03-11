# Plan Traceability

This document is the bridge between the architecture plan, the repo surface, and verification.

Status meanings:

- `green`: represented in plan, implemented in repo, and verified by a current gate
- `yellow`: represented in plan and repo, but implementation or verification is partial
- `planned`: represented in plan and repo, but not implemented for the current phase

## Traceability Matrix

| Plan surface | Source of truth | Implementation artifact(s) | Verification artifact(s) | Status | Notes |
| --- | --- | --- | --- | --- | --- |
| Alpha non-goals | `ARCHITECTURE.md`, `NON_GOALS.md` | [docs/NON_GOALS.md](/Users/abhilashchadhar/uncloud/taurminal/docs/NON_GOALS.md) | `traceability-docs` | green | Explicit scope guard for alpha. |
| Upstream integration strategy | `UPSTREAM_INTEGRATION_STRATEGY.md` | [docs/UPSTREAM_INTEGRATION_STRATEGY.md](/Users/abhilashchadhar/uncloud/taurminal/docs/UPSTREAM_INTEGRATION_STRATEGY.md), [scripts/sync-upstreams.sh](/Users/abhilashchadhar/uncloud/taurminal/scripts/sync-upstreams.sh), [research/upstreams/upstreams.lock.tsv](/Users/abhilashchadhar/uncloud/taurminal/research/upstreams/upstreams.lock.tsv) | `traceability-docs`, local `upstreams:sync` | green | Keeps research mirrors and integration decisions explicit without vendoring source products. |
| Provider capability registry | `ARCHITECTURE.md`, `providers.toml` | [src-tauri/providers.toml](/Users/abhilashchadhar/uncloud/taurminal/src-tauri/providers.toml), [provider/mod.rs](/Users/abhilashchadhar/uncloud/taurminal/src-tauri/src/provider/mod.rs), [provider/registry.rs](/Users/abhilashchadhar/uncloud/taurminal/src-tauri/src/provider/registry.rs) | Rust registry tests, `doc-gen --check` | green | Manifest is the machine-readable source of truth. |
| Provider guides and capability matrix | `ARCHITECTURE.md` repo structure | [provider/doc_gen.rs](/Users/abhilashchadhar/uncloud/taurminal/src-tauri/src/provider/doc_gen.rs), [bin/doc-gen.rs](/Users/abhilashchadhar/uncloud/taurminal/src-tauri/src/bin/doc-gen.rs), `docs/PROVIDER_GUIDES/*` | `doc-gen --check`, `traceability-docs` | green | Generated docs prevent handwritten drift. |
| Sidecar compatibility matrix | `ARCHITECTURE.md`, Sidecar Model | generated [docs/SIDECAR_COMPAT.md](/Users/abhilashchadhar/uncloud/taurminal/docs/SIDECAR_COMPAT.md), `compatibility/*/test_compat.sh` | `compat` workflow, `traceability-docs` | yellow | Repo surface exists; real authenticated canaries remain scheduled/manual. |
| Provider docs drift monitoring | `ARCHITECTURE.md` docs-drift workflow | [scripts/docs-drift.sh](/Users/abhilashchadhar/uncloud/taurminal/scripts/docs-drift.sh), [docs/provider_snapshots](/Users/abhilashchadhar/uncloud/taurminal/docs/provider_snapshots), [.github/workflows/docs-drift.yml](/Users/abhilashchadhar/uncloud/taurminal/.github/workflows/docs-drift.yml) | weekly `docs-drift` workflow | yellow | Baselines are seeded; human review still decides manifest updates. |
| Product use-case catalog | current app surface + architecture plan + reference ecosystem | [docs/USE_CASES.md](/Users/abhilashchadhar/uncloud/taurminal/docs/USE_CASES.md) | `traceability-docs` | green | Separates usable-now, planned, and reference-pattern capabilities. |
| Verification contract | `ARCHITECTURE.md`, `VERIFICATION_CONTRACT.md` | [docs/VERIFICATION_CONTRACT.md](/Users/abhilashchadhar/uncloud/taurminal/docs/VERIFICATION_CONTRACT.md), [scripts/verify.sh](/Users/abhilashchadhar/uncloud/taurminal/scripts/verify.sh), [.github/workflows/smoke.yml](/Users/abhilashchadhar/uncloud/taurminal/.github/workflows/smoke.yml) | `traceability-docs`, `shared-verify-macos`, local `verify` task | green | The shared macOS verify entrypoint is now wired in CI for deterministic parity; packaged native smoke remains a local release-gate proof until CI has a trustworthy GUI path. |
| Plan-to-implementation traceability | this document | [docs/PLAN_TRACEABILITY.md](/Users/abhilashchadhar/uncloud/taurminal/docs/PLAN_TRACEABILITY.md) | `traceability-docs` | green | Makes scope and status auditable. |
| Phase A1 runtime scaffolding | `ARCHITECTURE.md` Phase A1 | Tauri app, Rust workspace, platform traits, config/db/logging/supervisor modules | `build`, `test`, `shared-verify-macos`, packaged native smoke, `verify` | green | Shared verification completed cleanly on 2026-03-10. The latest native smoke proves launch, startup PTY creation, sidebar open, Settings navigation, operator-panel visibility, native menu-driven tab lifecycle, split-right, and crash restore in the packaged macOS app. |
| Phase A1 PTY transport | `ARCHITECTURE.md` MILESTONE 0 | PTY/session/transport modules, xterm wiring | Rust transport tests, serial transport suite, soak job | green | Central transport suites are green; nightly soak remains the regression guard for long-run flake detection. |
| Phase A1 crash recovery | `ARCHITECTURE.md` Phase A1 item 12 | logging recovery module, app startup/shutdown wiring | Rust recovery tests, app restore tests, native smoke launch-state proof | green | Save/load wiring is present and startup restore keeps pane trees, working directories, and captured xterm scrollback. Failed restore reconstruction now falls back to a fresh terminal instead of leaving startup blank, and packaged-app relaunch proof now verifies restored tabs plus split state. Session history and checkpoints remain later surfaces under Phase C. |
| Phase B single-provider CLI integration | `ARCHITECTURE.md` Phase B | detection/auth UI, Settings panel, provider registry, agent panel shell | frontend settings/operator tests, provider guide checks, latest [ux-report.md](/Users/abhilashchadhar/uncloud/taurminal/output/arch-compliance/ux-report.md) | yellow | Detection, explicit-path remediation, operator defaults, and the operator run shell are wired in the repo. Saved overrides remain editable even when live detection refresh fails, packaged-app Settings/operator shell navigation is now proven, and real-provider native UX proof still depends on installed CLIs. |
| Local workflow orchestration | `ARCHITECTURE.md`, `WORKFLOW_FLOW.md` | [mod.rs](/Users/abhilashchadhar/uncloud/taurminal/src-tauri/src/workflow/mod.rs), [003_workflow_runs.sql](/Users/abhilashchadhar/uncloud/taurminal/src-tauri/src/db/migrations/003_workflow_runs.sql), [WorkflowPanel.tsx](/Users/abhilashchadhar/uncloud/taurminal/src/components/agents/WorkflowPanel.tsx), [workflow_test.rs](/Users/abhilashchadhar/uncloud/taurminal/src-tauri/tests/e2e/workflow_test.rs) | Rust workflow unit tests, `e2e_tests` workflow smoke, frontend workflow panel tests | yellow | Backend stage orchestration, persistence, and the operator-panel workflow surface are real; native end-to-end workflow proof with live providers still needs promotion. |
| Phase C checkpoint safety | `ARCHITECTURE.md`, `CHECKPOINT_SAFETY.md` | checkpoint/session modules, safety contract doc | future repo-fixture tests | planned | Safety policy is explicit before implementation. |
| Phase D macOS alpha hardening | `ARCHITECTURE.md` Phase D | workflows, packaging scripts, build/test surface | build/test/smoke/nightly-soak | planned | Repo surface exists; hardening remains phase work. |
| Phase E orchestration and SDK | `ARCHITECTURE.md` appendix | provider manifest planned SDK surfaces, appendix-only design | no alpha gate | planned | Represented intentionally, not implemented. |
| Phase F Linux beta | `ARCHITECTURE.md` Phase F | linux trait stubs, linux workflow/build surface | cross-platform build/test workflows | planned | Portability is represented; Linux feature completion is not claimed. |
| Phase G Windows preview | `ARCHITECTURE.md` Phase G | windows trait stubs, windows workflow/build surface | cross-platform build/test workflows | planned | Windows remains explicitly experimental. |

## Required Companion Artifacts

The plan is not considered repo-complete unless these artifacts exist:

- [docs/ARCHITECTURE.md](/Users/abhilashchadhar/uncloud/taurminal/docs/ARCHITECTURE.md)
- [docs/UPSTREAM_INTEGRATION_STRATEGY.md](/Users/abhilashchadhar/uncloud/taurminal/docs/UPSTREAM_INTEGRATION_STRATEGY.md)
- [docs/VERIFICATION_CONTRACT.md](/Users/abhilashchadhar/uncloud/taurminal/docs/VERIFICATION_CONTRACT.md)
- [docs/VERIFICATION_MATRIX.md](/Users/abhilashchadhar/uncloud/taurminal/docs/VERIFICATION_MATRIX.md)
- [docs/PLAN_TRACEABILITY.md](/Users/abhilashchadhar/uncloud/taurminal/docs/PLAN_TRACEABILITY.md)
- [docs/CHECKPOINT_SAFETY.md](/Users/abhilashchadhar/uncloud/taurminal/docs/CHECKPOINT_SAFETY.md)
- [docs/NON_GOALS.md](/Users/abhilashchadhar/uncloud/taurminal/docs/NON_GOALS.md)
- [docs/USE_CASES.md](/Users/abhilashchadhar/uncloud/taurminal/docs/USE_CASES.md)
- [docs/WORKFLOW_FLOW.md](/Users/abhilashchadhar/uncloud/taurminal/docs/WORKFLOW_FLOW.md)
- [docs/SIDECAR_COMPAT.md](/Users/abhilashchadhar/uncloud/taurminal/docs/SIDECAR_COMPAT.md)
- generated provider guides under [docs/PROVIDER_GUIDES](/Users/abhilashchadhar/uncloud/taurminal/docs/PROVIDER_GUIDES)
- named workflow files under [.github/workflows](/Users/abhilashchadhar/uncloud/taurminal/.github/workflows)
- compatibility hooks under [compatibility](/Users/abhilashchadhar/uncloud/taurminal/compatibility)
- upstream research mirror metadata under [research/upstreams](/Users/abhilashchadhar/uncloud/taurminal/research/upstreams)

If any of those go missing, the plan and implementation surfaces have drifted.
