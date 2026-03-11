// src-tauri/src/config/mod.rs
//
// Configuration module for Kartix terminal.

pub mod migration;
pub mod schema;

pub use schema::{
    AgentConfig, AppearanceConfig, CheckpointConfig, GeneralConfig, KartixConfig,
    KeybindingsConfig, TerminalConfig,
};
