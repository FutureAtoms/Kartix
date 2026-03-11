// src-tauri/src/platform/linux.rs
//
// Linux stub implementations – compile but panic at runtime with `todo!()`.

use async_trait::async_trait;
use std::collections::HashMap;
use std::path::PathBuf;

use crate::platform::path_env::{PathEnv, PathEnvResult};
use crate::platform::pty_backend::{PtyBackend, PtyHandle, PtyResult, PtySize, SpawnRequest};
use crate::platform::secret_store::{SecretResult, SecretStore};
use crate::platform::shell_adapter::{ShellAdapter, ShellInfo, ShellResult};
use crate::platform::sidecar_detect::{
    AuthStatus, DetectionResult, SidecarDetector, SidecarResult, VersionStatus,
};

// ---------------------------------------------------------------------------
// LinuxPtyBackend
// ---------------------------------------------------------------------------

pub struct LinuxPtyBackend;

impl LinuxPtyBackend {
    pub fn new() -> Self {
        Self
    }
}

impl PtyBackend for LinuxPtyBackend {
    fn spawn(&self, _request: SpawnRequest) -> PtyResult<PtyHandle> {
        todo!("LinuxPtyBackend::spawn")
    }

    fn read(&self, _id: u32) -> PtyResult<Vec<u8>> {
        todo!("LinuxPtyBackend::read")
    }

    fn write(&self, _id: u32, _data: &[u8]) -> PtyResult<()> {
        todo!("LinuxPtyBackend::write")
    }

    fn resize(&self, _id: u32, _size: PtySize) -> PtyResult<()> {
        todo!("LinuxPtyBackend::resize")
    }

    fn terminate(&self, _id: u32) -> PtyResult<()> {
        todo!("LinuxPtyBackend::terminate")
    }

    fn is_alive(&self, _id: u32) -> PtyResult<bool> {
        todo!("LinuxPtyBackend::is_alive")
    }
}

// ---------------------------------------------------------------------------
// LinuxShellAdapter
// ---------------------------------------------------------------------------

pub struct LinuxShellAdapter;

impl LinuxShellAdapter {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl ShellAdapter for LinuxShellAdapter {
    async fn default_shell(&self) -> ShellResult<ShellInfo> {
        todo!("LinuxShellAdapter::default_shell")
    }

    async fn rc_file_path(&self, _shell: &ShellInfo) -> ShellResult<PathBuf> {
        todo!("LinuxShellAdapter::rc_file_path")
    }

    async fn shell_env(&self) -> ShellResult<HashMap<String, String>> {
        todo!("LinuxShellAdapter::shell_env")
    }
}

// ---------------------------------------------------------------------------
// LinuxSecretStore
// ---------------------------------------------------------------------------

pub struct LinuxSecretStore;

impl LinuxSecretStore {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl SecretStore for LinuxSecretStore {
    async fn store(&self, _service: &str, _key: &str, _value: &str) -> SecretResult<()> {
        todo!("LinuxSecretStore::store")
    }

    async fn retrieve(&self, _service: &str, _key: &str) -> SecretResult<String> {
        todo!("LinuxSecretStore::retrieve")
    }

    async fn delete(&self, _service: &str, _key: &str) -> SecretResult<()> {
        todo!("LinuxSecretStore::delete")
    }
}

// ---------------------------------------------------------------------------
// LinuxSidecarDetector
// ---------------------------------------------------------------------------

pub struct LinuxSidecarDetector;

impl LinuxSidecarDetector {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl SidecarDetector for LinuxSidecarDetector {
    async fn detect(
        &self,
        _binary_name: &str,
        _explicit_path: Option<&str>,
    ) -> SidecarResult<DetectionResult> {
        todo!("LinuxSidecarDetector::detect")
    }

    async fn check_version(&self, _binary_path: &str) -> SidecarResult<VersionStatus> {
        todo!("LinuxSidecarDetector::check_version")
    }

    async fn probe_auth(&self, _binary_path: &str) -> SidecarResult<AuthStatus> {
        todo!("LinuxSidecarDetector::probe_auth")
    }
}

// ---------------------------------------------------------------------------
// LinuxPathEnv
// ---------------------------------------------------------------------------

pub struct LinuxPathEnv;

impl LinuxPathEnv {
    pub fn new() -> Self {
        Self
    }
}

impl PathEnv for LinuxPathEnv {
    fn path_separator(&self) -> char {
        todo!("LinuxPathEnv::path_separator")
    }

    fn home_dir(&self) -> PathEnvResult<PathBuf> {
        todo!("LinuxPathEnv::home_dir")
    }

    fn temp_dir(&self) -> PathBuf {
        todo!("LinuxPathEnv::temp_dir")
    }

    fn config_dir(&self) -> PathEnvResult<PathBuf> {
        todo!("LinuxPathEnv::config_dir")
    }

    fn cache_dir(&self) -> PathEnvResult<PathBuf> {
        todo!("LinuxPathEnv::cache_dir")
    }

    fn line_ending(&self) -> &'static str {
        todo!("LinuxPathEnv::line_ending")
    }
}
