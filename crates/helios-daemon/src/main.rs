//! Helios daemon binary entry point.
//!
//! Parses `--socket <path>` and `--no-login-item` arguments, loads
//! `~/.helios/daemon.toml`, and runs the daemon until `SIGTERM` or `SIGINT`.

use std::path::PathBuf;

use helios_daemon::{Daemon, DaemonConfig};
use tracing::info;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Initialise tracing before anything else.
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    // Parse minimal CLI args without pulling in `clap` for the binary.
    let mut socket_override: Option<PathBuf> = None;
    let mut no_login_item = false;

    let args: Vec<String> = std::env::args().collect();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--socket" => {
                i += 1;
                if let Some(path) = args.get(i) {
                    socket_override = Some(PathBuf::from(path));
                }
            },
            "--no-login-item" => {
                no_login_item = true;
            },
            "--help" | "-h" => {
                eprintln!("Usage: helios-daemon [--socket <path>] [--no-login-item]");
                std::process::exit(0);
            },
            _ => {},
        }
        i += 1;
    }

    // Load configuration from ~/.helios/daemon.toml.
    let mut config: DaemonConfig = helios_daemon::config::load().await.unwrap_or_else(|e| {
        tracing::warn!("failed to load daemon config (using defaults): {e}");
        DaemonConfig::default()
    });

    if no_login_item {
        config.daemon.no_login_item = true;
    }

    // Build daemon, optionally overriding the socket path.
    let mut daemon = Daemon::from_config(config);
    if let Some(sock) = socket_override {
        daemon = daemon.with_socket_path(sock);
    }

    let cancel = daemon.cancellation_token();

    // Install signal handler for graceful shutdown.
    let cancel_for_signal = cancel.clone();
    tokio::spawn(async move {
        wait_for_signal().await;
        info!("signal received — initiating graceful shutdown");
        cancel_for_signal.cancel();
    });

    daemon.run().await?;
    info!("helios-daemon exited cleanly");
    Ok(())
}

/// Wait for SIGTERM or SIGINT (Unix) or Ctrl-C (Windows).
async fn wait_for_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut sigterm = signal(SignalKind::terminate()).expect("SIGTERM handler");
        let mut sigint = signal(SignalKind::interrupt()).expect("SIGINT handler");
        tokio::select! {
            _ = sigterm.recv() => {}
            _ = sigint.recv() => {}
        }
    }
    #[cfg(not(unix))]
    {
        tokio::signal::ctrl_c().await.expect("Ctrl-C handler");
    }
}
