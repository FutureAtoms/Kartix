use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

use super::{registry::Registry, Availability, IntegrationSurface, SupportLevel, Transport};

const GENERATED_NOTE: &str = "> Generated from `src-tauri/providers.toml` by `cargo run --manifest-path src-tauri/Cargo.toml --bin doc-gen`.\n\n";

const CAPABILITY_FIELDS: [(&str, &str); 10] = [
    ("session_scoped_scheduling", "Session-scoped scheduling"),
    ("noninteractive_scripting", "Noninteractive scripting"),
    ("streaming_output", "Streaming output"),
    ("structured_output", "Structured output"),
    ("mcp_support", "MCP support"),
    ("hooks_or_plugins", "Hooks or plugins"),
    ("context_compression", "Context compression"),
    ("durable_session_checkpoint", "Durable session checkpoint"),
    ("subagent_spawning", "Subagent spawning"),
    ("tool_execution", "Tool execution"),
];

#[derive(Debug, Clone)]
pub struct GeneratedFile {
    pub relative_path: PathBuf,
    pub contents: String,
}

pub fn default_repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("src-tauri has a parent directory")
        .to_path_buf()
}

pub fn generate_files(registry: &Registry) -> Vec<GeneratedFile> {
    let mut files = registry
        .list_surface_ids()
        .into_iter()
        .map(|(surface_id, surface)| GeneratedFile {
            relative_path: PathBuf::from("docs/PROVIDER_GUIDES")
                .join(format!("{}.md", surface_id.to_ascii_uppercase())),
            contents: render_surface_guide(surface_id, surface),
        })
        .collect::<Vec<_>>();

    files.push(GeneratedFile {
        relative_path: PathBuf::from("docs/PROVIDER_GUIDES/CAPABILITY_MATRIX.md"),
        contents: render_capability_matrix(registry),
    });

    files.push(GeneratedFile {
        relative_path: PathBuf::from("docs/SIDECAR_COMPAT.md"),
        contents: render_sidecar_compat(registry),
    });

    files
}

pub fn write_generated_files(repo_root: &Path, files: &[GeneratedFile]) -> Result<()> {
    for file in files {
        let full_path = repo_root.join(&file.relative_path);
        if let Some(parent) = full_path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("failed to create {}", parent.display()))?;
        }
        fs::write(&full_path, &file.contents)
            .with_context(|| format!("failed to write {}", full_path.display()))?;
    }
    Ok(())
}

pub fn check_generated_files(repo_root: &Path, files: &[GeneratedFile]) -> Result<()> {
    let mut failures = Vec::new();

    for file in files {
        let full_path = repo_root.join(&file.relative_path);
        match fs::read_to_string(&full_path) {
            Ok(existing) if existing == file.contents => {}
            Ok(_) => failures.push(format!(
                "{} is out of date; run cargo run --manifest-path src-tauri/Cargo.toml --bin doc-gen",
                full_path.display()
            )),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => failures.push(format!(
                "{} is missing; run cargo run --manifest-path src-tauri/Cargo.toml --bin doc-gen",
                full_path.display()
            )),
            Err(err) => failures.push(format!(
                "failed to read {}: {}",
                full_path.display(),
                err
            )),
        }
    }

    if failures.is_empty() {
        Ok(())
    } else {
        bail!(failures.join("\n"))
    }
}

fn render_surface_guide(surface_id: &str, surface: &IntegrationSurface) -> String {
    let install_channels = join_or_unknown(&surface.install_channels);
    let auth_modes = join_or_unknown(&surface.auth_modes);
    let requires_node = if surface.requires_node { "Yes" } else { "No" };

    let mut output = String::new();
    output.push_str(&format!("# {}\n\n", surface.display_name));
    output.push_str(GENERATED_NOTE);
    output.push_str("## Surface\n\n");
    output.push_str(&format!("- Surface id: `{surface_id}`\n"));
    output.push_str(&format!("- Provider: `{}`\n", surface.provider));
    output.push_str(&format!(
        "- Transport: `{}`\n",
        transport_label(&surface.transport)
    ));
    output.push_str(&format!(
        "- Availability: `{}`\n",
        availability_label(&surface.availability)
    ));
    output.push_str(&format!("- Last verified: `{}`\n", surface.last_verified));
    output.push_str(&format!("- Requires Node.js: `{requires_node}`\n"));
    output.push_str(&format!("- Install channels: {install_channels}\n"));
    output.push_str(&format!("- Auth modes: {auth_modes}\n"));
    output.push_str(&format!("- Upstream docs: {}\n\n", surface.doc_url));

    output.push_str("## Capabilities\n\n");
    output.push_str("| Capability | Status | How to use | Limits | Source |\n");
    output.push_str("| --- | --- | --- | --- | --- |\n");

    for (key, label) in CAPABILITY_FIELDS {
        if let Some(capability) = surface.capabilities.get(key) {
            let how_to_use = capability.how_to_use.as_deref().unwrap_or("-");
            let limits = capability.limits.as_deref().unwrap_or("-");
            let source = capability
                .source_url
                .as_deref()
                .map(|url| format!("[link]({url})"))
                .unwrap_or_else(|| "-".to_string());
            output.push_str(&format!(
                "| {label} | {} | {} | {} | {} |\n",
                support_level_label(&capability.level),
                escape_table(how_to_use),
                escape_table(limits),
                source
            ));
        }
    }

    output
}

