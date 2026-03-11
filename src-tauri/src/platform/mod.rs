// src-tauri/src/platform/mod.rs
//
// Module declarations, trait re-exports, and the `create_platform()` factory
// that returns concrete implementations for the current OS.

// ---- Trait modules ----
pub mod path_env;
pub mod pty_backend;
pub mod secret_store;
pub mod shell_adapter;
pub mod sidecar_detect;

// ---- Platform implementation modules (conditionally compiled) ----

#[cfg(target_os = "macos")]
pub mod macos;

#[cfg(target_os = "linux")]
pub mod linux;

#[cfg(target_os = "windows")]
pub mod windows;

// ---- Re-exports for convenience ----

pub use path_env::{PathEnv, PathEnvError, PathEnvResult};
pub use pty_backend::{PtyBackend, PtyError, PtyHandle, PtyResult, PtySize, SpawnRequest};
pub use secret_store::{SecretResult, SecretStore, SecretStoreError};
pub use shell_adapter::{ShellAdapter, ShellError, ShellInfo, ShellResult};
pub use sidecar_detect::{
    AuthStatus, DetectionResult, DiscoveryTier, SidecarDetector, SidecarError, SidecarResult,
    VersionStatus,
};

// ---------------------------------------------------------------------------
// PlatformServices – bundles every trait object into one convenient struct
// ---------------------------------------------------------------------------

/// Holds boxed trait objects for every platform-abstracted capability.
///
/// Obtain an instance via [`create_platform()`].
pub struct PlatformServices {
    pub pty: Box<dyn PtyBackend>,
    pub shell: Box<dyn ShellAdapter>,
    pub secrets: Box<dyn SecretStore>,
    pub sidecar: Box<dyn SidecarDetector>,
    pub path_env: Box<dyn PathEnv>,
}

// ---------------------------------------------------------------------------
// Factory
// ---------------------------------------------------------------------------

/// Create a `PlatformServices` bundle with implementations appropriate for
/// the OS this binary was compiled for.
#[cfg(target_os = "macos")]
pub fn create_platform() -> PlatformServices {
    PlatformServices {
        pty: Box::new(macos::MacPtyBackend::new()),
        shell: Box::new(macos::MacShellAdapter::new()),
        secrets: Box::new(macos::MacSecretStore::new()),
        sidecar: Box::new(macos::MacSidecarDetector::new()),
        path_env: Box::new(macos::MacPathEnv::new()),
    }
}

#[cfg(target_os = "linux")]
pub fn create_platform() -> PlatformServices {
    PlatformServices {
        pty: Box::new(linux::LinuxPtyBackend::new()),
        shell: Box::new(linux::LinuxShellAdapter::new()),
        secrets: Box::new(linux::LinuxSecretStore::new()),
        sidecar: Box::new(linux::LinuxSidecarDetector::new()),
        path_env: Box::new(linux::LinuxPathEnv::new()),
    }
}

#[cfg(target_os = "windows")]
pub fn create_platform() -> PlatformServices {
    PlatformServices {
        pty: Box::new(windows::WindowsPtyBackend::new()),
        shell: Box::new(windows::WindowsShellAdapter::new()),
        secrets: Box::new(windows::WindowsSecretStore::new()),
        sidecar: Box::new(windows::WindowsSidecarDetector::new()),
        path_env: Box::new(windows::WindowsPathEnv::new()),
    }
}
