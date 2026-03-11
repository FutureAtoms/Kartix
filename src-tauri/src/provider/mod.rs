pub mod doc_gen;
pub mod registry;

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

// ---------------------------------------------------------------------------
// Core types for the provider capability registry
// ---------------------------------------------------------------------------

/// How well a given capability is supported by a provider surface.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "level", rename_all = "snake_case")]
pub enum SupportLevel {
    Supported {
        #[serde(default)]
        since_version: Option<String>,
    },
    Unsupported,
    Experimental {
        #[serde(default)]
        note: Option<String>,
    },
    Unknown,
}

/// Detailed information about a single capability.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CapabilityInfo {
    /// Whether the capability is supported / unsupported / experimental / unknown.
    #[serde(flatten)]
    pub level: SupportLevel,

    /// Human-readable instructions on how to use this capability.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub how_to_use: Option<String>,

    /// Known limits (e.g. "max 10 concurrent sessions").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limits: Option<String>,

    /// Link to upstream documentation for this capability.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_url: Option<String>,
}

/// The transport mechanism used to communicate with a provider.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Transport {
    Cli,
    Sdk,
}

/// Repo-visible lifecycle state for an integration surface.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Availability {
    Shipped,
    Experimental,
    #[default]
    Planned,
}

/// The full set of capabilities we track for every integration surface.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Capabilities {
    pub session_scoped_scheduling: CapabilityInfo,
    pub noninteractive_scripting: CapabilityInfo,
    pub streaming_output: CapabilityInfo,
    pub structured_output: CapabilityInfo,
    pub mcp_support: CapabilityInfo,
    pub hooks_or_plugins: CapabilityInfo,
    pub context_compression: CapabilityInfo,
    pub durable_session_checkpoint: CapabilityInfo,
    pub subagent_spawning: CapabilityInfo,
    pub tool_execution: CapabilityInfo,
}

impl Capabilities {
    /// Look up a capability by its string name.
    pub fn get(&self, name: &str) -> Option<&CapabilityInfo> {
        match name {
            "session_scoped_scheduling" => Some(&self.session_scoped_scheduling),
            "noninteractive_scripting" => Some(&self.noninteractive_scripting),
            "streaming_output" => Some(&self.streaming_output),
            "structured_output" => Some(&self.structured_output),
            "mcp_support" => Some(&self.mcp_support),
            "hooks_or_plugins" => Some(&self.hooks_or_plugins),
            "context_compression" => Some(&self.context_compression),
            "durable_session_checkpoint" => Some(&self.durable_session_checkpoint),
            "subagent_spawning" => Some(&self.subagent_spawning),
            "tool_execution" => Some(&self.tool_execution),
            _ => None,
        }
    }
}

/// One integration surface: a specific (provider, transport) pair together with
/// its display metadata and capability matrix.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct IntegrationSurface {
    pub provider: String,
    pub transport: Transport,
    pub display_name: String,
    pub doc_url: String,
    pub last_verified: String,
    pub capabilities: Capabilities,

    #[serde(default)]
    pub availability: Availability,

    #[serde(default)]
    pub auth_modes: Vec<String>,

    #[serde(default)]
    pub install_channels: Vec<String>,

    #[serde(default)]
    pub requires_node: bool,
}

/// Raw top-level structure deserialized from providers.toml.
/// Maps surface id -> IntegrationSurface.
pub(crate) type ProvidersToml = HashMap<String, IntegrationSurface>;

pub fn ensure_available_cli_surface(
    surface_id: &str,
    surface: &IntegrationSurface,
    action: &str,
) -> Result<(), String> {
    if surface.transport != Transport::Cli {
        return Err(format!(
            "Provider `{surface_id}` is not a CLI surface and cannot be used for {action}"
        ));
    }

    if !matches!(
        surface.availability,
        Availability::Shipped | Availability::Experimental
    ) {
        return Err(format!(
            "Provider `{surface_id}` is not available in the alpha desktop UI for {action}"
        ));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::registry::Registry;

    #[test]
    fn available_cli_surface_is_accepted() {
        let registry = Registry::load();
        let surface = registry
            .get_surface("claude_code_cli")
            .expect("claude_code_cli should exist");

        ensure_available_cli_surface("claude_code_cli", surface, "operator runs")
            .expect("experimental CLI surfaces should be runnable");
    }

    #[test]
    fn sdk_surface_is_rejected() {
        let registry = Registry::load();
        let surface = registry
            .get_surface("claude_agent_sdk")
            .expect("claude_agent_sdk should exist");

        let error = ensure_available_cli_surface("claude_agent_sdk", surface, "operator runs")
            .expect_err("sdk surfaces must stay out of the alpha CLI path");
        assert!(error.contains("not a CLI surface"));
    }
}
