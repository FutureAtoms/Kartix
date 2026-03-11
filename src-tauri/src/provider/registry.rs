use std::collections::HashMap;

use super::{Availability, IntegrationSurface, ProvidersToml, SupportLevel, Transport};

/// The embedded providers.toml file, baked into the binary at compile time.
const PROVIDERS_TOML: &str = include_str!("../../providers.toml");

/// In-memory registry of all known integration surfaces.
///
/// Built once at startup from the embedded `providers.toml`.
#[derive(Debug)]
pub struct Registry {
    surfaces: HashMap<String, IntegrationSurface>,
}

impl Registry {
    /// Parse the embedded `providers.toml` and build the registry.
    ///
    /// # Panics
    /// Panics if `providers.toml` contains invalid TOML or does not match the
    /// expected schema. This is intentional — a malformed capability file is a
    /// build-time error, not a runtime one.
    pub fn load() -> Self {
        let parsed: ProvidersToml =
            toml::from_str(PROVIDERS_TOML).expect("providers.toml failed to parse");
        Self { surfaces: parsed }
    }

    /// Look up a single integration surface by its id (e.g. `"claude_code_cli"`).
    pub fn get_surface(&self, id: &str) -> Option<&IntegrationSurface> {
        self.surfaces.get(id)
    }

    /// Return all registered integration surfaces.
    pub fn list_surfaces(&self) -> Vec<&IntegrationSurface> {
        self.surfaces.values().collect()
    }

    /// Return all surface ids and surfaces sorted by id for stable docs generation.
    pub fn list_surface_ids(&self) -> Vec<(&str, &IntegrationSurface)> {
        let mut surfaces = self
            .surfaces
            .iter()
            .map(|(id, surface)| (id.as_str(), surface))
            .collect::<Vec<_>>();
        surfaces.sort_by(|(left, _), (right, _)| left.cmp(right));
        surfaces
    }

    /// Return only surfaces whose transport is `Cli`.
    pub fn list_cli_surfaces(&self) -> Vec<&IntegrationSurface> {
        self.surfaces
            .values()
            .filter(|s| s.transport == Transport::Cli)
            .collect()
    }

    /// Return (surface_id, surface) pairs for all CLI-transport surfaces.
    pub fn list_cli_surface_ids(&self) -> Vec<(&str, &IntegrationSurface)> {
        let mut surfaces = self
            .surfaces
            .iter()
            .filter(|(_, s)| s.transport == Transport::Cli)
            .map(|(id, s)| (id.as_str(), s))
            .collect::<Vec<_>>();
        surfaces.sort_by(|(left, _), (right, _)| left.cmp(right));
        surfaces
    }

    /// Return only surfaces marked as shipped or experimental.
    pub fn list_available_surface_ids(&self) -> Vec<(&str, &IntegrationSurface)> {
        let mut surfaces = self
            .surfaces
            .iter()
            .filter(|(_, s)| {
                matches!(
                    s.availability,
                    Availability::Shipped | Availability::Experimental
                )
            })
            .map(|(id, s)| (id.as_str(), s))
            .collect::<Vec<_>>();
        surfaces.sort_by(|(left, _), (right, _)| left.cmp(right));
        surfaces
    }

    /// Check whether a given surface supports a specific capability.
    ///
    /// Returns `SupportLevel::Unknown` if either the surface id or the
    /// capability name is unrecognised.
    pub fn has_capability(&self, surface_id: &str, capability: &str) -> SupportLevel {
        match self.surfaces.get(surface_id) {
            Some(surface) => match surface.capabilities.get(capability) {
                Some(info) => info.level.clone(),
                None => SupportLevel::Unknown,
            },
            None => SupportLevel::Unknown,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_registry() {
        let reg = Registry::load();
        assert!(
            reg.list_surfaces().len() >= 3,
            "expected at least 3 surfaces"
        );
    }

    #[test]
    fn get_claude_code_cli() {
        let reg = Registry::load();
        let surface = reg
            .get_surface("claude_code_cli")
            .expect("claude_code_cli missing");
        assert_eq!(surface.provider, "claude");
        assert_eq!(surface.transport, Transport::Cli);
    }

    #[test]
    fn claude_scheduling_supported() {
        let reg = Registry::load();
        let level = reg.has_capability("claude_code_cli", "session_scoped_scheduling");
        match level {
            SupportLevel::Supported { since_version } => {
                assert_eq!(since_version.as_deref(), Some("1.0"));
            }
            other => panic!("expected Supported, got {:?}", other),
        }
    }

    #[test]
    fn codex_streaming_supported() {
        let reg = Registry::load();
        let level = reg.has_capability("codex_cli", "streaming_output");
        match level {
            SupportLevel::Supported { since_version } => {
                assert_eq!(since_version, None);
            }
            other => panic!("expected Supported, got {:?}", other),
        }
    }

    #[test]
    fn list_cli_surfaces_includes_core_providers() {
        let reg = Registry::load();
        let cli = reg
            .list_cli_surface_ids()
            .into_iter()
            .map(|(id, _)| id.to_string())
            .collect::<Vec<_>>();
        assert!(cli.iter().any(|id| id == "claude_code_cli"));
        assert!(cli.iter().any(|id| id == "codex_cli"));
        assert!(cli.iter().any(|id| id == "gemini_cli"));
    }

    #[test]
    fn list_surface_ids_is_sorted() {
        let reg = Registry::load();
        let ids = reg
            .list_surface_ids()
            .into_iter()
            .map(|(id, _)| id.to_string())
            .collect::<Vec<_>>();
        let mut sorted = ids.clone();
        sorted.sort();
        assert_eq!(ids, sorted);
    }

    #[test]
    fn unknown_surface_returns_unknown() {
        let reg = Registry::load();
        let level = reg.has_capability("nonexistent", "mcp_support");
        assert_eq!(level, SupportLevel::Unknown);
    }

    #[test]
    fn unknown_capability_returns_unknown() {
        let reg = Registry::load();
        let level = reg.has_capability("claude_code_cli", "not_a_real_capability");
        assert_eq!(level, SupportLevel::Unknown);
    }
}
