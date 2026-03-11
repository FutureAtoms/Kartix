// src-tauri/src/platform/macos.rs
//
// macOS implementations for every platform trait.

#![allow(unused_imports)]

use async_trait::async_trait;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

use crate::platform::path_env::{PathEnv, PathEnvError, PathEnvResult};
use crate::platform::pty_backend::{
    PtyBackend, PtyError, PtyHandle, PtyResult, PtySize, SpawnRequest,
};
use crate::platform::secret_store::{SecretResult, SecretStore, SecretStoreError};
use crate::platform::shell_adapter::{ShellAdapter, ShellError, ShellInfo, ShellResult};
use crate::platform::sidecar_detect::{
    AuthStatus, DetectionResult, DiscoveryTier, SidecarDetector, SidecarError, SidecarResult,
    VersionStatus,
};

// ---------------------------------------------------------------------------
// MacPtyBackend
// ---------------------------------------------------------------------------

use parking_lot::{Mutex, RwLock};
use portable_pty::{native_pty_system, CommandBuilder, MasterPty, PtyPair};

struct PtyEntry {
    master: Mutex<Box<dyn MasterPty + Send>>,
    reader: Mutex<Box<dyn std::io::Read + Send>>,
    writer: Mutex<Box<dyn std::io::Write + Send>>,
    child: Mutex<Box<dyn portable_pty::Child + Send + Sync>>,
}

pub struct MacPtyBackend {
    next_id: AtomicU32,
    entries: RwLock<HashMap<u32, Arc<PtyEntry>>>,
}

impl MacPtyBackend {
    pub fn new() -> Self {
        Self {
            next_id: AtomicU32::new(1),
            entries: RwLock::new(HashMap::new()),
        }
    }
}

impl Default for MacPtyBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl PtyBackend for MacPtyBackend {
    fn spawn(&self, request: SpawnRequest) -> PtyResult<PtyHandle> {
        let pty_system = native_pty_system();
        let pty_size = portable_pty::PtySize {
            rows: request.size.rows,
            cols: request.size.cols,
            pixel_width: request.size.pixel_width,
            pixel_height: request.size.pixel_height,
        };

        let pair: PtyPair = pty_system
            .openpty(pty_size)
            .map_err(|e| PtyError::SpawnFailed(e.to_string()))?;

        let mut cmd = CommandBuilder::new(&request.program);
        cmd.args(&request.args);
        if let Some(ref cwd) = request.cwd {
            cmd.cwd(cwd);
        }
        for (k, v) in &request.env {
            cmd.env(k, v);
        }

        let child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| PtyError::SpawnFailed(e.to_string()))?;

        let pid = child.process_id().unwrap_or(0);

