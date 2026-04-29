//! Top-level daemon orchestration — startup, shutdown, and worker coordination.
//!
//! [`Daemon`] is the root struct that owns the [`CancellationToken`] tree and
//! coordinates the socket listener, future scheduler loop, Telegram worker,
//! and sync worker. All workers share the root cancellation token so a single
//! `Daemon::shutdown()` call drains all concurrent operations.
//!
//! # Startup sequence
//!
//! 1. Load `~/.helios/daemon.toml` (defaults if missing).
//! 2. Ensure `~/.helios/` directory exists.
//! 3. Self-register as login item unless `no_login_item = true`.
//! 4. Start socket listener on `~/.helios/daemon.sock`.
//! 5. (Wave 2+) Start scheduler loop, Telegram worker, sync worker.
//!
//! # Graceful shutdown
//!
//! Signal handlers (`SIGTERM`, `SIGINT`) cancel the root token. Each worker
//! observes the token and exits its loop; the main task joins all workers
//! before the process exits.

use std::path::PathBuf;
use std::sync::Arc;

use tokio::sync::RwLock;
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};

use crate::config::DaemonConfig;
use crate::inbound_queue::InboundQueue;
use crate::login_item;
use crate::schedule_loop::run_schedule_loop;
use crate::socket::{ServerState, run_listener, socket_path};
use crate::sync::conflict::pull_and_resolve;
use crate::sync::repo::{debounced_commit_loop, init_if_absent};
use crate::telegram::load_token;
use crate::telegram_worker::{run_inbound_consumer, run_worker};

/// Version string exported from the crate.
pub const DAEMON_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Top-level daemon handle.
///
/// Create with [`Daemon::new`] or [`Daemon::from_config`], then call
/// [`Daemon::run`] to block until shutdown.
pub struct Daemon {
    /// Resolved daemon configuration.
    config: DaemonConfig,
    /// Root cancellation token — cancel to shut down all workers.
    cancel: CancellationToken,
    /// Resolved socket path (overrideable for tests).
    socket_path: PathBuf,
}

impl Daemon {
    /// Create a new daemon with default configuration.
    #[must_use]
    pub fn new() -> Self {
        Self {
            config: DaemonConfig::default(),
            cancel: CancellationToken::new(),
            socket_path: socket_path(),
        }
    }

    /// Create a daemon with a pre-loaded configuration.
    #[must_use]
    pub fn from_config(config: DaemonConfig) -> Self {
        Self {
            config,
            cancel: CancellationToken::new(),
            socket_path: socket_path(),
        }
    }

    /// Override the socket path (useful for tests with tempdir).
    #[must_use]
    pub fn with_socket_path(mut self, path: PathBuf) -> Self {
        self.socket_path = path;
        self
    }

    /// Return a clone of the root [`CancellationToken`].
    ///
    /// Callers can cancel this to initiate graceful shutdown from the outside
    /// (e.g., from signal handlers or IPC `Shutdown` message handlers).
    #[must_use]
    pub fn cancellation_token(&self) -> CancellationToken {
        self.cancel.clone()
    }

    /// Run the daemon until the root cancellation token fires.
    ///
    /// Blocks the calling task. Returns when all workers have stopped.
    ///
    /// # Errors
    ///
    /// Returns an error if the socket listener cannot bind.
    pub async fn run(&self) -> Result<(), std::io::Error> {
        info!("helios-daemon {} starting", DAEMON_VERSION);

        // Ensure ~/.helios/ directory exists.
        if let Some(parent) = self.socket_path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }

        // Self-register as login item (unless opted out).
        if self.config.daemon.auto_start && !self.config.daemon.no_login_item {
            let daemon_path = std::env::current_exe()
                .unwrap_or_else(|_| PathBuf::from("helios-daemon"))
                .to_string_lossy()
                .to_string();
            let sock = self.socket_path.to_string_lossy().to_string();
            if let Err(e) = login_item::register_login_item(&daemon_path, &sock).await {
                warn!("login item registration failed (non-fatal): {e}");
            }
        }

        // Shared server state.
        let state = Arc::new(RwLock::new(ServerState::new(DAEMON_VERSION)));

        // Start the cron scheduler loop.
        let scheduler_cancel = self.cancel.child_token();
        tokio::spawn(run_schedule_loop(scheduler_cancel));

        // Start the Telegram worker + inbound consumer when enabled and token present.
        if self.config.telegram.enabled {
            match load_token() {
                Ok(Some(token)) => {
                    let queue = InboundQueue::new();
                    let tg_config = self.config.telegram.clone();

                    let worker_cancel = self.cancel.child_token();
                    let worker_token = token.clone();
                    let worker_queue = Arc::clone(&queue);
                    tokio::spawn(async move {
                        run_worker(
                            worker_token,
                            tg_config,
                            worker_cancel,
                            crate::telegram::TELEGRAM_API_BASE,
                            worker_queue,
                        )
                        .await;
                    });

                    let consumer_cancel = self.cancel.child_token();
                    tokio::spawn(async move {
                        run_inbound_consumer(
                            queue,
                            token,
                            consumer_cancel,
                            crate::telegram::TELEGRAM_API_BASE,
                        )
                        .await;
                    });

                    info!("Telegram bridge started");
                },
                Ok(None) => {
                    warn!("Telegram enabled in config but no token stored — bridge disabled");
                },
                Err(e) => {
                    warn!("Telegram token load failed (bridge disabled): {e}");
                },
            }
        }

