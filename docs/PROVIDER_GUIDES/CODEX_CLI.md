# Codex CLI

> Generated from `src-tauri/providers.toml` by `cargo run --manifest-path src-tauri/Cargo.toml --bin doc-gen`.

## Surface

- Surface id: `codex_cli`
- Provider: `codex`
- Transport: `cli`
- Availability: `experimental`
- Last verified: `2026-03-10`
- Requires Node.js: `No`
- Install channels: homebrew, npm
- Auth modes: api_key, chatgpt_login
- Upstream docs: https://github.com/openai/codex

## Capabilities

| Capability | Status | How to use | Limits | Source |
| --- | --- | --- | --- | --- |
| Session-scoped scheduling | Unknown | - | - | - |
| Noninteractive scripting | Supported | Use `codex exec` and pass `-` to read the prompt from stdin. | - | - |
| Streaming output | Supported | Use `codex exec --json` for JSONL event streaming. | - | - |
| Structured output | Supported | Use `--json` in exec mode for structured event output. | - | - |
| MCP support | Unknown | - | - | - |
| Hooks or plugins | Unknown | - | - | - |
| Context compression | Unknown | - | - | - |
| Durable session checkpoint | Unknown | - | - | - |
| Subagent spawning | Unknown | - | - | - |
| Tool execution | Unknown | - | - | - |