        let reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| PtyError::SpawnFailed(e.to_string()))?;

        let writer = pair
            .master
            .take_writer()
            .map_err(|e| PtyError::SpawnFailed(e.to_string()))?;

        let id = self.next_id.fetch_add(1, Ordering::Relaxed);

        let entry = Arc::new(PtyEntry {
            master: Mutex::new(pair.master),
            reader: Mutex::new(reader),
            writer: Mutex::new(writer),
            child: Mutex::new(child),
        });

        self.entries.write().insert(id, entry);

        Ok(PtyHandle { id, pid })
    }

    fn read(&self, id: u32) -> PtyResult<Vec<u8>> {
        use std::io::Read;
        let entry = self
            .entries
            .read()
            .get(&id)
            .cloned()
            .ok_or(PtyError::NotFound(id))?;
        // 32 KB read buffer to match MAX_CHUNK_BYTES — reduces syscall
        // overhead for fast-scrolling output.
        let mut buf = vec![0u8; 32768];
        let n = entry
            .reader
            .lock()
            .read(&mut buf)
            .map_err(|e| PtyError::ReadFailed(e.to_string()))?;
        buf.truncate(n);
        Ok(buf)
    }

    fn write(&self, id: u32, data: &[u8]) -> PtyResult<()> {
        use std::io::Write;
        let entry = self
            .entries
            .read()
            .get(&id)
            .cloned()
            .ok_or(PtyError::NotFound(id))?;
        let mut writer = entry.writer.lock();
        writer
            .write_all(data)
            .map_err(|e| PtyError::WriteFailed(e.to_string()))?;
        writer
            .flush()
            .map_err(|e| PtyError::WriteFailed(e.to_string()))?;
        Ok(())
    }

    fn resize(&self, id: u32, size: PtySize) -> PtyResult<()> {
        let entry = self
            .entries
            .read()
            .get(&id)
            .cloned()
            .ok_or(PtyError::NotFound(id))?;
        let pty_size = portable_pty::PtySize {
            rows: size.rows,
            cols: size.cols,
            pixel_width: size.pixel_width,
            pixel_height: size.pixel_height,
        };
        entry
            .master
            .lock()
            .resize(pty_size)
            .map_err(|e| PtyError::ResizeFailed(e.to_string()))?;
        Ok(())
    }

    fn terminate(&self, id: u32) -> PtyResult<()> {
        let entry = self
            .entries
            .write()
            .remove(&id)
            .ok_or(PtyError::NotFound(id))?;
        let mut child = entry.child.lock();
        match child.try_wait() {
            Ok(Some(_)) => {}
            Ok(None) => {
                child
                    .kill()
                    .map_err(|e| PtyError::Other(anyhow::anyhow!("kill failed: {}", e)))?;
            }
            Err(e) => {
                return Err(PtyError::Other(anyhow::anyhow!("try_wait failed: {}", e)));
            }
        }
        Ok(())
    }

    fn is_alive(&self, id: u32) -> PtyResult<bool> {
        let entry = self
            .entries
            .read()
            .get(&id)
            .cloned()
            .ok_or(PtyError::NotFound(id))?;
        let mut child = entry.child.lock();
        // `try_wait` returns Ok(Some(status)) if exited, Ok(None) if still
        // running.
        match child.try_wait() {
            Ok(Some(_status)) => Ok(false),
            Ok(None) => Ok(true),
            Err(e) => Err(PtyError::Other(anyhow::anyhow!("try_wait failed: {}", e))),
        }
    }
}

// ---------------------------------------------------------------------------
// MacShellAdapter
// ---------------------------------------------------------------------------

#[derive(Default)]
pub struct MacShellAdapter;

impl MacShellAdapter {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl ShellAdapter for MacShellAdapter {
    async fn default_shell(&self) -> ShellResult<ShellInfo> {
        // On macOS the SHELL env var is authoritative; fall back to
        // /bin/zsh (the macOS default since Catalina).
        let shell_path = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".to_string());
        let path = PathBuf::from(&shell_path);
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("zsh")
            .to_string();
        Ok(ShellInfo { path, name })
    }

    async fn rc_file_path(&self, shell: &ShellInfo) -> ShellResult<PathBuf> {
        let home =
            dirs::home_dir().ok_or_else(|| ShellError::DetectionFailed("HOME not set".into()))?;

        let rc = match shell.name.as_str() {
            "zsh" => home.join(".zshrc"),
            "bash" => home.join(".bashrc"),
            "fish" => home.join(".config").join("fish").join("config.fish"),
            other => {
                return Err(ShellError::RcFileNotFound(other.to_string()));
            }
        };

        Ok(rc)
    }

    async fn shell_env(&self) -> ShellResult<HashMap<String, String>> {
        // Spawn a login shell and ask it to dump its environment.  This is
        // the canonical way to recover the full PATH on macOS when launched
        // from the Dock.
        let shell = self.default_shell().await?;
        let output = std::process::Command::new(&shell.path)
            .args(["-l", "-c", "env"])
            .output()
            .map_err(|e| ShellError::EnvReadFailed(e.to_string()))?;

        if !output.status.success() {
            return Err(ShellError::EnvReadFailed(
                String::from_utf8_lossy(&output.stderr).into_owned(),
            ));
        }

        let env_str = String::from_utf8_lossy(&output.stdout);
        let mut map = HashMap::new();
        for line in env_str.lines() {
            if let Some((k, v)) = line.split_once('=') {
                map.insert(k.to_string(), v.to_string());
            }
        }
        Ok(map)
    }
}

// ---------------------------------------------------------------------------
// MacSecretStore
// ---------------------------------------------------------------------------

#[derive(Default)]
pub struct MacSecretStore;

impl MacSecretStore {
    pub fn new() -> Self {
        Self
    }

