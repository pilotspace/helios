//! Bypass `HostExecSandbox` — consent-gated direct-exec path (CONTEXT §D
//! D-14..D-18).
//!
//! Runs commands via [`tokio::process::Command`] with `kill_on_drop(true)`,
//! a per-sandbox `tempfile::TempDir` workdir, env allowlist filtering, and a
//! wall-clock timeout. Emits a LOUD `tracing::warn!` on construction and on
//! the first streaming invocation (guarded by [`once_cell::sync::Once`] so
//! long-running sessions don't spam).
//!
//! **Never a silent fallback.** Reachable only via
//! [`crate::SandboxFactory::detect_with`] after the injected
//! [`crate::BypassConsent`] returns `true`.

pub(crate) mod env_filter;

use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Once};
use std::time::Duration;

use async_trait::async_trait;
use futures::stream::BoxStream;
use helios_core::error::HeliosResult;
use helios_core::tool::OutputStream;
use helios_core::traits::{Sandbox, SandboxCommand, SandboxEvent, SandboxLimits, SnapshotHandle};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;
use tokio::time::Instant;
use tokio_stream::wrappers::ReceiverStream;

use crate::config::HostExecConfig;
use crate::error::SandboxError;

/// Verbatim WARN template (CONTEXT D-18). Kept grep-able so downstream
/// metrics can count `HostExecSandbox` active occurrences.
pub(crate) const WARN_TEMPLATE: &str = "HostExecSandbox active — microsandbox unavailable; commands run directly on host with NO isolation";

/// Direct-exec sandbox reached only after [`crate::BypassConsent`] approval.
pub struct HostExecSandbox {
    cfg: HostExecConfig,
    reason: String,
    workdir: Arc<tempfile::TempDir>,
    warned_once: Arc<Once>,
    /// Parent-env snapshot captured at construction. `std::env::set_var` is
    /// `unsafe` under Rust 2024 + `#![forbid(unsafe_code)]`, so we snapshot
    /// once and pass through the filter.
    parent_env: Vec<(String, String)>,
}

impl HostExecSandbox {
    /// Construct a `HostExecSandbox` — emits the construction-time WARN and
    /// materializes the `TempDir` workdir.
    ///
    /// # Errors
    ///
    /// Returns [`SandboxError::MicrosandboxCreateFailed`] if `TempDir`
    /// creation fails; the enum variant is reused so the sandbox error
    /// taxonomy stays stable across backends.
    pub fn new(cfg: HostExecConfig, reason: impl Into<String>) -> Result<Self, SandboxError> {
        let reason = reason.into();
        tracing::warn!("{WARN_TEMPLATE} (reason: {reason})");
        let parent_env: Vec<(String, String)> = std::env::vars().collect();
        Self::new_inner(cfg, reason, parent_env)
    }

    /// Test-only constructor that lets callers inject a synthetic parent-env
    /// snapshot (production `set_var` is `unsafe` under `#![forbid(unsafe_code)]`).
    #[cfg(any(test, feature = "dangerous-test-helpers"))]
    #[doc(hidden)]
    pub fn new_with_env_snapshot(
        cfg: HostExecConfig,
        reason: impl Into<String>,
        snapshot: Vec<(String, String)>,
    ) -> Result<Self, SandboxError> {
        let reason = reason.into();
        tracing::warn!("{WARN_TEMPLATE} (reason: {reason})");
        Self::new_inner(cfg, reason, snapshot)
    }

    fn new_inner(
        cfg: HostExecConfig,
        reason: String,
        parent_env: Vec<(String, String)>,
    ) -> Result<Self, SandboxError> {
        let workdir =
            tempfile::TempDir::new().map_err(|e| SandboxError::MicrosandboxCreateFailed {
                source: Box::new(e),
            })?;
        Ok(Self {
            cfg,
            reason,
            workdir: Arc::new(workdir),
            warned_once: Arc::new(Once::new()),
            parent_env,
        })
    }

    /// Path of the `TempDir` workdir. Used by the Drop-unlinks test and by
    /// tools that need to materialize artifacts inside the sandbox root.
    #[must_use]
    pub fn workdir_path(&self) -> &Path {
        self.workdir.path()
    }

    /// Resolve `cwd` against the workdir root, rejecting any path with a
    /// `..` component (CONTEXT D-17).
    fn resolve_cwd(&self, cwd: Option<&Path>) -> Result<PathBuf, SandboxError> {
        let Some(rel) = cwd else {
            return Ok(self.workdir.path().to_path_buf());
        };
        for comp in rel.components() {
            if matches!(comp, Component::ParentDir) {
                return Err(SandboxError::PathEscape(rel.display().to_string()));
            }
        }
        Ok(self.workdir.path().join(rel))
    }
}

