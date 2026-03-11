// src-tauri/src/transport/shell_integration.rs
//
// Observes PTY output for OSC 133 (shell integration) escape sequences and
// OSC 7 (working directory) reports, emitting Tauri side-channel events
// without modifying the data stream.
//
// Sequence reference:
//   OSC 133 ; A BEL  — prompt start
//   OSC 133 ; B BEL  — command start (user pressed enter)
//   OSC 133 ; C BEL  — command output start
//   OSC 133 ; D [; exit_code] BEL  — command end (with optional exit code)
//   OSC 7 ; file://hostname/path BEL  — current working directory
//
// The parser is a lightweight state machine that scans every byte produced
// by the PTY.  It does NOT strip or alter the stream — xterm.js needs
// the raw sequences for its own shell integration support.

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::commands::AppState;

// ---------------------------------------------------------------------------
// Event payloads
// ---------------------------------------------------------------------------

/// Emitted as `shell-prompt` when the shell prints a new prompt.
#[derive(Debug, Clone, Serialize)]
pub struct ShellPromptEvent {
    pub session_id: String,
}

/// Emitted as `shell-command-start` when the shell begins running a command.
#[derive(Debug, Clone, Serialize)]
pub struct ShellCommandStartEvent {
    pub session_id: String,
}

/// Emitted as `shell-command-end` when a command finishes.
#[derive(Debug, Clone, Serialize)]
pub struct ShellCommandEndEvent {
    pub session_id: String,
    /// The exit code reported by the shell, if present.
    pub exit_code: Option<i32>,
}

/// Emitted as `shell-cwd-change` when the working directory changes.
#[derive(Debug, Clone, Serialize)]
pub struct ShellCwdChangeEvent {
    pub session_id: String,
    /// The new working directory path.
    pub cwd: String,
}

// ---------------------------------------------------------------------------
// Parsed events (internal representation)
// ---------------------------------------------------------------------------

/// Events extracted from the byte stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShellEvent {
    /// Prompt start (OSC 133;A).
    PromptStart,
    /// Command start (OSC 133;B).
    CommandStart { command_text: Option<String> },
    /// Command output start (OSC 133;C).
    OutputStart,
    /// Command end with optional exit code (OSC 133;D;N).
    /// `command_text` stays `None` on the raw event; the parser exposes the
    /// captured prompt-to-enter text through `take_pending_command()`.
    CommandEnd {
        exit_code: Option<i32>,
        command_text: Option<String>,
    },
    /// Working directory change (OSC 7).
    CwdChange { path: String },
}

// ---------------------------------------------------------------------------
// Parser state machine
// ---------------------------------------------------------------------------

/// Maximum bytes we accumulate inside an OSC payload before giving up.
/// This keeps memory bounded even when confronted with malformed data.
const MAX_OSC_LEN: usize = 4096;

/// Internal parser state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// Scanning normal output, looking for ESC (0x1b).
    Ground,
    /// Saw ESC, expecting `]` to enter OSC.
    Escape,
    /// Inside an OSC payload, accumulating bytes until BEL (0x07) or ST.
    OscPayload,
    /// Inside an OSC payload, saw ESC — next byte may be `\\` (ST terminator).
    OscEscapeSt,
}

/// Per-session OSC 133 / OSC 7 parser with command text capture.
///
/// Create one instance per session and feed it every byte chunk read from
/// the PTY.  Call [`ShellIntegrationParser::parse`] which returns any
/// [`ShellEvent`]s found.
///
/// The parser also captures command text: printable bytes echoed between
/// PromptStart (A) and CommandStart (B) are buffered.  After a CommandEnd
/// event, call [`ShellIntegrationParser::take_pending_command`] to retrieve
/// the captured text.
#[derive(Debug)]
pub struct ShellIntegrationParser {
    state: State,
    /// Accumulated OSC payload bytes (between `ESC ]` and BEL / ST).
    buf: Vec<u8>,
    /// True while capturing echoed command text between A and B.
    capturing_command: bool,
    /// Buffer for command text being captured.
    capture_buf: Vec<u8>,
    /// Captured command text ready to be consumed after CommandEnd.
    pending_command: Option<String>,
}