    fn map_keyring_error(service: &str, key: &str, error: keyring::Error) -> SecretStoreError {
        match error {
            keyring::Error::NoEntry => SecretStoreError::NotFound {
                service: service.to_string(),
                key: key.to_string(),
            },
            other => {
                let message = other.to_string();
                if Self::is_access_denied_message(&message) {
                    SecretStoreError::AccessDenied {
                        service: service.to_string(),
                        key: key.to_string(),
                    }
                } else {
                    SecretStoreError::BackendError(message)
                }
            }
        }
    }

    fn is_access_denied_message(message: &str) -> bool {
        let normalized = message.to_ascii_lowercase();
        normalized.contains("user interaction is not allowed")
            || normalized.contains("interaction is not allowed")
            || normalized.contains("access denied")
    }
}

#[async_trait]
impl SecretStore for MacSecretStore {
    async fn store(&self, service: &str, key: &str, value: &str) -> SecretResult<()> {
        let entry = keyring::Entry::new(service, key)
            .map_err(|e| SecretStoreError::BackendError(e.to_string()))?;

        // The macOS keychain on real machines can retain stale generic-password
        // items for the same service/account pair across repeated test or app
        // runs. Deleting first makes writes idempotent and preserves the
        // expected overwrite semantics for API keys.
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => {}
            Err(e) => return Err(Self::map_keyring_error(service, key, e)),
        }

        entry
            .set_password(value)
            .map_err(|e| Self::map_keyring_error(service, key, e))?;

        Ok(())
    }

    async fn retrieve(&self, service: &str, key: &str) -> SecretResult<String> {
        let entry = keyring::Entry::new(service, key)
            .map_err(|e| SecretStoreError::BackendError(e.to_string()))?;

        entry
            .get_password()
            .map_err(|e| Self::map_keyring_error(service, key, e))
    }

    async fn delete(&self, service: &str, key: &str) -> SecretResult<()> {
        let entry = keyring::Entry::new(service, key)
            .map_err(|e| SecretStoreError::BackendError(e.to_string()))?;

        match entry.delete_credential() {
            Ok(()) => Ok(()),
            Err(keyring::Error::NoEntry) => Ok(()), // idempotent
            Err(e) => Err(Self::map_keyring_error(service, key, e)),
        }
    }
}

// ---------------------------------------------------------------------------
// MacSidecarDetector
// ---------------------------------------------------------------------------

pub struct MacSidecarDetector {
    shell_adapter: MacShellAdapter,
}

impl MacSidecarDetector {
    const VERSION_CHECK_TIMEOUT: Duration = Duration::from_secs(5);
    const AUTH_PROBE_TIMEOUT: Duration = Duration::from_secs(2);

    pub fn new() -> Self {
        Self {
            shell_adapter: MacShellAdapter::new(),
        }
    }

    /// Well-known locations to scan on macOS.
    fn known_locations() -> Vec<PathBuf> {
        let mut locs = vec![
            PathBuf::from("/usr/local/bin"),
            PathBuf::from("/opt/homebrew/bin"),
            PathBuf::from("/usr/bin"),
        ];
        if let Some(home) = dirs::home_dir() {
            locs.push(home.join(".local").join("bin"));
            locs.push(home.join(".cargo").join("bin"));
            // npm global installs
            locs.push(home.join(".npm-global").join("bin"));
            // nvm default
            locs.push(home.join(".nvm").join("current").join("bin"));
        }
        locs
    }

    fn binary_name(binary_path: &str) -> &str {
        Path::new(binary_path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
    }

    fn auth_probe_args(binary_name: &str) -> Option<&'static [&'static str]> {
        match binary_name {
            // Claude exposes a lightweight auth status probe that returns promptly.
            "claude" => Some(&["auth", "status"]),
            // Codex and Gemini do not expose a stable non-interactive auth probe here.
            // Treat them as best-effort unknown rather than hanging the verifier.
            "codex" | "gemini" => None,
            _ => Some(&["auth", "status"]),
        }
    }

    async fn run_command_with_timeout(
        binary_path: &str,
        args: &[&str],
        timeout: Duration,
    ) -> Result<std::process::Output, String> {
        let mut cmd = tokio::process::Command::new(binary_path);
        cmd.args(args);
        cmd.stdin(Stdio::null());
        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());
        cmd.kill_on_drop(true);