/// Spawn task that reads a piped stream line-by-line and forwards
/// [`SandboxEvent::Line`] to `tx`.
///
/// The reader is owned by the task; dropping the underlying child handle
/// closes the pipe and the task exits on EOF.
async fn pipe_lines<R>(reader: R, stream: OutputStream, tx: mpsc::Sender<SandboxEvent>)
where
    R: tokio::io::AsyncRead + Unpin + Send + 'static,
{
    let mut buf = BufReader::new(reader).lines();
    loop {
        match buf.next_line().await {
            Ok(Some(mut line)) => {
                // next_line strips the trailing \n — also strip a trailing
                // \r for DOS-style output.
                if line.ends_with('\r') {
                    line.pop();
                }
                if tx
                    .send(SandboxEvent::Line { stream, text: line })
                    .await
                    .is_err()
                {
                    return;
                }
            },
            Ok(None) | Err(_) => return,
        }
    }
}

#[async_trait]
impl Sandbox for HostExecSandbox {
    async fn exec(
        &self,
        cmd: SandboxCommand,
        limits: SandboxLimits,
    ) -> HeliosResult<BoxStream<'static, SandboxEvent>> {
        // LOUD WARN guarded so long-running sessions don't spam (D-18).
        let reason = self.reason.clone();
        self.warned_once.call_once(|| {
            tracing::warn!("{WARN_TEMPLATE} (exec reason: {reason})");
        });

        // Resolve cwd under the workdir root with `..` rejection (D-17).
        let cwd = self
            .resolve_cwd(cmd.cwd.as_deref())
            .map_err(Into::<helios_core::HeliosError>::into)?;

        // Filter env: parent snapshot (captured at construction, no unsafe
        // set_var) + caller-supplied overlay; secrets always dropped.
        let env = env_filter::filter_env(&self.parent_env, &cmd.env, &self.cfg.extra_allowlist);

        // Build the child process — kill_on_drop(true) ensures the child
        // dies if the stream handle is dropped mid-run (D-14).
        let mut child = Command::new(&cmd.cmd)
            .args(&cmd.args)
            .current_dir(&cwd)
            .env_clear()
            .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| SandboxError::MicrosandboxExecFailed {
                source: Box::new(e),
            })?;

        // Resolve effective timeout: per-exec overrides sandbox default.
        let timeout_ms = if limits.wall_timeout_ms > 0 {
            limits.wall_timeout_ms
        } else {
            self.cfg.wall_timeout_ms
        };
        let timeout = Duration::from_millis(timeout_ms);

        let stdout_pipe =
            child
                .stdout
                .take()
                .ok_or_else(|| SandboxError::MicrosandboxExecFailed {
                    source: Box::new(std::io::Error::other("stdout pipe missing")),
                })?;
        let stderr_pipe =
            child
                .stderr
                .take()
                .ok_or_else(|| SandboxError::MicrosandboxExecFailed {
                    source: Box::new(std::io::Error::other("stderr pipe missing")),
                })?;

        let (tx, rx) = mpsc::channel::<SandboxEvent>(256);

        // Started emitted before the pipes start flowing.
        let _ = tx.send(SandboxEvent::Started).await;

        // Spawn two line-readers + one waiter. Line readers exit on EOF;
        // the waiter races wait() against the wall-clock timeout.
        tokio::spawn(pipe_lines(stdout_pipe, OutputStream::Stdout, tx.clone()));
        tokio::spawn(pipe_lines(stderr_pipe, OutputStream::Stderr, tx.clone()));

        let tx_wait = tx;
        let start = Instant::now();
        tokio::spawn(async move {
            // Always emit a Finished event, even on timeout / IO error.
            let res = tokio::time::timeout(timeout, child.wait()).await;
            let wall_ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
            let exit_code = if let Ok(Ok(status)) = res {
                status.code().unwrap_or(-1)
            } else {
                let _ = child.kill().await;
                -1
            };
            let _ = tx_wait
                .send(SandboxEvent::Finished { exit_code, wall_ms })
                .await;
        });

        Ok(Box::pin(ReceiverStream::new(rx)))
    }

    async fn snapshot(&self) -> HeliosResult<SnapshotHandle> {
        Err(SandboxError::SnapshotUnsupported.into())
    }

    async fn restore(&self, _handle: &SnapshotHandle) -> HeliosResult<()> {
        Err(SandboxError::SnapshotUnsupported.into())
    }
}

#[cfg(test)]
mod tests {
    use super::{HostExecSandbox, WARN_TEMPLATE};
    use crate::config::HostExecConfig;

    #[test]
    fn warn_template_verbatim_matches_context_d18() {
        // D-18 fixes the wording. Catches typo regressions.
        assert!(WARN_TEMPLATE.starts_with("HostExecSandbox active"));
        assert!(WARN_TEMPLATE.contains("NO isolation"));
    }

    #[test]
    fn construction_materializes_tempdir() {
        let cfg = HostExecConfig::default();
        let sb = HostExecSandbox::new(cfg, "unit-test").expect("construct");
        assert!(sb.workdir_path().is_dir());
    }
}
