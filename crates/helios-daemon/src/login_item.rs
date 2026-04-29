//! Login-item self-registration for the helios-daemon.
//!
//! # macOS (launchd user domain)
//!
//! Generates a `launchd` plist to `~/Library/LaunchAgents/dev.helios.daemon.plist`
//! and registers it via `launchctl load` (user-domain; no elevated permissions).
//!
//! # Linux (systemd user units)
//!
//! Generates a `systemd --user` unit to
//! `~/.config/systemd/user/helios-daemon.service` and enables it via
//! `systemctl --user enable --now`.
//!
//! # Windows
//!
//! Best-effort: deferred to v1.2. Logs a warning and returns `Ok(())`.
//!
//! # Test-by-hand procedure (macOS)
//!
//! After first daemon start:
//! ```text
//! launchctl list | grep helios
//! ```
//! Expected: `dev.helios.daemon` appears with PID column non-zero.
//! After reboot, verify the daemon auto-starts.
//!
//! Unit tests in this module exercise **plist/unit-file generation only**,
//! not actual `launchctl load` invocation (environment-dependent).

use std::path::PathBuf;
use thiserror::Error;
use tracing::{info, warn};

/// Errors from login-item registration.
#[derive(Debug, Error)]
pub enum LoginItemError {
    /// Could not determine home / config directory.
    #[error("home directory not available: {0}")]
    NoHome(String),
    /// Failed to write the plist / unit file.
    #[error("failed to write login-item config: {0}")]
    Io(#[from] std::io::Error),
    /// The `launchctl` / `systemctl` / `schtasks` command failed.
    #[error("registration command failed: {0}")]
    CommandFailed(String),
}

/// Result type for this module.
pub type LoginItemResult<T> = Result<T, LoginItemError>;

// ---------------------------------------------------------------------------
// macOS launchd plist
// ---------------------------------------------------------------------------

/// Generate the launchd plist XML string for `dev.helios.daemon`.
///
/// # Arguments
///
/// * `daemon_path` — absolute path to the `helios-daemon` binary.
/// * `socket_path` — absolute path for the daemon's Unix socket.
///
/// The returned string is a complete, valid XML plist that can be written
/// directly to `~/Library/LaunchAgents/dev.helios.daemon.plist`.
///
/// This function is **pure** — no I/O, no side effects. Unit-testable.
#[must_use]
pub fn generate_launchd_plist(daemon_path: &str, socket_path: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\"\n\
         \x20 \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n\
         <dict>\n\
         \x20   <key>Label</key>\n\
         \x20   <string>dev.helios.daemon</string>\n\
         \n\
         \x20   <key>ProgramArguments</key>\n\
         \x20   <array>\n\
         \x20       <string>{daemon_path}</string>\n\
         \x20       <string>--socket</string>\n\
         \x20       <string>{socket_path}</string>\n\
         \x20   </array>\n\
         \n\
         \x20   <key>RunAtLoad</key>\n\
         \x20   <true/>\n\
         \n\
         \x20   <key>KeepAlive</key>\n\
         \x20   <dict>\n\
         \x20       <key>SuccessfulExit</key>\n\
         \x20       <false/>\n\
         \x20   </dict>\n\
         \n\
         \x20   <key>StandardOutPath</key>\n\
         \x20   <string>/tmp/helios-daemon.log</string>\n\
         \n\
         \x20   <key>StandardErrorPath</key>\n\
         \x20   <string>/tmp/helios-daemon-err.log</string>\n\
         \n\
         \x20   <key>ProcessType</key>\n\
         \x20   <string>Background</string>\n\
         </dict>\n\
         </plist>\n"
    )
}