        match tokio::time::timeout(timeout, cmd.output()).await {
            Ok(Ok(output)) => Ok(output),
            Ok(Err(err)) => Err(err.to_string()),
            Err(_) => Err(format!(
                "timed out after {} ms: {} {}",
                timeout.as_millis(),
                binary_path,
                args.join(" ")
            )),
        }
    }
}

impl Default for MacSidecarDetector {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl SidecarDetector for MacSidecarDetector {
    async fn detect(
        &self,
        binary_name: &str,
        explicit_path: Option<&str>,
    ) -> SidecarResult<DetectionResult> {
        // ---- Tier 1: explicit path ----
        if let Some(p) = explicit_path {
            let path = PathBuf::from(p);
            if path.is_file() {
                let version = self.check_version(p).await?;
                let auth = self.probe_auth(p).await?;
                return Ok(DetectionResult {
                    path,
                    tier: DiscoveryTier::ExplicitPath,
                    version,
                    auth,
                });
            }
        }

        // ---- Tier 2: login-shell PATH repair ----
        if let Ok(env) = self.shell_adapter.shell_env().await {
            if let Some(path_var) = env.get("PATH") {
                for dir in path_var.split(':') {
                    let candidate = PathBuf::from(dir).join(binary_name);
                    if candidate.is_file() {
                        let path_str = candidate.to_string_lossy().to_string();
                        let version = self.check_version(&path_str).await?;
                        let auth = self.probe_auth(&path_str).await?;
                        return Ok(DetectionResult {
                            path: candidate,
                            tier: DiscoveryTier::LoginShellPath,
                            version,
                            auth,
                        });
                    }
                }
            }
        }

        // ---- Tier 3: known-location scan ----
        for dir in Self::known_locations() {
            let candidate = dir.join(binary_name);
            if candidate.is_file() {
                let path_str = candidate.to_string_lossy().to_string();
                let version = self.check_version(&path_str).await?;
                let auth = self.probe_auth(&path_str).await?;
                return Ok(DetectionResult {
                    path: candidate,
                    tier: DiscoveryTier::KnownLocationScan,
                    version,
                    auth,
                });
            }
        }

        Err(SidecarError::NotFound(binary_name.to_string()))
    }

    async fn check_version(&self, binary_path: &str) -> SidecarResult<VersionStatus> {
        let output = Self::run_command_with_timeout(
            binary_path,
            &["--version"],
            Self::VERSION_CHECK_TIMEOUT,
        )
        .await
        .map_err(|reason| SidecarError::VersionCheckFailed {
            path: binary_path.to_string(),
            reason,
        })?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let version_str = if stdout.trim().is_empty() {
            stderr.trim().to_string()
        } else {
            stdout.trim().to_string()
        };

        if version_str.is_empty() {
            return Err(SidecarError::VersionCheckFailed {
                path: binary_path.to_string(),
                reason: "empty version output".into(),
            });
        }

        // Extract semver-like version from output (e.g. "claude 1.2.3" -> "1.2.3")
        let semver_re = regex_lite::Regex::new(r"(\d+)\.(\d+)\.(\d+)").unwrap();

        if let Some(caps) = semver_re.captures(&version_str) {
            let major: u32 = caps[1].parse().unwrap_or(0);
            let minor: u32 = caps[2].parse().unwrap_or(0);
            let patch: u32 = caps[3].parse().unwrap_or(0);
            let parsed = (major, minor, patch);

            // Determine minimum version based on binary name
            let binary_name = Self::binary_name(binary_path);

            let min_version = match binary_name {
                "claude" => (1, 0, 0),
                "codex" => (0, 1, 0),
                "gemini" => (0, 1, 0),
                _ => (0, 1, 0),
            };

            if parsed < min_version {
                Ok(VersionStatus::TooOld(version_str))
            } else {
                Ok(VersionStatus::KnownGood(version_str))
            }
        } else {
            // Cannot parse version — allow with warning
            Ok(VersionStatus::UnknownButNewer(version_str))
        }
    }

