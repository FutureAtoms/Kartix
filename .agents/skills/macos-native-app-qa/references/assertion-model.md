# Assertion Model for Native macOS App QA

This skill uses a stricter proof model than "I clicked it and saw it."

## Core rule

Every scenario should be described in four parts:

1. `Claim`
   What the user wants proven.
2. `Action`
   The real interaction path through the app.
3. `Assertion source`
   The authoritative source of truth for the claim.
4. `Evidence`
   Saved artifacts that support the result.

## Preferred assertion sources

From strongest to weakest:

1. explicit test hook or debug command
2. SQLite or structured on-disk state
3. logs with stable markers
4. output files created by the app
5. process state
6. screenshot-only visual inference

Use screenshot-only inference only for visible-only questions such as:

- did a window appear
- did a menu open
- did a dialog render

Do not use screenshot-only inference for:

- whether a setting persisted
- whether a provider detection result was saved
- whether a terminal command actually executed correctly
- whether a background task really started

## Good proof patterns

### Settings toggle

- Action: open settings, toggle checkbox, close settings
- Assertion: config file or SQLite row changed
- Evidence: screenshot of toggled state plus copied config/DB result

### Native launch smoke test

- Action: launch app and focus window
- Assertion: app process exists and startup log markers are present
- Evidence: screenshot of launched app plus process list and copied log

### Terminal-style app action

- Action: trigger tab creation or menu action through UI
- Assertion: DB row, layout state, or app log confirms it
- Evidence: screenshot of visible tab plus query result or log line

## Failure categories

Report failures precisely:

- `interaction-failed`
  The AppleScript, `System Events`, or CGEvent step could not complete.
- `assertion-failed`
  The app did something, but the authoritative state was wrong.
- `evidence-missing`
  The action and assertion may have worked, but artifacts were not saved.
- `blocked`
  Permissions, missing app, missing log path, or missing DB path prevented proof.

## Recording verdicts

Use:

- `pass`
- `pass with caveats`
- `fail`
- `blocked`

A pass statement should always contain:

- the action performed
- the assertion source that passed
- the path to evidence artifacts

Use "pass with caveats" when the non-visual assertion succeeded but some evidence or control surface was degraded (e.g., screenshot blocked by Screen Recording, CGEvent used instead of System Events). State what was limited.

Examples:

`PASS: Opened Settings through the app menu, verified app_state row count increased in kartix.db, evidence saved in output/native-app-qa/20260310-120000`

`PASS with caveats: Opened Settings via CGEvent Cmd+comma (System Events blocked), verified config file updated, screenshot blocked by Screen Recording permissions. Evidence saved in output/native-app-qa/20260310-120500`