impl ShellIntegrationParser {
    /// Create a new parser in the ground state.
    pub fn new() -> Self {
        Self {
            state: State::Ground,
            buf: Vec::with_capacity(128),
            capturing_command: false,
            capture_buf: Vec::with_capacity(256),
            pending_command: None,
        }
    }

    /// Take the pending command text captured between the most recent
    /// PromptStart and CommandStart.  Returns `None` if no text was
    /// captured or if it was already taken.
    pub fn take_pending_command(&mut self) -> Option<String> {
        self.pending_command.take()
    }

    fn push_event(&mut self, events: &mut Vec<ShellEvent>, event: ShellEvent) {
        match &event {
            ShellEvent::PromptStart => {
                self.capturing_command = true;
                self.capture_buf.clear();
            }
            ShellEvent::CommandStart { command_text } => {
                let fallback_text = String::from_utf8_lossy(&self.capture_buf)
                    .trim()
                    .to_string();
                self.pending_command = command_text
                    .as_ref()
                    .map(|text| text.trim().to_string())
                    .filter(|text| !text.is_empty())
                    .or(if fallback_text.is_empty() {
                        None
                    } else {
                        Some(fallback_text)
                    });
                self.capturing_command = false;
                self.capture_buf.clear();
            }
            _ => {}
        }

        events.push(event);
    }

    /// Scan `data` for OSC 133 / OSC 7 sequences, returning any events found.
    ///
    /// The input data is **not** modified — this is purely observational.
    pub fn parse(&mut self, data: &[u8]) -> Vec<ShellEvent> {
        let mut events = Vec::new();

        for &byte in data {
            match self.state {
                State::Ground => {
                    if byte == 0x1b {
                        self.state = State::Escape;
                    } else if self.capturing_command && byte >= 0x20 {
                        // Buffer printable bytes (>= space) echoed between
                        // PromptStart and CommandStart as the command text.
                        self.capture_buf.push(byte);
                    }
                    // Any other byte: stay in Ground.
                }

                State::Escape => {
                    if byte == b']' {
                        // ESC ] — entering OSC payload.
                        self.state = State::OscPayload;
                        self.buf.clear();
                    } else {
                        // Not an OSC introducer — back to ground.
                        self.state = State::Ground;
                    }
                }

                State::OscPayload => {
                    if byte == 0x07 {
                        // BEL terminates the OSC.
                        if let Some(ev) = Self::decode_osc(&self.buf) {
                            self.push_event(&mut events, ev);
                        }
                        self.buf.clear();
                        self.state = State::Ground;
                    } else if byte == 0x1b {
                        // Could be the start of ST (ESC \).
                        self.state = State::OscEscapeSt;
                    } else if self.buf.len() < MAX_OSC_LEN {
                        self.buf.push(byte);
                    } else {
                        // Payload too long — discard and return to ground.
                        self.buf.clear();
                        self.state = State::Ground;
                    }
                }

                State::OscEscapeSt => {
                    if byte == b'\\' {
                        // ESC \ — ST terminates the OSC.
                        if let Some(ev) = Self::decode_osc(&self.buf) {
                            self.push_event(&mut events, ev);
                        }
                        self.buf.clear();
                        self.state = State::Ground;
                    } else {
                        // False alarm — the ESC was part of the payload or
                        // starts a new sequence.  Drop the OSC we were
                        // accumulating and restart from this byte.
                        self.buf.clear();
                        if byte == b']' {
                            // New OSC starting.
                            self.state = State::OscPayload;
                        } else {
                            self.state = State::Ground;
                        }
                    }
                }
            }
        }

        events
    }

