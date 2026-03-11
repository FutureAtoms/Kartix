# macOS Native Automation Landscape

Use this file when you need to decide whether plain AppleScript or `System Events` is enough, or whether an external open-source tool is justified.

## Default recommendation for this skill

For native macOS app QA in a Codex terminal session, the best default stack is:

1. built-in `osascript`
2. `System Events` for Accessibility-driven interaction
3. app logs, test hooks, files, or SQLite for assertions
4. `screencapture` for evidence

Why:

- zero extra runtime dependency
- works directly from the terminal
- deterministic enough for scripted launch, menu, button, and keystroke flows
- pairs naturally with non-visual assertion sources

Use external tools only when the built-in stack is not enough.

## Built-in foundations

These are not open-source projects, but they are the native primitives the rest of the ecosystem builds on.

### osascript

- Docs: https://keith.github.io/xcode-man-pages/osascript.1.html
- What it does: built-in macOS CLI for AppleScript and JXA execution
- Why it matters: the simplest zero-dependency execution surface for desktop automation from the terminal

### System Events UI scripting

- Docs: https://developer.apple.com/library/archive/documentation/LanguagesUtilities/Conceptual/MacAutomationScriptingGuide/AutomatetheUserInterface.html
- What it does: Accessibility-backed UI scripting for apps without rich AppleScript dictionaries
- Why it matters: best default way to click menus, buttons, dialogs, and text fields from the shell

## Open-source CLIs and local automation tools

### cliclick

- Repo: https://github.com/BlueM/cliclick
- What it does: command-line mouse and keyboard automation for macOS
- When useful: fallback for coordinate-based input when Accessibility labels are missing or brittle
- Why not the default: coordinate-based flows are less stable than AppleScript or `System Events`

### Hammerspoon

- Repo: https://github.com/Hammerspoon/hammerspoon
- Docs: https://www.hammerspoon.org/docs/hs.osascript.html
- What it does: macOS automation platform built on Lua and Accessibility/system APIs
- When useful: persistent local automation, hotkeys, window management, custom automation daemons
- Why not the default: heavier and more environment-specific than one-shot `osascript`-driven QA

### macapptree

- Repo: https://github.com/MacPaw/macapptree
- What it does: dumps macOS Accessibility trees as structured data and can capture annotated screenshots
- When useful: discovering stable native UI selectors and inspecting AX state for assertions
- Why relevant: one of the best open-source complements to AppleScript when `System Events` alone is too opaque

### MacosUseSDK

- Repo: https://github.com/mediar-ai/MacosUseSDK
- What it does: Swift toolkit for traversing the macOS Accessibility tree and simulating input
- When useful: building a custom native automation helper with stronger AX semantics
- Why not the default: this skill is designed to work from the shell without compiling a custom helper

## Open-source MCP and agent-style macOS automation servers

### macos-automator-mcp

- Repo: https://github.com/steipete/macos-automator-mcp
- What it does: MCP server for AppleScript and JXA execution on macOS
- Why relevant: closest direct MCP analog to this skill's built-in AppleScript flow
- Use when: you need MCP transport or want a reusable AppleScript/JXA automation server

### applescript-mcp

- Repo: https://github.com/joshrutkowski/applescript-mcp
- What it does: AppleScript-focused MCP server for macOS automation
- Why relevant: simple AppleScript execution model that maps cleanly to app scripting and `System Events`

### peakmojo/applescript-mcp

- Repo: https://github.com/peakmojo/applescript-mcp
- What it does: another AppleScript MCP server for controlling macOS apps
- Why relevant: shows the ecosystem pattern of wrapping AppleScript as a tool surface

### XcodeMCP

- Repo: https://github.com/lapfelix/xcodemcp
- What it does: Xcode automation through JXA plus build/test/log analysis
- Why relevant: strong example of combining native app control with build/test/log assertions
- Use when: the app-under-test flow is specifically Xcode-driven

### Peekaboo

- Repo: https://github.com/steipete/Peekaboo
- What it does: macOS screenshot and GUI automation tooling, with MCP integration
- Why relevant: strong evidence and screenshot layer when you need more than raw `screencapture`
- Use when: you need better visual inspection, dialog handling, or GUI observation than plain AppleScript

### macos-ui-automation-mcp

- Repo: https://github.com/mb-dev/macos-ui-automation-mcp
- What it does: Accessibility-based macOS UI automation server
- Why relevant: useful alternative when AppleScript support is weak but AX access is good
- Use when: AX tree traversal and native UI automation matter more than app scripting

### AutoMac MCP

- Repo: https://github.com/digithree/automac-mcp
- What it does: combines screenshots, OCR, Accessibility, and AppleScript subprocess calls
- Why relevant: shows the current "agentic desktop control" direction
- Use when: you need OCR or multimodal desktop automation, not just deterministic QA

## Script and language references

### JXA Cookbook

- Repo: https://github.com/JXA-Cookbook/JXA-Cookbook
- What it does: example-driven reference for JavaScript for Automation
- Why relevant: useful when AppleScript syntax is awkward and JXA is the better fit for `osascript -l JavaScript`

### py-applescript

- Repo: https://github.com/rdhyee/py-applescript
- What it does: Python wrapper over AppleScript execution
- Why relevant: useful if you need persistent script state or Python-based automation helpers

## Open-source assertion helpers

### mcp-sqlite

- Repo: https://github.com/panasenco/mcp-sqlite
- What it does: SQLite MCP server
- Why relevant: direct DB assertions for apps that persist state in SQLite

### log_analyzer_mcp

- Repo: https://github.com/djm81/log_analyzer_mcp
- What it does: log analysis toolkit and MCP server
- Why relevant: useful pattern for log-backed verification and failure triage

## How this skill uses the landscape

The workflow in `SKILL.md` intentionally starts with the smallest reliable stack:

1. `osascript`
2. `System Events`
3. filesystem, logs, DB, test hooks
4. screenshots

Escalate only when necessary:

- use `cliclick` if you truly need coordinate input
- use `macapptree` if you need a better Accessibility-tree inspection surface
- use `Peekaboo` or `macos-ui-automation-mcp` when Accessibility or screenshot workflows need more power
- use AppleScript/JXA MCP servers when the user explicitly wants an MCP-based tool surface

This keeps verification local, scriptable, and low-friction.
