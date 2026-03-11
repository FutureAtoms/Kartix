// src-tauri/src/platform/windows.rs
//
// Windows stub implementations – compile but panic at runtime with `todo!()`.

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
// WindowsPtyBackend
// ---------------------------------------------------------------------------

pub struct WindowsPtyBackend;

impl WindowsPtyBackend {
    pub fn new() -> Self {
        Self
    }
}

impl PtyBackend for WindowsPtyBackend {
    fn spawn(&self, _request: SpawnRequest) -> PtyResult<PtyHandle> {
        todo!("WindowsPtyBackend::spawn")
    }

    fn read(&self, _id: u32) -> PtyResult<Vec<u8>> {
        todo!("WindowsPtyBackend::read")
    }

    fn write(&self, _id: u32, _data: &[u8]) -> PtyResult<()> {
        todo!("WindowsPtyBackend::write")
    }

    fn resize(&self, _id: u32, _size: PtySize) -> PtyResult<()> {
        todo!("WindowsPtyBackend::resize")
    }

    fn terminate(&self, _id: u32) -> PtyResult<()> {
        todo!("WindowsPtyBackend::terminate")
    }

    fn is_alive(&self, _id: u32) -> PtyResult<bool> {
        todo!("WindowsPtyBackend::is_alive")
    }
}

// ---------------------------------------------------------------------------
// WindowsShellAdapter
// ---------------------------------------------------------------------------

pub struct WindowsShellAdapter;

impl WindowsShellAdapter {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl ShellAdapter for WindowsShellAdapter {
    async fn default_shell(&self) -> ShellResult<ShellInfo> {
        todo!("WindowsShellAdapter::default_shell")
    }

    async fn rc_file_path(&self, _shell: &ShellInfo) -> ShellResult<PathBuf> {
        todo!("WindowsShellAdapter::rc_file_path")
    }

    async fn shell_env(&self) -> ShellResult<HashMap<String, String>> {
        todo!("WindowsShellAdapter::shell_env")
    }
}

// ---------------------------------------------------------------------------
// WindowsSecretStore
// ---------------------------------------------------------------------------

pub struct WindowsSecretStore;

impl WindowsSecretStore {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl SecretStore for WindowsSecretStore {
    async fn store(&self, _service: &str, _key: &str, _value: &str) -> SecretResult<()> {
        todo!("WindowsSecretStore::store")
    }

    async fn retrieve(&self, _service: &str, _key: &str) -> SecretResult<String> {
        todo!("WindowsSecretStore::retrieve")
    }

    async fn delete(&self, _service: &str, _key: &str) -> SecretResult<()> {
        todo!("WindowsSecretStore::delete")
    }
}

// ---------------------------------------------------------------------------
// WindowsSidecarDetector
// ---------------------------------------------------------------------------

pub struct WindowsSidecarDetector;

impl WindowsSidecarDetector {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl SidecarDetector for WindowsSidecarDetector {
    async fn detect(
        &self,
        _binary_name: &str,
        _explicit_path: Option<&str>,
    ) -> SidecarResult<DetectionResult> {
        todo!("WindowsSidecarDetector::detect")
    }

    async fn check_version(&self, _binary_path: &str) -> SidecarResult<VersionStatus> {
        todo!("WindowsSidecarDetector::check_version")
    }

    async fn probe_auth(&self, _binary_path: &str) -> SidecarResult<AuthStatus> {
        todo!("WindowsSidecarDetector::probe_auth")
    }
}

// ---------------------------------------------------------------------------
// WindowsPathEnv
// ---------------------------------------------------------------------------

pub struct WindowsPathEnv;

impl WindowsPathEnv {
    pub fn new() -> Self {
        Self
    }
}

impl PathEnv for WindowsPathEnv {
    fn path_separator(&self) -> char {
        todo!("WindowsPathEnv::path_separator")
    }

    fn home_dir(&self) -> PathEnvResult<PathBuf> {
        todo!("WindowsPathEnv::home_dir")
    }

    fn temp_dir(&self) -> PathBuf {
        todo!("WindowsPathEnv::temp_dir")
    }

    fn config_dir(&self) -> PathEnvResult<PathBuf> {
        todo!("WindowsPathEnv::config_dir")
    }

    fn cache_dir(&self) -> PathEnvResult<PathBuf> {
        todo!("WindowsPathEnv::cache_dir")
    }

    fn line_ending(&self) -> &'static str {
        todo!("WindowsPathEnv::line_ending")
    }
}