    /// Attempt to interpret a completed OSC payload.
    fn decode_osc(payload: &[u8]) -> Option<ShellEvent> {
        // OSC payloads start with a numeric code, optionally followed by `;`
        // and parameters.  We care about:
        //   133;A   133;B   133;C   133;D[;exit_code]
        //   7;file://host/path

        // Find the first `;` to split code from the rest.
        let semi = payload.iter().position(|&b| b == b';');
        let (code_bytes, rest) = match semi {
            Some(pos) => (&payload[..pos], &payload[pos + 1..]),
            None => (payload, &[] as &[u8]),
        };

        let code_str = std::str::from_utf8(code_bytes).ok()?;

        match code_str {
            "133" => Self::decode_osc133(rest),
            "7" => Self::decode_osc7(rest),
            _ => None,
        }
    }

    /// Decode OSC 133 sub-commands.
    fn decode_osc133(params: &[u8]) -> Option<ShellEvent> {
        // params is everything after "133;", e.g. "A", "D;0", "D;127".
        if params.is_empty() {
            return None;
        }

        let sub = params[0];
        match sub {
            b'A' => Some(ShellEvent::PromptStart),
            b'B' => {
                let command_text = if params.len() > 1 && params[1] == b';' {
                    std::str::from_utf8(&params[2..])
                        .ok()
                        .map(str::trim)
                        .filter(|text| !text.is_empty())
                        .map(ToOwned::to_owned)
                } else {
                    None
                };
                Some(ShellEvent::CommandStart { command_text })
            }
            b'C' => Some(ShellEvent::OutputStart),
            b'D' => {
                // Optional exit code after ";".
                let exit_code = if params.len() > 1 && params[1] == b';' {
                    std::str::from_utf8(&params[2..])
                        .ok()
                        .and_then(|s| s.parse::<i32>().ok())
                } else {
                    None
                };
                Some(ShellEvent::CommandEnd {
                    exit_code,
                    command_text: None,
                })
            }
            _ => None,
        }
    }

    /// Decode OSC 7 (working directory).  Expected format:
    /// `file://hostname/path` or just `/path`.
    fn decode_osc7(params: &[u8]) -> Option<ShellEvent> {
        let s = std::str::from_utf8(params).ok()?;
        let path = if let Some(rest) = s.strip_prefix("file://") {
            // Skip the hostname (everything up to the next `/`).
            // If there is no `/`, there is no path component.
            let slash = rest.find('/')?;
            &rest[slash..]
        } else {
            s
        };

        if path.is_empty() {
            return None;
        }

        // Percent-decode the path (shells encode spaces etc.).
        let decoded = percent_decode(path);
        Some(ShellEvent::CwdChange { path: decoded })
    }
}

impl Default for ShellIntegrationParser {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Percent-decoding helper (avoids adding a dependency for this one use)
// ---------------------------------------------------------------------------

/// Decode `%XX` sequences in a path string.
fn percent_decode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4 | lo) as char);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Tauri event emission
// ---------------------------------------------------------------------------