fn render_capability_matrix(registry: &Registry) -> String {
    let mut output = String::from("# Capability Matrix\n\n");
    output.push_str(GENERATED_NOTE);
    output.push_str(
        "| Surface | Availability | Transport | Last verified | Scheduling | Streaming | MCP | Hooks | Subagents | Tools |\n",
    );
    output.push_str("| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n");

    for (surface_id, surface) in registry.list_surface_ids() {
        output.push_str(&format!(
            "| `{}` | `{}` | `{}` | `{}` | {} | {} | {} | {} | {} | {} |\n",
            surface_id,
            availability_label(&surface.availability),
            transport_label(&surface.transport),
            surface.last_verified,
            short_level(surface, "session_scoped_scheduling"),
            short_level(surface, "streaming_output"),
            short_level(surface, "mcp_support"),
            short_level(surface, "hooks_or_plugins"),
            short_level(surface, "subagent_spawning"),
            short_level(surface, "tool_execution"),
        ));
    }

    output
}

fn render_sidecar_compat(registry: &Registry) -> String {
    let mut output = String::from("# Sidecar Compatibility Matrix\n\n");
    output.push_str(GENERATED_NOTE);
    output.push_str(
        "This document is generated from the provider registry and records the repo's current compatibility contract for CLI sidecars.\n\n",
    );
    output.push_str("## Uniform CLI Rules\n\n");
    output.push_str("- Version policy: allow `unknown-but-newer` with warning.\n");
    output.push_str("- Auth policy: best-effort probing; `unknown` is normal.\n");
    output.push_str("- Discovery policy: explicit path override is the primary supported path.\n");
    output.push_str("- Spawn policy: absolute executable paths, argv-based execution, environment allowlist, no `sh -c`.\n\n");

    output.push_str("## CLI Surfaces\n\n");
    output.push_str("| Surface | Availability | Install channels | Auth modes | Upstream docs |\n");
    output.push_str("| --- | --- | --- | --- | --- |\n");

    for (surface_id, surface) in registry.list_cli_surface_ids() {
        let docs_link = format!("[docs]({})", surface.doc_url);
        output.push_str(&format!(
            "| `{}` | `{}` | {} | {} | {} |\n",
            surface_id,
            availability_label(&surface.availability),
            escape_table(&join_or_unknown(&surface.install_channels)),
            escape_table(&join_or_unknown(&surface.auth_modes)),
            docs_link
        ));
    }

    output
}

fn support_level_label(level: &SupportLevel) -> String {
    match level {
        SupportLevel::Supported { since_version } => match since_version {
            Some(version) => format!("Supported (since {version})"),
            None => "Supported".to_string(),
        },
        SupportLevel::Unsupported => "Not supported".to_string(),
        SupportLevel::Experimental { note } => match note {
            Some(note) => format!("Experimental ({note})"),
            None => "Experimental".to_string(),
        },
        SupportLevel::Unknown => "Unknown".to_string(),
    }
}

fn short_level(surface: &IntegrationSurface, capability: &str) -> &'static str {
    match surface.capabilities.get(capability).map(|info| &info.level) {
        Some(SupportLevel::Supported { .. }) => "supported",
        Some(SupportLevel::Unsupported) => "no",
        Some(SupportLevel::Experimental { .. }) => "exp",
        Some(SupportLevel::Unknown) | None => "unknown",
    }
}

fn availability_label(availability: &Availability) -> &'static str {
    match availability {
        Availability::Shipped => "shipped",
        Availability::Experimental => "experimental",
        Availability::Planned => "planned",
    }
}

fn transport_label(transport: &Transport) -> &'static str {
    match transport {
        Transport::Cli => "cli",
        Transport::Sdk => "sdk",
    }
}

fn join_or_unknown(values: &[String]) -> String {
    if values.is_empty() {
        "unknown".to_string()
    } else {
        values.join(", ")
    }
}

fn escape_table(value: &str) -> String {
    value.replace('|', "\\|").replace('\n', "<br>")
}
