// src-tauri/src/transport/mod.rs
//
// Terminal data-plane transport: bridges Rust PTY I/O with the Tauri
// frontend via events, and handles large paste buffering.

pub mod paste;
pub mod pty_bridge;
pub mod shell_integration;

pub use paste::{PasteHandler, PasteResult};
pub use pty_bridge::{OutputStats, PtyBridge, ResizeCoalescer};
pub use shell_integration::{emit_shell_events, ShellIntegrationParser};
