//! Unix-socket listener for the daemon IPC server (T1).
//!
//! Exposes `~/.helios/daemon.sock` and handles multiple concurrent clients.
//! Each client connection is served by [`handle_client`] on a dedicated Tokio
//! task. Messages are framed as JSON-lines (see [`crate::proto`]).
//!
//! # Graceful shutdown
//!
//! The listener loop checks `cancel.is_cancelled()` between accepts. Each
//! per-client task receives its own [`CancellationToken`] cloned from the
//! root so in-flight handlers drain within 5 s before the process exits.
//!
//! # Lock discipline
//!
//! No `std::sync::Mutex` / `RwLock` guards are held across `.await` points.
//! Shared state is accessed through `Arc<RwLock<…>>` with explicit
//! drop-before-await patterns. Satisfies `clippy::await_holding_lock`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::RwLock;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use tracing::{debug, error, info, warn};

use crate::proto::{DaemonMessage, DaemonStatus, decode, encode};

// ---------------------------------------------------------------------------
// Connection handler
// ---------------------------------------------------------------------------

/// Shared state threaded into each connection handler.
pub struct ServerState {
    /// Daemon version string.
    pub version: String,
    /// Optional sender for triggering a debounced commit of `~/.helios/`.
    ///
    /// Set when cloud sync is enabled. IPC handlers send on this channel to
    /// notify the debounced commit loop that settings have changed.
    pub sync_commit_tx: Option<mpsc::Sender<std::path::PathBuf>>,
}

impl ServerState {
    /// Create new state with the given version.
    pub fn new(version: impl Into<String>) -> Self {
        Self {
            version: version.into(),
            sync_commit_tx: None,
        }
    }
}