/// Scan a chunk of PTY output and emit Tauri events for any shell integration
/// sequences found.  Called from the PTY bridge on every output chunk.
pub fn emit_shell_events(
    app_handle: &AppHandle,
    session_id: &str,
    parser: &mut ShellIntegrationParser,
    data: &[u8],
) {
    let events = parser.parse(data);

    for event in events {
        match event {
            ShellEvent::PromptStart => {
                tracing::debug!(session_id = %session_id, "shell prompt start (OSC 133;A)");
                let payload = ShellPromptEvent {
                    session_id: session_id.to_string(),
                };
                let event_name = format!("shell-prompt-{}", session_id);
                if let Err(e) = app_handle.emit(&event_name, &payload) {
                    tracing::warn!(
                        session_id = %session_id,
                        error = %e,
                        "failed to emit shell-prompt event"
                    );
                }
            }
            ShellEvent::CommandStart { .. } => {
                tracing::debug!(session_id = %session_id, "shell command start (OSC 133;B)");
                let payload = ShellCommandStartEvent {
                    session_id: session_id.to_string(),
                };
                let event_name = format!("shell-command-start-{}", session_id);
                if let Err(e) = app_handle.emit(&event_name, &payload) {
                    tracing::warn!(
                        session_id = %session_id,
                        error = %e,
                        "failed to emit shell-command-start event"
                    );
                }
            }
            ShellEvent::OutputStart => {
                tracing::debug!(session_id = %session_id, "shell output start (OSC 133;C)");
            }
            ShellEvent::CommandEnd { exit_code, .. } => {
                let command_text = parser.take_pending_command();
                let redacted_command = command_text
                    .as_deref()
                    .map(crate::logging::redaction::redact_for_log);
                tracing::debug!(
                    session_id = %session_id,
                    exit_code = ?exit_code,
                    command = ?redacted_command,
                    "shell command end (OSC 133;D)"
                );
                let payload = ShellCommandEndEvent {
                    session_id: session_id.to_string(),
                    exit_code,
                };
                let event_name = format!("shell-command-end-{}", session_id);
                if let Err(e) = app_handle.emit(&event_name, &payload) {
                    tracing::warn!(
                        session_id = %session_id,
                        error = %e,
                        "failed to emit shell-command-end event"
                    );
                }

                // Record to the command history database if we captured text.
                if let Some(text) = command_text {
                    record_command_async(app_handle, session_id, &text, exit_code);
                }
            }
            ShellEvent::CwdChange { ref path } => {
                tracing::debug!(
                    session_id = %session_id,
                    path = %path,
                    "shell cwd change (OSC 7)"
                );
                let payload = ShellCwdChangeEvent {
                    session_id: session_id.to_string(),
                    cwd: path.clone(),
                };
                let event_name = format!("shell-cwd-change-{}", session_id);
                if let Err(e) = app_handle.emit(&event_name, &payload) {
                    tracing::warn!(
                        session_id = %session_id,
                        error = %e,
                        "failed to emit shell-cwd-change event"
                    );
                }
            }
        }
    }
}

