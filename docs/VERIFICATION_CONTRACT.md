# Verification Contract

## Purpose

This document defines what Kartix means by "complete", "tested", and "release-ready".

A feature is not complete because code exists. A feature is complete only when:

- the production path uses it
- the expected behavior is explicit
- the unhappy paths are explicit
- automated checks exercise both
- CI blocks merges when those checks fail
- release notes and architecture claims match the current evidence

## Verification Model

Kartix uses a verification graph, not a single binary test step:

1. Static gates
2. Unit tests
3. Contract tests
4. Integration tests
5. Packaged-app smoke
6. Soak / flake detection
7. Release gate

Agent loops, evaluator-optimizer loops, and trace grading can assist repair and triage, but they are not proof. Deterministic checks remain authoritative.

## Deterministic Blocking Checks

The following checks are blocking for merge once their workflow exists:

- `traceability-docs`
  Confirms the architecture, verification contract, and verification matrix exist and remain structurally valid.
- `frontend-test`
  Runs Vitest on frontend logic, stores, and UI wiring.
- `frontend-build`
  Runs the production Vite build.
- `rust-fmt`
  Runs `cargo fmt --check`.
- `rust-clippy`
  Runs `cargo clippy --all-targets --all-features -- -D warnings`.
- `rust-test`
  Runs the default Rust harness.
- `transport-serial`
  Runs the transport suite serially. This does not replace the parallel harness; it isolates deterministic correctness from flake.
- `shared-verify-macos`
  Runs the shared macOS verification entrypoint in CI. It matches `scripts/verify.sh` for deterministic gates and bundle build, while skipping packaged native smoke on GitHub-hosted runners.

## Soak and Flake Policy

Flake is treated as a real bug, not test noise.

- Required suites must pass under their normal harness.
- If a suite only passes with serialization, the suite is still incomplete.
- Nightly soak repeats critical transport tests to surface intermittent PTY/resource bugs.
- A flaky check may be quarantined temporarily only if:
  - the failure mode is documented in the matrix
  - the check remains visible
  - a blocking bug exists to restore it

## Coverage Policy

Coverage is tracked in four layers:

- Obligation coverage
  Every in-scope requirement must map to evidence or an explicit `unknown`.
- Behavior coverage
  Happy paths and failure paths must both be exercised.
- State coverage
  Dangerous states must be exercised: closed PTY, stale cache, missing CLI, bad version, unknown auth, keychain/db failure.
- Coverage floors
  Backend core target: `>= 85%`
  Frontend logic/stores target: `>= 75%`

Line coverage is advisory. Requirement coverage and failure-path coverage are mandatory.

## Release Claims

No release note, phase status, or architecture claim may state an item is done unless:

- the running app path uses it
- the verification matrix points to passing evidence
- the corresponding CI checks are green on the latest SHA

## Initial Repo Implementation

This repo enforces the contract with:

- [scripts/verify.sh](/Users/abhilashchadhar/uncloud/taurminal/scripts/verify.sh)
- [scripts/soak_transport.sh](/Users/abhilashchadhar/uncloud/taurminal/scripts/soak_transport.sh)
- [scripts/check-verification-docs.sh](/Users/abhilashchadhar/uncloud/taurminal/scripts/check-verification-docs.sh)
- [Taskfile.yml](/Users/abhilashchadhar/uncloud/taurminal/Taskfile.yml)
- [.github/workflows/ci.yml](/Users/abhilashchadhar/uncloud/taurminal/.github/workflows/ci.yml)
- [.github/workflows/smoke.yml](/Users/abhilashchadhar/uncloud/taurminal/.github/workflows/smoke.yml)
- [.github/workflows/nightly-soak.yml](/Users/abhilashchadhar/uncloud/taurminal/.github/workflows/nightly-soak.yml)
- [docs/VERIFICATION_MATRIX.md](/Users/abhilashchadhar/uncloud/taurminal/docs/VERIFICATION_MATRIX.md)
- [docs/PLAN_TRACEABILITY.md](/Users/abhilashchadhar/uncloud/taurminal/docs/PLAN_TRACEABILITY.md)

`scripts/verify.sh` remains the local source-of-truth entrypoint on macOS because it includes the packaged-app smoke run. CI now invokes that same entrypoint through `shared-verify-macos`, but with `KARTIX_SKIP_NATIVE_SMOKE=1` until a GUI-capable runner can exercise the packaged native app honestly.