/// Write the launchd plist and run `launchctl load` to register the daemon.
///
/// No-op (logs a warning) if called on non-macOS platforms.
///
/// # Errors
///
/// Returns `LoginItemError::NoHome` when `$HOME` is not set,
/// `LoginItemError::Io` on file-write failures, or
/// `LoginItemError::CommandFailed` when `launchctl load` exits non-zero.
pub async fn register_launchd(daemon_path: &str, socket_path: &str) -> LoginItemResult<()> {
    #[cfg(target_os = "macos")]
    {
        let home = home_dir()?;
        let launch_agents = home.join("Library").join("LaunchAgents");
        tokio::fs::create_dir_all(&launch_agents).await?;

        let plist_path = launch_agents.join("dev.helios.daemon.plist");
        let plist_content = generate_launchd_plist(daemon_path, socket_path);
        tokio::fs::write(&plist_path, plist_content.as_bytes()).await?;
        info!("wrote launchd plist to {}", plist_path.display());

        let output = tokio::process::Command::new("launchctl")
            .args(["load", "-w", plist_path.to_str().unwrap_or_default()])
            .output()
            .await
            .map_err(|e| LoginItemError::CommandFailed(e.to_string()))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(LoginItemError::CommandFailed(format!(
                "launchctl load failed: {stderr}"
            )));
        }
        info!("launchd login item registered: dev.helios.daemon");
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = daemon_path;
        let _ = socket_path;
        warn!("register_launchd called on non-macOS platform — skipping");
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Linux systemd user unit
// ---------------------------------------------------------------------------

/// Generate a systemd user service unit file string for `helios-daemon`.
///
/// This function is **pure** — no I/O, no side effects. Unit-testable.
///
/// # Arguments
///
/// * `daemon_path` — absolute path to the `helios-daemon` binary.
/// * `socket_path` — absolute path for the daemon's Unix socket.
#[must_use]
pub fn generate_systemd_unit(daemon_path: &str, socket_path: &str) -> String {
    format!(
        "[Unit]\n\
         Description=Helios background daemon (schedules, Telegram, sync)\n\
         After=network.target\n\
         \n\
         [Service]\n\
         Type=simple\n\
         ExecStart={daemon_path} --socket {socket_path}\n\
         Restart=on-failure\n\
         RestartSec=5s\n\
         StandardOutput=journal\n\
         StandardError=journal\n\
         \n\
         [Install]\n\
         WantedBy=default.target\n"
    )
}

/// Write the systemd user unit file and enable the service.
///
/// No-op (logs a warning) on non-Linux platforms.
///
/// # Errors
///
/// Returns `LoginItemError::NoHome` when `$HOME` is not set,
/// `LoginItemError::Io` on file-write failures, or
/// `LoginItemError::CommandFailed` when `systemctl enable` exits non-zero.
#[allow(clippy::unused_async)] // async needed for Linux branch; non-Linux branch is sync
pub async fn register_systemd(daemon_path: &str, socket_path: &str) -> LoginItemResult<()> {
    #[cfg(target_os = "linux")]
    {
        let home = home_dir()?;
        let unit_dir = home.join(".config").join("systemd").join("user");
        tokio::fs::create_dir_all(&unit_dir).await?;

        let unit_path = unit_dir.join("helios-daemon.service");
        let unit_content = generate_systemd_unit(daemon_path, socket_path);
        tokio::fs::write(&unit_path, unit_content.as_bytes()).await?;
        info!("wrote systemd unit to {}", unit_path.display());

        let output = tokio::process::Command::new("systemctl")
            .args(["--user", "enable", "--now", "helios-daemon.service"])
            .output()
            .await
            .map_err(|e| LoginItemError::CommandFailed(e.to_string()))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(LoginItemError::CommandFailed(format!(
                "systemctl enable failed: {stderr}"
            )));
        }
        info!("systemd login item registered: helios-daemon.service");
        Ok(())
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = daemon_path;
        let _ = socket_path;
        warn!("register_systemd called on non-Linux platform — skipping");
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Cross-platform dispatch
// ---------------------------------------------------------------------------

/// Register the daemon as a login item on the current platform.
///
/// Dispatches to [`register_launchd`] (macOS), [`register_systemd`] (Linux),
/// or a best-effort no-op (Windows / other).
///
/// # Errors
///
/// Passes through platform-specific errors.
pub async fn register_login_item(daemon_path: &str, socket_path: &str) -> LoginItemResult<()> {
    #[cfg(target_os = "macos")]
    return register_launchd(daemon_path, socket_path).await;

    #[cfg(target_os = "linux")]
    return register_systemd(daemon_path, socket_path).await;

    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = daemon_path;
        let _ = socket_path;
        warn!(
            "login-item self-registration not supported on this platform (Windows best-effort deferred to v1.2)"
        );
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

/// Resolve the user home directory from `$HOME`.
fn home_dir() -> LoginItemResult<PathBuf> {
    std::env::var("HOME")
        .map(PathBuf::from)
        .map_err(|e| LoginItemError::NoHome(e.to_string()))
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// Launchd plist contains required keys and injected paths.
    #[test]
    fn test_generate_launchd_plist_contains_required_keys() {
        let plist = generate_launchd_plist("/usr/local/bin/helios-daemon", "/tmp/daemon.sock");

        assert!(
            plist.contains("dev.helios.daemon"),
            "plist must contain the Label"
        );
        assert!(
            plist.contains("/usr/local/bin/helios-daemon"),
            "plist must contain the daemon binary path"
        );
        assert!(
            plist.contains("/tmp/daemon.sock"),
            "plist must contain the socket path"
        );
        assert!(
            plist.contains("<key>RunAtLoad</key>"),
            "plist must have RunAtLoad"
        );
        assert!(plist.contains("<true/>"), "RunAtLoad must be true");
        assert!(
            plist.contains("<key>KeepAlive</key>"),
            "plist must have KeepAlive"
        );
    }

    /// Launchd plist is well-formed XML (starts with XML declaration).
    #[test]
    fn test_generate_launchd_plist_is_valid_xml() {
        let plist = generate_launchd_plist("/bin/daemon", "/var/run/sock");
        assert!(
            plist.starts_with("<?xml"),
            "plist must start with XML declaration"
        );
        assert!(plist.contains("<!DOCTYPE plist"), "plist must have DOCTYPE");
        assert!(
            plist.contains("</plist>"),
            "plist must close the plist element"
        );
    }

    /// Systemd unit contains required sections and injected paths.
    #[test]
    fn test_generate_systemd_unit_contains_required_sections() {
        let unit = generate_systemd_unit("/usr/bin/helios-daemon", "~/.helios/daemon.sock");

        assert!(unit.contains("[Unit]"), "must have [Unit] section");
        assert!(unit.contains("[Service]"), "must have [Service] section");
        assert!(unit.contains("[Install]"), "must have [Install] section");
        assert!(
            unit.contains("ExecStart=/usr/bin/helios-daemon"),
            "must contain ExecStart with daemon path"
        );
        assert!(
            unit.contains("~/.helios/daemon.sock"),
            "must contain socket path in ExecStart"
        );
        assert!(
            unit.contains("Restart=on-failure"),
            "must have Restart=on-failure"
        );
        assert!(
            unit.contains("WantedBy=default.target"),
            "must target default.target"
        );
    }

    /// Systemd unit ExecStart line includes both path and --socket arg.
    #[test]
    fn test_generate_systemd_unit_exec_start_includes_socket_arg() {
        let unit = generate_systemd_unit("/opt/helios/helios-daemon", "/run/helios/daemon.sock");
        assert!(
            unit.contains("ExecStart=/opt/helios/helios-daemon --socket /run/helios/daemon.sock"),
            "ExecStart must include daemon path and --socket argument"
        );
    }

    /// Launchd plist ProgramArguments array contains --socket arg.
    #[test]
    fn test_generate_launchd_plist_includes_socket_arg() {
        let plist = generate_launchd_plist("/bin/helios-daemon", "/run/daemon.sock");
        assert!(
            plist.contains("<string>--socket</string>"),
            "plist ProgramArguments must include --socket"
        );
        assert!(
            plist.contains("<string>/run/daemon.sock</string>"),
            "plist must include socket path in ProgramArguments"
        );
    }
}
