# Contributing to Kartix

Thanks for contributing. Kartix has a narrow product boundary on purpose: terminal-first, provider-explicit, and honest about what is actually implemented.

## Setup

1. Install Node.js 20+, npm, Rust stable, and the Tauri desktop prerequisites for your OS.
2. Install dependencies:

   ```bash
   npm install
   ```

3. Start the app in development mode:

   ```bash
   bash scripts/dev.sh
   ```

## Project Rules

- Keep the terminal primary. Do not turn Kartix into a generic chat shell.
- Use official provider CLI paths as the current runtime integration surface.
- Do not describe planned work as shipped behavior.
- Keep provider metadata in `src-tauri/providers.toml` and regenerate docs instead of editing generated guides by hand.
- Keep research mirrors under `research/upstreams/` as reference material only, not runtime dependencies.

## Before Opening a PR

Run the relevant checks for your change. The full local contract is:

```bash
bash scripts/verify.sh
```

Common targeted commands:

```bash
npm run test
npm run build
cargo test --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --all-features -- -D warnings
cargo run --manifest-path src-tauri/Cargo.toml --bin doc-gen -- --check
```

## Documentation and Truthfulness

If your change affects architecture, scope, provider capabilities, or verification posture, update the relevant docs:

- `docs/ARCHITECTURE.md`
- `docs/USE_CASES.md`
- `docs/VERIFICATION_MATRIX.md`
- `docs/PLAN_TRACEABILITY.md`
- `docs/NON_GOALS.md`
- `docs/PROVIDER_GUIDES/*`

Kartix explicitly separates:

- `verified-now`
- `implemented-surface`
- `planned`
- `reference-pattern`

Use those distinctions carefully.

## Commit Scope

- Keep changes small and reviewable.
- Prefer focused commits over mixed refactors.
- Add or update tests when behavior changes.
- Do not commit generated local artifacts such as `output/` or `.playwright-cli/`.

## Native QA Notes

The packaged-app smoke path is macOS-only and depends on local desktop permissions. If you touch native launch, settings, tab lifecycle, or recovery behavior, run the macOS smoke flow when possible.

## Questions

If a proposed change appears to conflict with the product boundary or verification contract, resolve that first in docs and architecture rather than coding around it.
