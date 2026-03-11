# Security Policy

## Supported Versions

Kartix is pre-1.0. Security fixes are handled on the latest `main` branch state and the newest published alpha builds.

Older snapshots, local forks, and stale generated artifacts are not treated as supported release lines.

## Reporting a Vulnerability

Please do not open a public issue for a suspected security problem.

Preferred path:

1. Use GitHub Security Advisories for the repository when available.
2. If private advisory reporting is not enabled yet, contact the repository owner privately first and wait for coordination before public disclosure.

Include:

- affected version, branch, or commit
- operating system
- reproduction steps
- impact assessment
- any logs, screenshots, or proof-of-concept details needed to validate the issue

## Scope Notes

Useful reports include:

- command execution or environment isolation flaws
- unsafe provider invocation paths
- secret storage or redaction failures
- PTY/session escape issues
- privilege, file access, or persistence bugs

Out of scope for security reporting:

- missing planned features
- unsupported platform parity gaps
- local configuration mistakes without a product vulnerability

## Disclosure

Kartix follows coordinated disclosure. Public details should wait until a fix or mitigation is available.
