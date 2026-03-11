// src-tauri/src/pty/mod.rs
//
// PTY session management: creation, lifecycle, and multiplexing of
// pseudo-terminal sessions backed by portable-pty.

pub mod multiplexer;
pub mod session;
pub mod shell_bootstrap;

pub use multiplexer::PtyMultiplexer;
pub use session::{PtyOutput, PtySession, PtySessionManager, SessionStatus};