    async fn probe_auth(&self, binary_path: &str) -> SidecarResult<AuthStatus> {
        let binary_name = Self::binary_name(binary_path);
        let Some(args) = Self::auth_probe_args(binary_name) else {
            return Ok(AuthStatus::Unknown);
        };

        match Self::run_command_with_timeout(binary_path, args, Self::AUTH_PROBE_TIMEOUT).await {
            Ok(output) if output.status.success() => Ok(AuthStatus::Authenticated),
            Ok(output) => {
                let stdout = String::from_utf8_lossy(&output.stdout).to_lowercase();
                let stderr = String::from_utf8_lossy(&output.stderr).to_lowercase();
                let combined = format!("{stdout}\n{stderr}");

                if combined.contains("not logged in")
                    || combined.contains("unauthenticated")
                    || combined.contains("not authenticated")
                    || combined.contains("logged in: false")
                {
                    Ok(AuthStatus::Unauthenticated)
                } else {
                    Ok(AuthStatus::Unknown)
                }
            }
            Err(reason) => {
                tracing::warn!(
                    path = binary_path,
                    reason,
                    "auth probe timed out or failed; treating status as unknown"
                );
                Ok(AuthStatus::Unknown)
            }
        }
    }
}

// ---------------------------------------------------------------------------
// MacPathEnv
// ---------------------------------------------------------------------------

#[derive(Default)]
pub struct MacPathEnv;

impl MacPathEnv {
    pub fn new() -> Self {
        Self
    }
}

impl PathEnv for MacPathEnv {
    fn path_separator(&self) -> char {
        ':'
    }

    fn home_dir(&self) -> PathEnvResult<PathBuf> {
        dirs::home_dir().ok_or(PathEnvError::HomeDirNotFound)
    }

    fn temp_dir(&self) -> PathBuf {
        std::env::temp_dir()
    }

    fn config_dir(&self) -> PathEnvResult<PathBuf> {
        dirs::config_dir().ok_or_else(|| PathEnvError::DirNotFound("config".into()))
    }

    fn cache_dir(&self) -> PathEnvResult<PathBuf> {
        dirs::cache_dir().ok_or_else(|| PathEnvError::DirNotFound("cache".into()))
    }

    fn line_ending(&self) -> &'static str {
        "\n"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::time::Instant;

    fn write_test_script(name: &str, body: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kartix-macos-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();

        let path = dir.join(name);
        fs::write(&path, body).unwrap();

        let mut perms = fs::metadata(&path).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&path, perms).unwrap();

        path
    }

    #[test]
    fn auth_probe_args_skip_known_problematic_clis() {
        assert_eq!(
            MacSidecarDetector::auth_probe_args("claude"),
            Some(&["auth", "status"][..])
        );
        assert_eq!(MacSidecarDetector::auth_probe_args("codex"), None);
        assert_eq!(MacSidecarDetector::auth_probe_args("gemini"), None);
    }

    #[test]
    fn access_denied_messages_are_classified() {
        assert!(MacSecretStore::is_access_denied_message(
            "Platform secure storage failure: User interaction is not allowed."
        ));
        assert!(!MacSecretStore::is_access_denied_message(
            "Platform secure storage failure: item not found."
        ));
    }

    #[tokio::test]
    async fn probe_auth_times_out_to_unknown_for_slow_claude_probe() {
        let detector = MacSidecarDetector::new();
        let script = write_test_script("claude", "#!/bin/sh\nsleep 10\n");

        let started = Instant::now();
        let status = detector.probe_auth(script.to_str().unwrap()).await.unwrap();

        assert_eq!(status, AuthStatus::Unknown);
        assert!(
            started.elapsed() < Duration::from_secs(4),
            "auth probe should time out quickly, elapsed={:?}",
            started.elapsed()
        );

        let _ = fs::remove_dir_all(script.parent().unwrap());
    }

    #[tokio::test]
    async fn check_version_uses_stderr_when_stdout_is_empty() {
        let detector = MacSidecarDetector::new();
        let script = write_test_script("fakecli", "#!/bin/sh\necho 'fakecli 1.2.3' 1>&2\n");

        let version = detector
            .check_version(script.to_str().unwrap())
            .await
            .unwrap();

        assert_eq!(
            version,
            VersionStatus::KnownGood("fakecli 1.2.3".to_string())
        );

        let _ = fs::remove_dir_all(script.parent().unwrap());
    }
}
