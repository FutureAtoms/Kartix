## Skills

A skill is a set of local instructions to follow that is stored in a `SKILL.md` file. Below is the list of skills available in this repository.

### Available skills

- `macos-native-app-qa`: Native macOS desktop QA using AppleScript/System Events for interaction, logs/test hooks/SQLite/files for assertions, and screenshots as evidence. File: `/Users/abhilashchadhar/uncloud/taurminal/.agents/skills/macos-native-app-qa/SKILL.md`
- `playwright`: Browser automation from the terminal with `playwright-cli` for navigation, form filling, snapshots, screenshots, data extraction, and UI-flow debugging. File: `/Users/abhilashchadhar/uncloud/taurminal/.agents/skills/playwright/SKILL.md`
- `playwright-interactive`: Persistent Playwright + `js_repl` workflow for iterative web and Electron debugging with functional and visual QA. File: `/Users/abhilashchadhar/uncloud/taurminal/.agents/skills/playwright-interactive/SKILL.md`

### How to use skills

- If the user names a skill or the task clearly matches a skill description, use that skill for the turn.
- Open the skill's `SKILL.md` and read only enough to follow the workflow.
- Load `references/` files only when they are needed.
- Prefer project-local skill files in `.agents/skills` over user-scoped copies in `~/.codex/skills` for this repo.
