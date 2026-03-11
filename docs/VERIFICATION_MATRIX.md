# Verification Matrix

## Current-Phase Obligations

| Requirement | Completion condition | Evidence | Blocking |
| --- | --- | --- | --- |
| Plan companion docs | Architecture companions and generated provider docs exist and are current | `bash scripts/check-verification-docs.sh`, `cargo run --manifest-path src-tauri/Cargo.toml --bin doc-gen -- --check` | Yes |
| Upstream integration strategy | Strategy doc exists, research mirror policy is explicit, and the mirror lock file can be refreshed when upstream review is needed | `bash scripts/check-verification-docs.sh`, `bash scripts/sync-upstreams.sh` | No |
| Runtime scaffolding | Frontend builds and backend compiles | `npm run build`, `cargo check --manifest-path src-tauri/Cargo.toml` | Yes |
| Platform abstraction | Traits compile on all target platforms | cross-platform `cargo check` in CI | Yes |
| Spawn policy | Absolute-path, argv-only, env-policy checks pass | Rust unit tests in `supervisor::capability` | Yes |
| CLI detection | Detection logic, first-launch bootstrap snapshot, caching, and auth probing tests pass | Rust tests + app wiring evidence | Yes |
| PTY transport | Throughput, backpressure, resize, and paste tests pass | `cargo test`, `cargo test --test transport_tests -- --test-threads=1` | Yes |
| Workflow orchestration smoke | Sequential baton and parallel read-only fan-out pass deterministic fake-runner tests and persist run/step history | Rust workflow unit tests + `cargo test --test e2e_tests workflow_test` | Yes |
| Frontend hot-path boundary | PTY output does not flow through React/Zustand | frontend tests + code review gate | Yes |
| Crash/layout recovery | Save/load wired into app lifecycle and tested | app-lifecycle test or smoke harness | Yes |
| Traceability docs | Architecture, contract, and matrix exist | `bash scripts/check-verification-docs.sh` | Yes |
| Flake detection | Critical PTY suite survives repeated runs | `bash scripts/soak_transport.sh` | Nightly |

## Required Check Names

- `traceability-docs`
- `frontend-test`
- `frontend-build`
- `rust-fmt`
- `rust-clippy`
- `rust-test`
- `transport-serial`
- `shared-verify-macos`
- `cross-check-ubuntu-latest`
- `cross-check-windows-latest`
- `transport-soak`

Packaged native smoke remains part of the local macOS release gate through [scripts/verify.sh](/Users/abhilashchadhar/uncloud/taurminal/scripts/verify.sh). CI now exercises the shared verify entrypoint through `shared-verify-macos`, but that workflow currently sets `KARTIX_SKIP_NATIVE_SMOKE=1` because GitHub-hosted runners do not provide the same assistive-access path as the local packaged-app UX proof.

## Status Semantics

- `green`: production path implemented and evidence passes
- `yellow`: helper/library code exists but production wiring is incomplete
- `red`: missing or failing
- `unknown`: not yet verified; may not be claimed as done

## Cross-References

- [docs/PLAN_TRACEABILITY.md](/Users/abhilashchadhar/uncloud/taurminal/docs/PLAN_TRACEABILITY.md) maps the architecture plan to implementation and verification artifacts.
- [docs/USE_CASES.md](/Users/abhilashchadhar/uncloud/taurminal/docs/USE_CASES.md) describes what is usable now vs merely planned.
- [docs/UPSTREAM_INTEGRATION_STRATEGY.md](/Users/abhilashchadhar/uncloud/taurminal/docs/UPSTREAM_INTEGRATION_STRATEGY.md) records which upstream projects are base, sidecar, reference-only, or rejected.
- [docs/SIDECAR_COMPAT.md](/Users/abhilashchadhar/uncloud/taurminal/docs/SIDECAR_COMPAT.md) and [docs/PROVIDER_GUIDES/CAPABILITY_MATRIX.md](/Users/abhilashchadhar/uncloud/taurminal/docs/PROVIDER_GUIDES/CAPABILITY_MATRIX.md) are generated from `providers.toml`.
