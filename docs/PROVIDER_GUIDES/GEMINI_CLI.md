# Gemini CLI

> Generated from `src-tauri/providers.toml` by `cargo run --manifest-path src-tauri/Cargo.toml --bin doc-gen`.

## Surface

- Surface id: `gemini_cli`
- Provider: `gemini`
- Transport: `cli`
- Availability: `experimental`
- Last verified: `2026-03-10`
- Requires Node.js: `No`
- Install channels: npm
- Auth modes: oauth_google_login, api_key
- Upstream docs: https://github.com/google-gemini/gemini-cli

## Capabilities

| Capability | Status | How to use | Limits | Source |
| --- | --- | --- | --- | --- |
| Session-scoped scheduling | Unknown | - | - | - |
| Noninteractive scripting | Supported | Use `gemini -p` for headless runs and append stdin when prompt text should come from the host. | - | - |
| Streaming output | Supported | Use `--output-format stream-json` for newline-delimited streaming events. | - | - |
| Structured output | Supported | Use `--output-format json` or `--output-format stream-json`. | - | - |
| MCP support | Unknown | - | - | - |
| Hooks or plugins | Unknown | - | - | - |
| Context compression | Unknown | - | - | - |
| Durable session checkpoint | Unknown | - | - | - |
| Subagent spawning | Unknown | - | - | - |
| Tool execution | Unknown | - | - | - |
