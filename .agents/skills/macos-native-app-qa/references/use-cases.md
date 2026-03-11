# Use Cases for macOS Native App QA

Use this file when you need a concrete scenario list for what this skill can verify.

## 1. Application lifecycle

- launch a native app and prove the main window appears
- bring an existing app instance to the foreground
- verify graceful quit from menu or shortcut
- relaunch and verify persisted state is restored
- verify crash or abnormal-exit recovery behavior through logs and state files

## 2. Menu and command flows

- open preferences, about, settings, help, or diagnostics from the app menu
- trigger toolbar or menu commands and prove they change app state
- verify keyboard shortcuts invoke the correct native action
- verify menu items enable or disable under the right conditions

## 3. Dialogs, sheets, and permissions

- verify native confirmation dialogs appear
- verify destructive actions require confirmation
- handle file-open and save dialogs
- verify onboarding or permission guidance dialogs render
- document blocked flows when macOS permissions are missing

## 4. Settings and persistence

- verify a setting changes a config file or SQLite row
- verify settings survive relaunch
- verify invalid inputs are rejected and state is unchanged
- verify reset-to-default actions clear the right persisted state

## 5. Workspace and multi-window apps

- verify a new window, tab, or workspace appears
- verify switching tabs or windows changes the visible state
- verify closing a pane or tab updates stored layout
- verify window layout persists across relaunch

## 6. Data-backed desktop apps

- verify a record insert, update, or delete through SQLite
- verify importing a file creates the expected DB rows
- verify exporting data creates the expected file
- verify search or filter actions change persisted query or view state

## 7. Terminal and canvas-heavy apps

- verify native menus, tab creation, settings, and provider panels in a Tauri or Electron app
- verify terminal-adjacent state through logs, PTY transcripts, or SQLite rather than pixels
- verify agent/provider detection through logs and stored state, not just badge color

## 8. AI and agent surfaces

- verify a provider settings panel opens and shows expected status
- verify a detection or refresh action updates logs or DB state
- verify agent panel launch, mode switch, or connection status transitions
- verify assistant output buffering or history persistence through logs and storage

## 9. Packaged-app smoke tests

- verify a signed or packaged `.app` launches from Finder or shell
- verify first-run initialization creates the expected support directories
- verify bundled logs and DB paths are created
- verify updater or post-install flows open the right UI

## 10. Regression checks after code changes

- rerun a known scenario and compare logs or DB state to expected output
- prove a bugfix by reproducing the old flow and showing corrected state
- capture fresh screenshots and artifacts for release notes or QA signoff

## 11. When this skill is the wrong tool

Do not default to this skill when:

- the app is really just a browser flow with stable DOM selectors
- you need full OCR-driven desktop automation
- you need Windows or Linux desktop automation
- you only need component-level unit tests, not end-to-end verification

In those cases:

- use `$playwright` or `$playwright-interactive` for browser surfaces
- use app-specific test frameworks for unit or integration coverage
- consider external tools from `landscape.md` if AppleScript and `System Events` are not enough
