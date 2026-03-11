use std::path::Path;
use std::time::{Duration, Instant};

use kartix_lib::pty::shell_bootstrap::build_shell_spawn_request;
use kartix_lib::pty::PtyMultiplexer;
use kartix_lib::transport::shell_integration::{ShellEvent, ShellIntegrationParser};
use serial_test::serial;

fn detect_zsh() -> Option<String> {
    let env_shell = std::env::var("SHELL").ok();
    if let Some(shell) = env_shell.as_deref() {
        if Path::new(shell)
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name == "zsh")
        {
            return Some(shell.to_string());
        }
    }

    let candidates = ["/opt/homebrew/bin/zsh", "/bin/zsh", "/usr/bin/zsh"];
    candidates
        .into_iter()
        .find(|candidate| Path::new(candidate).exists())
        .map(str::to_string)
}

#[test]
#[serial]
fn shell_bootstrap_emits_prompt_and_command_events_in_a_live_pty() {
    let Some(shell) = detect_zsh() else {
        eprintln!("skipping: no zsh binary found");
        return;
    };

    let working_dir = std::env::temp_dir();
    let multiplexer = PtyMultiplexer::new();
    let rx = multiplexer.subscribe();
    let launch = build_shell_spawn_request(&shell, &working_dir)
        .expect("shell bootstrap request should be created");
    let session_id = multiplexer
        .create_session_with_request(launch.request, &launch.display_shell)
        .expect("live PTY session should be created");

    let mut parser = ShellIntegrationParser::new();
    let bootstrap_deadline = Instant::now() + Duration::from_secs(20);
    let mut saw_prompt_start = false;
    let mut saw_cwd_change = false;
    let mut bootstrap_output = Vec::new();

    while Instant::now() < bootstrap_deadline {
        if let Ok(output) = rx.recv_timeout(Duration::from_millis(500)) {
            bootstrap_output.extend_from_slice(&output.data);
            for event in parser.parse(&output.data) {
                if matches!(event, ShellEvent::PromptStart) {
                    saw_prompt_start = true;
                }
                if matches!(event, ShellEvent::CwdChange { .. }) {
                    saw_cwd_change = true;
                }
            }
            if saw_prompt_start && saw_cwd_change {
                break;
            }
        }
    }

    let bootstrap_output = String::from_utf8_lossy(&bootstrap_output);
    assert!(
        saw_prompt_start,
        "expected the bootstrap shell to emit OSC 133 prompt start; bootstrap output={bootstrap_output:?}"
    );
    assert!(
        saw_cwd_change,
        "expected the bootstrap shell to emit OSC 7 cwd change; bootstrap output={bootstrap_output:?}"
    );

    let token = format!("KARTIX_BOOTSTRAP_TEST_{}", std::process::id());
    let command = format!("printf '%s\\n' '{token}'\n");
    multiplexer
        .write_to_session(&session_id, command.as_bytes())
        .expect("test command should be written to the PTY");

    let command_deadline = Instant::now() + Duration::from_secs(20);
    let mut saw_command_start = false;
    let mut saw_command_end = false;
    let mut captured_command: Option<String> = None;
    let mut command_output = Vec::new();

    while Instant::now() < command_deadline {
        if let Ok(output) = rx.recv_timeout(Duration::from_millis(500)) {
            command_output.extend_from_slice(&output.data);
            let events = parser.parse(&output.data);
            for event in events {
                if let ShellEvent::CommandStart { command_text } = &event {
                    saw_command_start = true;
                    if captured_command.is_none() {
                        captured_command = command_text.clone();
                    }
                }
                if matches!(event, ShellEvent::CommandEnd { .. }) {
                    saw_command_end = true;
                    captured_command = parser.take_pending_command().or(captured_command);
                }
            }
            if saw_command_end {
                break;
            }
        }
    }

    let _ = multiplexer.write_to_session(&session_id, b"exit\n");
    let _ = multiplexer.close_session(&session_id);

    let command_output = String::from_utf8_lossy(&command_output);
    assert!(
        saw_command_start,
        "expected the bootstrap shell to emit OSC 133 command start; command output={command_output:?}"
    );
    assert!(
        saw_command_end,
        "expected the bootstrap shell to emit OSC 133 command end; command output={command_output:?}"
    );
    let captured_command = captured_command.expect("expected the command text to be captured");
    assert!(
        captured_command.contains(&token),
        "captured command did not include the test token: {captured_command:?}"
    );
}