/// Fire-and-forget helper: record a completed shell command to the history DB.
/// Called from the PTY bridge thread so we spawn onto the async runtime.
fn record_command_async(
    app_handle: &AppHandle,
    session_id: &str,
    command: &str,
    exit_code: Option<i32>,
) {
    let Some(state) = app_handle.try_state::<AppState>() else {
        return;
    };
    let Some(pool) = state.db().cloned() else {
        return;
    };

    // Read the working directory and shell metadata from the live PTY session.
    let session_details = state
        .multiplexer
        .manager()
        .sessions_map()
        .read()
        .get(session_id)
        .map(|session| {
            (
                session.working_dir.to_string_lossy().to_string(),
                session.shell.clone(),
            )
        });

    let sid = session_id.to_string();
    let cmd = command.to_string();
    let ec = exit_code;

    tauri::async_runtime::spawn(async move {
        let observed_at = chrono::Utc::now();
        let working_dir = session_details
            .as_ref()
            .map(|(cwd, _)| cwd.clone())
            .unwrap_or_default();

        if let Some((cwd, shell)) = session_details.as_ref() {
            if let Err(e) = crate::session::history::ensure_session_row(
                &pool,
                &sid,
                cwd,
                Some(shell),
                observed_at,
            )
            .await
            {
                tracing::warn!(
                    session_id = %sid,
                    error = %e,
                    "failed to ensure session metadata before recording history"
                );
            }
        }

        let record = crate::session::history::CommandRecord {
            id: uuid::Uuid::new_v4().to_string(),
            session_id: sid.clone(),
            command: cmd,
            exit_code: ec,
            started_at: observed_at,
            ended_at: Some(observed_at),
            working_dir,
        };
        if let Err(e) = crate::session::history::record_command(&pool, &record).await {
            tracing::warn!(
                session_id = %sid,
                error = %e,
                "failed to record command to history"
            );
        }
    });
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// Helper: feed data through a fresh parser and return events.
    fn parse_fresh(data: &[u8]) -> Vec<ShellEvent> {
        let mut parser = ShellIntegrationParser::new();
        parser.parse(data)
    }

    // -- Prompt detection (OSC 133;A) --

    #[test]
    fn test_prompt_start_bel() {
        let events = parse_fresh(b"\x1b]133;A\x07");
        assert_eq!(events, vec![ShellEvent::PromptStart]);
    }

    #[test]
    fn test_prompt_start_st() {
        let events = parse_fresh(b"\x1b]133;A\x1b\\");
        assert_eq!(events, vec![ShellEvent::PromptStart]);
    }

    // -- Command start (OSC 133;B) --

    #[test]
    fn test_command_start() {
        let events = parse_fresh(b"\x1b]133;B\x07");
        assert_eq!(
            events,
            vec![ShellEvent::CommandStart { command_text: None }]
        );
    }

    #[test]
    fn test_command_start_with_explicit_text() {
        let events = parse_fresh(b"\x1b]133;B;cargo test --lib\x07");
        assert_eq!(
            events,
            vec![ShellEvent::CommandStart {
                command_text: Some("cargo test --lib".to_string()),
            }]
        );
    }

    // -- Output start (OSC 133;C) --

    #[test]
    fn test_output_start() {
        let events = parse_fresh(b"\x1b]133;C\x07");
        assert_eq!(events, vec![ShellEvent::OutputStart]);
    }

    // -- Command end with exit code (OSC 133;D) --

    #[test]
    fn test_command_end_with_exit_code_zero() {
        let events = parse_fresh(b"\x1b]133;D;0\x07");
        assert_eq!(
            events,
            vec![ShellEvent::CommandEnd {
                exit_code: Some(0),
                command_text: None,
            }]
        );
    }

    #[test]
    fn test_command_end_with_exit_code_nonzero() {
        let events = parse_fresh(b"\x1b]133;D;127\x07");
        assert_eq!(
            events,
            vec![ShellEvent::CommandEnd {
                exit_code: Some(127),
                command_text: None,
            }]
        );
    }

    #[test]
    fn test_command_end_without_exit_code() {
        let events = parse_fresh(b"\x1b]133;D\x07");
        assert_eq!(
            events,
            vec![ShellEvent::CommandEnd {
                exit_code: None,
                command_text: None,
            }]
        );
    }

    // -- CWD change (OSC 7) --

    #[test]
    fn test_cwd_change_with_hostname() {
        let events = parse_fresh(b"\x1b]7;file://myhost/Users/alice/code\x07");
        assert_eq!(
            events,
            vec![ShellEvent::CwdChange {
                path: "/Users/alice/code".to_string()
            }]
        );
    }

    #[test]
    fn test_cwd_change_localhost() {
        let events = parse_fresh(b"\x1b]7;file://localhost/home/bob\x07");
        assert_eq!(
            events,
            vec![ShellEvent::CwdChange {
                path: "/home/bob".to_string()
            }]
        );
    }

    #[test]
    fn test_cwd_change_percent_encoded() {
        let events = parse_fresh(b"\x1b]7;file://host/tmp/my%20dir\x07");
        assert_eq!(
            events,
            vec![ShellEvent::CwdChange {
                path: "/tmp/my dir".to_string()
            }]
        );
    }

    #[test]
    fn test_cwd_change_st_terminator() {
        let events = parse_fresh(b"\x1b]7;file://host/home/user\x1b\\");
        assert_eq!(
            events,
            vec![ShellEvent::CwdChange {
                path: "/home/user".to_string()
            }]
        );
    }

    // -- Multiple events in one chunk --

    #[test]
    fn test_multiple_events_in_one_chunk() {
        let mut data = Vec::new();
        data.extend_from_slice(b"\x1b]133;A\x07");
        data.extend_from_slice(b"some prompt text");
        data.extend_from_slice(b"\x1b]133;B\x07");
        data.extend_from_slice(b"ls\r\n");
        data.extend_from_slice(b"\x1b]133;C\x07");
        data.extend_from_slice(b"file1\r\nfile2\r\n");
        data.extend_from_slice(b"\x1b]133;D;0\x07");

        let events = parse_fresh(&data);
        assert_eq!(
            events,
            vec![
                ShellEvent::PromptStart,
                ShellEvent::CommandStart { command_text: None },
                ShellEvent::OutputStart,
                ShellEvent::CommandEnd {
                    exit_code: Some(0),
                    command_text: None,
                },
            ]
        );
    }

    // -- Partial sequences across chunks --

    #[test]
    fn test_partial_sequence_across_chunks() {
        let mut parser = ShellIntegrationParser::new();

        // First chunk: ESC only.
        let events1 = parser.parse(b"\x1b");
        assert!(events1.is_empty());

        // Second chunk: `]133;A` + BEL.
        let events2 = parser.parse(b"]133;A\x07");
        assert_eq!(events2, vec![ShellEvent::PromptStart]);
    }

    #[test]
    fn test_partial_osc_payload_across_chunks() {
        let mut parser = ShellIntegrationParser::new();

        // Split the OSC in the middle of the payload.
        let events1 = parser.parse(b"\x1b]133;");
        assert!(events1.is_empty());

        let events2 = parser.parse(b"D;42\x07");
        assert_eq!(
            events2,
            vec![ShellEvent::CommandEnd {
                exit_code: Some(42),
                command_text: None,
            }]
        );
    }

    #[test]
    fn test_partial_st_across_chunks() {
        let mut parser = ShellIntegrationParser::new();

        // ESC at end of first chunk (inside OSC payload, might be ST).
        let events1 = parser.parse(b"\x1b]133;A\x1b");
        assert!(events1.is_empty());

        // Backslash completes the ST.
        let events2 = parser.parse(b"\\");
        assert_eq!(events2, vec![ShellEvent::PromptStart]);
    }

    // -- Binary data with no sequences --

    #[test]
    fn test_binary_data_no_sequences() {
        let data: Vec<u8> = (0..=255).collect();
        // This blob contains 0x1b at position 27, but the next byte (28 = 0x1c)
        // is not `]`, so the parser should return to Ground without events.
        let events = parse_fresh(&data);
        // The data does contain 0x07 (BEL) at position 7, but since we're in
        // Ground state when we see it, it's ignored.
        assert!(events.is_empty());
    }

    #[test]
    fn test_large_random_data() {
        // Feed a large buffer of non-escape bytes — nothing should match.
        let data = vec![b'A'; 100_000];
        let events = parse_fresh(&data);
        assert!(events.is_empty());
    }

    // -- Edge cases --

    #[test]
    fn test_unknown_osc_code_ignored() {
        let events = parse_fresh(b"\x1b]999;hello\x07");
        assert!(events.is_empty());
    }

    #[test]
    fn test_unknown_osc133_subcommand_ignored() {
        let events = parse_fresh(b"\x1b]133;Z\x07");
        assert!(events.is_empty());
    }

    #[test]
    fn test_empty_osc_payload() {
        let events = parse_fresh(b"\x1b]\x07");
        assert!(events.is_empty());
    }

    #[test]
    fn test_osc7_empty_path() {
        // OSC 7 with just "file://host" (no path) — should be ignored.
        let events = parse_fresh(b"\x1b]7;file://host\x07");
        assert!(events.is_empty());
    }

    #[test]
    fn test_osc_payload_too_long() {
        // Build an OSC with a payload exceeding MAX_OSC_LEN.
        let mut data = Vec::new();
        data.extend_from_slice(b"\x1b]133;A");
        data.extend(vec![b'x'; MAX_OSC_LEN + 1]);
        data.push(0x07);

        let events = parse_fresh(&data);
        // The parser should have abandoned the sequence.
        assert!(events.is_empty());
    }

    #[test]
    fn test_interleaved_normal_and_osc() {
        let data = b"hello\x1b]133;A\x07world\x1b]7;file://h/tmp\x07end";
        let events = parse_fresh(data);
        assert_eq!(
            events,
            vec![
                ShellEvent::PromptStart,
                ShellEvent::CwdChange {
                    path: "/tmp".to_string()
                },
            ]
        );
    }

    #[test]
    fn test_percent_decode() {
        assert_eq!(percent_decode("/a%20b"), "/a b");
        assert_eq!(percent_decode("/no%encoding"), "/no%encoding"); // invalid %en
        assert_eq!(percent_decode("%2F"), "/");
        assert_eq!(percent_decode("plain"), "plain");
    }

    #[test]
    fn test_false_st_in_osc_restarts_ground() {
        // ESC inside an OSC followed by something other than `\` or `]`
        // should abandon the current OSC and return to ground.
        let mut parser = ShellIntegrationParser::new();
        let events = parser.parse(b"\x1b]133;A\x1b[m");
        // The ESC inside the OSC followed by `[` (not `\`) should drop the
        // partial OSC 133;A.
        assert!(events.is_empty());
    }

    #[test]
    fn test_negative_exit_code() {
        let events = parse_fresh(b"\x1b]133;D;-1\x07");
        assert_eq!(
            events,
            vec![ShellEvent::CommandEnd {
                exit_code: Some(-1),
                command_text: None,
            }]
        );
    }

    // -- Command text capture --

    #[test]
    fn test_command_text_capture_basic() {
        let mut parser = ShellIntegrationParser::new();

        // prompt → user types "ls -la" → Enter → output → end
        let mut data = Vec::new();
        data.extend_from_slice(b"\x1b]133;A\x07");
        data.extend_from_slice(b"ls -la");
        data.extend_from_slice(b"\x1b]133;B\x07");
        data.extend_from_slice(b"\x1b]133;C\x07");
        data.extend_from_slice(b"total 42\r\n");
        data.extend_from_slice(b"\x1b]133;D;0\x07");

        let events = parser.parse(&data);
        assert_eq!(events.len(), 4);

        let cmd = parser.take_pending_command();
        assert_eq!(cmd, Some("ls -la".to_string()));
        assert_eq!(parser.take_pending_command(), None);
    }

    #[test]
    fn test_command_text_capture_across_chunks() {
        let mut parser = ShellIntegrationParser::new();

        parser.parse(b"\x1b]133;A\x07");
        parser.parse(b"git ");
        parser.parse(b"status\x1b]133;B\x07");
        parser.parse(b"\x1b]133;C\x07On branch main\r\n\x1b]133;D;0\x07");

        let cmd = parser.take_pending_command();
        assert_eq!(cmd, Some("git status".to_string()));
    }

    #[test]
    fn test_command_text_empty_command() {
        let mut parser = ShellIntegrationParser::new();

        let mut data = Vec::new();
        data.extend_from_slice(b"\x1b]133;A\x07");
        data.extend_from_slice(b"\x1b]133;B\x07");
        data.extend_from_slice(b"\x1b]133;D;0\x07");

        parser.parse(&data);
        assert_eq!(parser.take_pending_command(), None);
    }

    #[test]
    fn test_explicit_command_text_overrides_prompt_noise() {
        let mut parser = ShellIntegrationParser::new();

        let mut data = Vec::new();
        data.extend_from_slice(b"\x1b]133;A\x07");
        data.extend_from_slice(b"\x1b[31muser@host\x1b[0m $ ");
        data.extend_from_slice(b"\x1b]133;B;printf '%s\\n' 'token'\x07");
        data.extend_from_slice(b"\x1b]133;D;0\x07");

        parser.parse(&data);
        assert_eq!(
            parser.take_pending_command(),
            Some("printf '%s\\n' 'token'".to_string())
        );
    }
}
