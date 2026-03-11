# Claude Agent SDK

> Generated from `src-tauri/providers.toml` by `cargo run --manifest-path src-tauri/Cargo.toml --bin doc-gen`.

## Surface

- Surface id: `claude_agent_sdk`
- Provider: `claude`
- Transport: `sdk`
- Availability: `planned`
- Last verified: `2026-03-09`
- Requires Node.js: `Yes`
- Install channels: npm
- Auth modes: api_key
- Upstream docs: https://platform.claude.com/docs/en/agent-sdk/overview

## Capabilities

| Capability | Status | How to use | Limits | Source |
| --- | --- | --- | --- | --- |
| Session-scoped scheduling | Unknown | - | - | - |
| Noninteractive scripting | Unknown | - | - | - |
| Streaming output | Unknown | - | - | - |
| Structured output | Unknown | - | - | - |
| MCP support | Unknown | - | - | - |
| Hooks or plugins | Supported | Expose provider hooks and agent lifecycle callbacks through the SDK bridge. | - | [link](https://platform.claude.com/docs/en/agent-sdk/overview) |
| Context compression | Unknown | - | - | - |
| Durable session checkpoint | Unknown | - | - | - |
| Subagent spawning | Supported | Use the Agent tool to spawn specialized subagents. | - | [link](https://platform.claude.com/docs/en/agent-sdk/overview) |
| Tool execution | Supported | Built-in Read/Write/Edit/Bash/Glob/Grep style tools exposed through the SDK. | - | [link](https://platform.claude.com/docs/en/agent-sdk/overview) |
