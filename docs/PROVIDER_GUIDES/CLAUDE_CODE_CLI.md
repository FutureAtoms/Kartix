# Claude Code (CLI)

> Generated from `src-tauri/providers.toml` by `cargo run --manifest-path src-tauri/Cargo.toml --bin doc-gen`.

## Surface

- Surface id: `claude_code_cli`
- Provider: `claude`
- Transport: `cli`
- Availability: `experimental`
- Last verified: `2026-03-10`
- Requires Node.js: `No`
- Install channels: native_installer, npm_legacy
- Auth modes: oauth_claude_login
- Upstream docs: https://code.claude.com/docs

## Capabilities

| Capability | Status | How to use | Limits | Source |
| --- | --- | --- | --- | --- |
| Session-scoped scheduling | Supported (since 1.0) | /loop for recurring prompts; CronCreate/CronList/CronDelete for cron-style tasks | Session-scoped only, 3-day expiry, low-priority with jitter. Does not survive restart. | [link](https://code.claude.com/docs/en/scheduled-tasks) |
| Noninteractive scripting | Supported | Use `claude -p` for headless runs; combine with stdin for prompt text. | - | - |
| Streaming output | Supported | Use `--verbose --output-format stream-json` for newline-delimited streaming events. | - | - |
| Structured output | Supported | Use `--output-format json` or `--output-format stream-json` in print mode. | - | - |
| MCP support | Unknown | - | - | - |
| Hooks or plugins | Unknown | - | - | - |
| Context compression | Unknown | - | - | - |
| Durable session checkpoint | Unknown | - | - | - |
| Subagent spawning | Unknown | - | - | - |
| Tool execution | Unknown | - | - | - |