/// Handle a single connected client stream.
///
/// Reads JSON-lines from the client, processes each message, and writes
/// responses. Returns when the client disconnects or `cancel` fires.
///
/// # Errors
///
/// I/O errors are logged and cause the connection to close. Parse errors
/// are returned as [`DaemonMessage::ProtocolError`] frames.
pub async fn handle_client(
    stream: UnixStream,
    state: Arc<RwLock<ServerState>>,
    cancel: CancellationToken,
) {
    let (reader, mut writer) = stream.into_split();
    let mut lines = BufReader::new(reader).lines();

    loop {
        tokio::select! {
            // Graceful shutdown: stop reading and exit.
            () = cancel.cancelled() => {
                debug!("client handler cancelled — closing connection");
                break;
            }
            // Read next line from client.
            line_result = lines.next_line() => {
                match line_result {
                    Ok(None) => {
                        // Client closed the connection.
                        debug!("client disconnected (EOF)");
                        break;
                    }
                    Err(e) => {
                        warn!("socket read error: {e}");
                        break;
                    }
                    Ok(Some(line)) => {
                        let response = process_message(&line, &state).await;
                        match encode(&response) {
                            Ok(bytes) => {
                                if let Err(e) = writer.write_all(&bytes).await {
                                    warn!("socket write error: {e}");
                                    break;
                                }
                            }
                            Err(e) => {
                                error!("failed to encode response: {e}");
                                break;
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Process a single raw line from the client and produce a response message.
async fn process_message(line: &str, state: &Arc<RwLock<ServerState>>) -> DaemonMessage {
    match decode(line.as_bytes()) {
        Err(e) => DaemonMessage::ProtocolError {
            message: format!("parse error: {e}"),
        },
        Ok(msg) => dispatch(msg, state).await,
    }
}

/// Dispatch a parsed [`DaemonMessage`] to the appropriate handler.
async fn dispatch(msg: DaemonMessage, state: &Arc<RwLock<ServerState>>) -> DaemonMessage {
    match msg {
        DaemonMessage::Ping { nonce } => DaemonMessage::Pong { nonce },

        DaemonMessage::Shutdown => {
            info!("shutdown requested by client");
            // The main loop's CancellationToken propagation handles the actual
            // shutdown — we just acknowledge here.
            DaemonMessage::StatusReport {
                status: DaemonStatus::Offline,
                version: state.read().await.version.clone(),
            }
        },

        // Status query: not a distinct message type, but Ping serves this role.
        // Explicit StatusReport request is not in the protocol (daemon pushes it).
        _ => {
            let version = state.read().await.version.clone();
            DaemonMessage::StatusReport {
                status: DaemonStatus::Online,
                version,
            }
        },
    }
}

// ---------------------------------------------------------------------------
// Listener
// ---------------------------------------------------------------------------

/// Path to the daemon Unix socket.
///
/// Returns `~/.helios/daemon.sock` by joining the home directory.
/// Falls back to `/tmp/helios-daemon.sock` if home is unavailable.
#[must_use]
pub fn socket_path() -> PathBuf {
    dirs_path()
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join(".helios")
        .join("daemon.sock")
}

/// Home directory resolution from `$HOME`.
fn dirs_path() -> Option<PathBuf> {
    std::env::var("HOME").ok().map(PathBuf::from)
}

/// Run the Unix-socket listener loop.
///
/// Binds to `path`, accepts connections, and spawns a Tokio task per client.
/// Returns when `cancel` fires (graceful shutdown).
///
/// # Errors
///
/// Returns an error if the socket cannot be bound (e.g., permission denied,
/// stale lock file).
pub async fn run_listener(
    path: &Path,
    state: Arc<RwLock<ServerState>>,
    cancel: CancellationToken,
) -> Result<(), std::io::Error> {
    // Ensure parent directory exists.
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }

    // Remove stale socket file from a previous run.
    if path.exists() {
        tokio::fs::remove_file(path).await?;
    }

    let listener = UnixListener::bind(path)?;
    info!("daemon listening on {}", path.display());

    loop {
        tokio::select! {
            () = cancel.cancelled() => {
                info!("listener shutting down");
                // Clean up the socket file.
                let _ = std::fs::remove_file(path);
                return Ok(());
            }
            accept = listener.accept() => {
                match accept {
                    Ok((stream, _addr)) => {
                        let state_clone = Arc::clone(&state);
                        let client_cancel = cancel.clone();
                        tokio::spawn(handle_client(stream, state_clone, client_cancel));
                    }
                    Err(e) => {
                        error!("accept error: {e}");
                        // Continue — transient errors should not crash the listener.
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::DaemonMessage;
    use tempfile::tempdir;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::UnixStream;

    /// Helper: start a listener in the background and return its socket path.
    async fn start_test_server(dir: &std::path::Path) -> (PathBuf, CancellationToken) {
        let sock_path = dir.join("daemon.sock");
        let state = Arc::new(RwLock::new(ServerState::new("test-0.1")));
        let cancel = CancellationToken::new();
        let cancel_clone = cancel.clone();
        let sock_clone = sock_path.clone();
        tokio::spawn(async move {
            run_listener(&sock_clone, state, cancel_clone)
                .await
                .expect("listener should not error in test");
        });
        // Give the listener a moment to bind.
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        (sock_path, cancel)
    }

    /// Client can connect and receive a Pong for a Ping.
    #[tokio::test]
    async fn test_ping_pong_over_socket() {
        let dir = tempdir().expect("tempdir");
        let (sock_path, cancel) = start_test_server(dir.path()).await;

        let mut stream = UnixStream::connect(&sock_path)
            .await
            .expect("connect should succeed");

        let ping = DaemonMessage::Ping { nonce: 99 };
        let frame = encode(&ping).expect("encode");
        stream.write_all(&frame).await.expect("write ping");

        // Read the response line.
        let mut buf = Vec::new();
        let mut tmp = [0u8; 1];
        loop {
            stream.read_exact(&mut tmp).await.expect("read byte");
            if tmp[0] == b'\n' {
                break;
            }
            buf.push(tmp[0]);
        }

        let response = decode(&buf).expect("decode pong");
        assert_eq!(response, DaemonMessage::Pong { nonce: 99 });

        cancel.cancel();
    }

    /// Socket file is cleaned up on cancel (no stale socket after shutdown).
    #[tokio::test]
    async fn test_socket_cleanup_on_cancel() {
        let dir = tempdir().expect("tempdir");
        let (sock_path, cancel) = start_test_server(dir.path()).await;

        assert!(sock_path.exists(), "socket file should exist while running");
        cancel.cancel();
        // Allow the listener task to react.
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        assert!(
            !sock_path.exists(),
            "socket file should be removed after shutdown"
        );
    }

    /// Multiple clients can connect concurrently; each receives its own Pong.
    #[tokio::test]
    async fn test_multiple_concurrent_clients() {
        let dir = tempdir().expect("tempdir");
        let (sock_path, cancel) = start_test_server(dir.path()).await;

        let mut handles = Vec::new();
        for nonce in 0u64..4 {
            let path = sock_path.clone();
            handles.push(tokio::spawn(async move {
                let mut stream = UnixStream::connect(&path).await.expect("connect");
                let frame = encode(&DaemonMessage::Ping { nonce }).expect("encode");
                stream.write_all(&frame).await.expect("write");

                let mut buf = Vec::new();
                let mut tmp = [0u8; 1];
                loop {
                    stream.read_exact(&mut tmp).await.expect("read");
                    if tmp[0] == b'\n' {
                        break;
                    }
                    buf.push(tmp[0]);
                }
                let response = decode(&buf).expect("decode");
                assert_eq!(response, DaemonMessage::Pong { nonce });
            }));
        }

        for h in handles {
            h.await.expect("client task");
        }
        cancel.cancel();
    }

    /// `socket_path()` returns a path ending in `daemon.sock`.
    #[test]
    fn test_socket_path_ends_in_daemon_sock() {
        let path = socket_path();
        assert_eq!(
            path.file_name().and_then(|n| n.to_str()),
            Some("daemon.sock"),
            "socket path should end in daemon.sock"
        );
    }
}
