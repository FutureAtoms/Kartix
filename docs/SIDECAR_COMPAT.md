# Sidecar Compatibility Matrix

> Generated from `src-tauri/providers.toml` by `cargo run --manifest-path src-tauri/Cargo.toml --bin doc-gen`.

This document is generated from the provider registry and records the repo's current compatibility contract for CLI sidecars.

## Uniform CLI Rules

- Version policy: allow `unknown-but-newer` with warning.
- Auth policy: best-effort probing; `unknown` is normal.
- Discovery policy: explicit path override is the primary supported path.
- Spawn policy: absolute executable paths, argv-based execution, environment allowlist, no `sh -c`.

## CLI Surfaces

| Surface | Availability | Install channels | Auth modes | Upstream docs |
| --- | --- | --- | --- | --- |
| `claude_code_cli` | `experimental` | native_installer, npm_legacy | oauth_claude_login | [docs](https://code.claude.com/docs) |
| `codex_cli` | `experimental` | homebrew, npm | api_key, chatgpt_login | [docs](https://github.com/openai/codex) |
| `gemini_cli` | `experimental` | npm | oauth_google_login, api_key | [docs](https://github.com/google-gemini/gemini-cli) |
