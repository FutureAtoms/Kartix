// src-tauri/src/logging/audit.rs
//
// Structured audit event logging for security-sensitive operations.
//
// All audit events are emitted via the `tracing` framework with the
// `audit = true` field, making them filterable in log output and
// searchable in log files.

use std::path::Path;

use crate::logging::redaction::redact_paths;

// ---------------------------------------------------------------------------
// Audit event types
// ---------------------------------------------------------------------------

/// Category of audit event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditEventKind {
    /// A sidecar process was spawned.
    SidecarSpawn,
    /// A sidecar process was terminated.
    SidecarTerminate,
    /// A secret was read from the OS keychain.
    KeychainRead,
    /// A secret was written to the OS keychain.
    KeychainWrite,
    /// A secret was deleted from the OS keychain.
    KeychainDelete,
    /// An agent detection cycle was invoked.
    AgentDetection,
    /// An agent invocation (CLI interaction) occurred.
    AgentInvocation,
    /// A PTY session was created.
    PtySessionCreate,
    /// A PTY session was closed.
    PtySessionClose,
}

impl std::fmt::Display for AuditEventKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let label = match self {
            Self::SidecarSpawn => "sidecar_spawn",
            Self::SidecarTerminate => "sidecar_terminate",
            Self::KeychainRead => "keychain_read",
            Self::KeychainWrite => "keychain_write",
            Self::KeychainDelete => "keychain_delete",
            Self::AgentDetection => "agent_detection",
            Self::AgentInvocation => "agent_invocation",
            Self::PtySessionCreate => "pty_session_create",
            Self::PtySessionClose => "pty_session_close",
        };
        write!(f, "{label}")
    }
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Emit an audit event for a sidecar spawn.
///
/// The binary path is redacted (home dir replaced with `~`) before logging.
pub fn audit_sidecar_spawn(surface_id: &str, binary_path: &Path, args: &[String]) {
    let redacted_path = redact_paths(&binary_path.display().to_string());
    let arg_count = args.len();
    tracing::info!(
        audit = true,
        event = %AuditEventKind::SidecarSpawn,
        surface_id = %surface_id,
        binary_path = %redacted_path,
        arg_count = arg_count,
        "sidecar process spawned"
    );
}

/// Emit an audit event for a sidecar termination.
pub fn audit_sidecar_terminate(surface_id: &str) {
    tracing::info!(
        audit = true,
        event = %AuditEventKind::SidecarTerminate,
        surface_id = %surface_id,
        "sidecar process terminated"
    );
}

/// Emit an audit event for a keychain read operation.
///
/// The key name is logged; the value is never logged.
pub fn audit_keychain_read(service: &str, key: &str, success: bool) {
    tracing::info!(
        audit = true,
        event = %AuditEventKind::KeychainRead,
        service = %service,
        key = %key,
        success = success,
        "keychain secret read"
    );
}

/// Emit an audit event for a keychain write operation.
pub fn audit_keychain_write(service: &str, key: &str, success: bool) {
    tracing::info!(
        audit = true,
        event = %AuditEventKind::KeychainWrite,
        service = %service,
        key = %key,
        success = success,
        "keychain secret written"
    );
}

/// Emit an audit event for a keychain delete operation.
pub fn audit_keychain_delete(service: &str, key: &str, success: bool) {
    tracing::info!(
        audit = true,
        event = %AuditEventKind::KeychainDelete,
        service = %service,
        key = %key,
        success = success,
        "keychain secret deleted"
    );
}

/// Emit an audit event for an agent detection cycle.
pub fn audit_agent_detection(cli_id: &str, found: bool) {
    tracing::info!(
        audit = true,
        event = %AuditEventKind::AgentDetection,
        cli_id = %cli_id,
        found = found,
        "agent CLI detection completed"
    );
}

/// Emit an audit event for an agent invocation.
pub fn audit_agent_invocation(surface_id: &str, action: &str) {
    tracing::info!(
        audit = true,
        event = %AuditEventKind::AgentInvocation,
        surface_id = %surface_id,
        action = %action,
        "agent invoked"
    );
}

/// Emit an audit event for PTY session creation.
pub fn audit_pty_session_create(session_id: &str) {
    tracing::info!(
        audit = true,
        event = %AuditEventKind::PtySessionCreate,
        session_id = %session_id,
        "PTY session created"
    );
}

/// Emit an audit event for PTY session close.
pub fn audit_pty_session_close(session_id: &str) {
    tracing::info!(
        audit = true,
        event = %AuditEventKind::PtySessionClose,
        session_id = %session_id,
        "PTY session closed"
    );
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audit_event_kind_display() {
        assert_eq!(AuditEventKind::SidecarSpawn.to_string(), "sidecar_spawn");
        assert_eq!(
            AuditEventKind::SidecarTerminate.to_string(),
            "sidecar_terminate"
        );
        assert_eq!(AuditEventKind::KeychainRead.to_string(), "keychain_read");
        assert_eq!(AuditEventKind::KeychainWrite.to_string(), "keychain_write");
        assert_eq!(
            AuditEventKind::KeychainDelete.to_string(),
            "keychain_delete"
        );
        assert_eq!(
            AuditEventKind::AgentDetection.to_string(),
            "agent_detection"
        );
        assert_eq!(
            AuditEventKind::AgentInvocation.to_string(),
            "agent_invocation"
        );
        assert_eq!(
            AuditEventKind::PtySessionCreate.to_string(),
            "pty_session_create"
        );
        assert_eq!(
            AuditEventKind::PtySessionClose.to_string(),
            "pty_session_close"
        );
    }

    #[test]
    fn all_event_kinds_are_distinct() {
        let kinds = [
            AuditEventKind::SidecarSpawn,
            AuditEventKind::SidecarTerminate,
            AuditEventKind::KeychainRead,
            AuditEventKind::KeychainWrite,
            AuditEventKind::KeychainDelete,
            AuditEventKind::AgentDetection,
            AuditEventKind::AgentInvocation,
            AuditEventKind::PtySessionCreate,
            AuditEventKind::PtySessionClose,
        ];
        // Verify all display strings are unique
        let display_strings: Vec<String> = kinds.iter().map(|k| k.to_string()).collect();
        let unique: std::collections::HashSet<&str> =
            display_strings.iter().map(|s| s.as_str()).collect();
        assert_eq!(
            unique.len(),
            kinds.len(),
            "all audit event kinds must have unique display names"
        );
    }

    // NOTE: We don't test the actual tracing calls here since they require
    // a subscriber to be installed. The audit functions are thin wrappers
    // around tracing::info! calls and are verified by inspecting log output
    // during integration testing.

    #[test]
    fn audit_functions_do_not_panic() {
        // These should not panic even without a tracing subscriber
        audit_sidecar_spawn("test_cli", Path::new("/usr/bin/test"), &["--help".into()]);
        audit_sidecar_terminate("test_cli");
        audit_keychain_read("com.test", "api_key", true);
        audit_keychain_write("com.test", "api_key", true);
        audit_keychain_delete("com.test", "api_key", true);
        audit_agent_detection("claude_code_cli", true);
        audit_agent_invocation("claude_code_cli", "prompt");
        audit_pty_session_create("session-123");
        audit_pty_session_close("session-123");
    }
}