        // Start cloud sync when enabled.
        if self.config.sync.enabled {
            // Determine the ~/.helios/ home directory from the socket path parent.
            let helios_home = self
                .socket_path
                .parent()
                .map(|p| p.to_path_buf())
                .unwrap_or_else(|| PathBuf::from("."));

            // Init the git repo (idempotent).
            match tokio::task::spawn_blocking({
                let home = helios_home.clone();
                move || init_if_absent(&home)
            })
            .await
            {
                Ok(Ok(())) => info!("~/.helios/ git repo ready"),
                Ok(Err(e)) => warn!("sync: git init failed (non-fatal): {e}"),
                Err(e) => warn!("sync: spawn_blocking join error on init: {e}"),
            }

            // Pull + conflict-resolve on startup.
            if let Some(remote_url) = &self.config.sync.remote_url {
                let url = remote_url.clone();
                let home = helios_home.clone();
                match pull_and_resolve(&home, &url).await {
                    Ok(outcome) => info!("sync pull outcome: {outcome:?}"),
                    Err(e) => warn!("sync pull failed (non-fatal): {e}"),
                }
            }

            // Debounced commit loop (change events wired incrementally).
            let (commit_tx, commit_rx) = tokio::sync::mpsc::channel(64);
            let sync_cancel = self.cancel.child_token();
            let debounce_secs = self.config.sync.commit_debounce_secs;
            tokio::spawn(debounced_commit_loop(
                helios_home.clone(),
                commit_rx,
                std::time::Duration::from_secs(debounce_secs),
                sync_cancel,
            ));

            // Expose the commit sender on the state so IPC handlers can trigger commits.
            {
                let mut s = state.write().await;
                s.sync_commit_tx = Some(commit_tx);
            }

            info!("cloud sync worker started");
        }

        // Start the socket listener (blocks until cancelled).
        let listener_cancel = self.cancel.clone();
        let socket_path = self.socket_path.clone();
        run_listener(&socket_path, state, listener_cancel).await
    }

    /// Trigger graceful shutdown of the daemon.
    pub fn shutdown(&self) {
        info!("daemon shutdown requested");
        self.cancel.cancel();
    }
}

impl Default for Daemon {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for Daemon {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Daemon")
            .field("version", &DAEMON_VERSION)
            .field("socket_path", &self.socket_path)
            .finish_non_exhaustive()
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::UnixStream;

    use crate::proto::{DaemonMessage, decode, encode};

    /// Daemon starts with empty config and correct defaults.
    #[test]
    fn test_daemon_new_has_defaults() {
        let d = Daemon::new();
        assert!(d.config.daemon.auto_start);
        assert_eq!(d.config.daemon.log_level, "info");
        assert!(!d.config.daemon.no_login_item);
    }

    /// Daemon::from_config propagates non-default values.
    #[test]
    fn test_daemon_from_config_propagates_values() {
        let mut cfg = DaemonConfig::default();
        cfg.daemon.log_level = "debug".to_string();
        cfg.daemon.no_login_item = true;
        let d = Daemon::from_config(cfg);
        assert_eq!(d.config.daemon.log_level, "debug");
        assert!(d.config.daemon.no_login_item);
    }

    /// Daemon starts, accepts a Ping, and responds with Pong.
    #[tokio::test]
    async fn test_daemon_run_ping_pong() {
        let dir = tempdir().expect("tempdir");
        let sock = dir.path().join("daemon.sock");

        let mut cfg = DaemonConfig::default();
        cfg.daemon.auto_start = false; // skip login item in test
        cfg.daemon.no_login_item = true;

        let daemon = Daemon::from_config(cfg).with_socket_path(sock.clone());
        let cancel = daemon.cancellation_token();

        // Run in background.
        tokio::spawn(async move {
            let _ = daemon.run().await;
        });

        // Wait for socket to appear.
        tokio::time::sleep(std::time::Duration::from_millis(30)).await;

        let mut stream = UnixStream::connect(&sock).await.expect("connect");
        let ping = encode(&DaemonMessage::Ping { nonce: 7 }).expect("encode");
        stream.write_all(&ping).await.expect("write");

        let mut buf = Vec::new();
        let mut tmp = [0u8; 1];
        loop {
            stream.read_exact(&mut tmp).await.expect("read");
            if tmp[0] == b'\n' {
                break;
            }
            buf.push(tmp[0]);
        }

        let msg = decode(&buf).expect("decode");
        assert_eq!(msg, DaemonMessage::Pong { nonce: 7 });
        cancel.cancel();
    }

    /// Daemon::shutdown() causes the run() future to resolve.
    #[tokio::test]
    async fn test_daemon_shutdown_stops_run() {
        let dir = tempdir().expect("tempdir");
        let sock = dir.path().join("d.sock");

        let mut cfg = DaemonConfig::default();
        cfg.daemon.auto_start = false;
        cfg.daemon.no_login_item = true;

        let daemon = Arc::new(Daemon::from_config(cfg).with_socket_path(sock));
        let cancel = daemon.cancellation_token();

        let daemon_clone = Arc::clone(&daemon);
        let handle = tokio::spawn(async move {
            daemon_clone.run().await.expect("run");
        });

        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        cancel.cancel();

        // Should complete within 200ms after cancel.
        let timeout = tokio::time::timeout(std::time::Duration::from_millis(200), handle).await;
        assert!(timeout.is_ok(), "daemon should stop after cancel");
    }
}
