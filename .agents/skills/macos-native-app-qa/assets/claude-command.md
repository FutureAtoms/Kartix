# /native-app-qa

Use the installed `macos-native-app-qa` skill as the primary workflow for this task.

Task: $ARGUMENTS

Requirements:

- verify a native macOS app end to end, not just visually
- drive the app with AppleScript or `System Events`
- assert behavior through logs, test hooks, files, SQLite, or process state
- capture screenshot evidence when possible
- report `pass`, `fail`, or `blocked` with artifact paths
- if the task is mostly browser DOM work, say so and switch to Playwright-oriented workflows instead of forcing native-app QA
