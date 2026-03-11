// tests/e2e/provider_test.rs
//
// End-to-end tests for the provider capability registry:
// - providers.toml loads correctly
// - All expected surfaces exist
// - Capability queries return valid data
// - CLI vs SDK surfaces are properly categorized

use kartix_lib::provider::registry::Registry;
use kartix_lib::provider::{SupportLevel, Transport};
use serial_test::serial;

#[test]
#[serial]
fn registry_loads_all_expected_surfaces() {
    let reg = Registry::load();
    let surfaces = reg.list_surface_ids();

    assert!(surfaces.len() >= 3, "should have at least 3 surfaces");

    let ids: Vec<&str> = surfaces.iter().map(|(id, _)| *id).collect();
    assert!(ids.contains(&"claude_code_cli"));
    assert!(ids.contains(&"codex_cli"));
    assert!(ids.contains(&"gemini_cli"));
}

#[test]
#[serial]
fn claude_code_cli_has_correct_metadata() {
    let reg = Registry::load();
    let surface = reg
        .get_surface("claude_code_cli")
        .expect("claude_code_cli should exist");

    assert_eq!(surface.provider, "claude");
    assert!(matches!(surface.transport, Transport::Cli));
    assert_eq!(surface.display_name, "Claude Code (CLI)");
    assert!(!surface.doc_url.is_empty());
}

#[test]
#[serial]
fn cli_surfaces_are_all_cli_transport() {
    let reg = Registry::load();
    for surface in reg.list_cli_surfaces() {
        assert!(
            matches!(surface.transport, Transport::Cli),
            "CLI surface {} should have Cli transport",
            surface.display_name
        );
    }
}

#[test]
#[serial]
fn capability_queries_return_valid_levels() {
    let reg = Registry::load();

    // Claude scheduling should be supported
    let level = reg.has_capability("claude_code_cli", "session_scoped_scheduling");
    assert!(
        matches!(level, SupportLevel::Supported { .. }),
        "Claude session_scoped_scheduling should be Supported, got {:?}",
        level
    );

    // Unknown capability returns Unknown
    let level = reg.has_capability("claude_code_cli", "quantum_teleportation");
    assert!(
        matches!(level, SupportLevel::Unknown),
        "Unknown capability should return Unknown"
    );
}

#[test]
#[serial]
fn unknown_surface_returns_unknown_capability() {
    let reg = Registry::load();
    let level = reg.has_capability("nonexistent_surface", "any_capability");
    assert!(matches!(level, SupportLevel::Unknown));
}

#[test]
#[serial]
fn list_cli_surfaces_matches_list_cli_surface_ids() {
    let reg = Registry::load();
    let surfaces = reg.list_cli_surfaces();
    let ids = reg.list_cli_surface_ids();

    assert_eq!(
        surfaces.len(),
        ids.len(),
        "list_cli_surfaces and list_cli_surface_ids should return same count"
    );
}

#[test]
#[serial]
fn all_surfaces_have_doc_url() {
    let reg = Registry::load();
    for (id, surface) in reg.list_surface_ids() {
        assert!(
            !surface.doc_url.is_empty(),
            "Surface {id} should have a doc_url"
        );
    }
}

#[test]
#[serial]
fn all_surfaces_have_last_verified() {
    let reg = Registry::load();
    for (id, surface) in reg.list_surface_ids() {
        assert!(
            !surface.last_verified.is_empty(),
            "Surface {id} should have a last_verified date"
        );
    }
}
