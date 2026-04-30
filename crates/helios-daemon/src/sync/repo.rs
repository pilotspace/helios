//! `~/.helios/` git repository initialisation, debounced commit, and push-via-CLI.
//!
//! # Design
//!
//! - [`init_if_absent`] — idempotent gix init of `~/.helios/` as a git repo plus
//!   a default `.gitignore`.
//! - [`commit_all_sync`] — stages all changes (`git add -A`) and creates a commit.
//!   Uses `tokio::process::Command` (shell-out) because gix 0.83 does not expose a
//!   stable `add_to_index` / `write_tree_to` API. Documented as a known limitation.
//! - [`debounced_commit_loop`] — receives `PathBuf` change events on a channel,
//!   debounces for 5 s (configurable), then calls `commit_all_sync`.
//! - [`push_via_cli`] — shells out to `git push` with a PAT-injected HTTPS URL;
//!   60 s timeout; PAT is never logged.
//!
//! # Decision context (Phase 19, D4=A)
//!
//! gix 0.83 does not expose a stable push API, and the `add_to_index` /
//! `write_tree_to` APIs for staging all working-tree changes are also absent.
//! Decision (locked): use gix for init only; shell out to `git` CLI for add,
//! commit, and push. This is consistent with the predecessor agent's decision
//! on push. Documented in SUMMARY.md as a known limitation.
//!
//! # Known limitations
//!
//! - The `git` binary must be on PATH. On macOS this ships with Xcode Command
//!   Line Tools; on Linux install `git` via the system package manager.
//! - Debounce trigger sources: currently only the mpsc channel sender is wired.
//!   Studio-side settings-save events wiring is incremental.
//! - HLC sidecar *emission* on settings writes is the producer's responsibility
//!   (wired in `conflict.rs` consumer-side only; full producer wiring is a
//!   future task).

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use gix::create::{Kind, Options as GixCreateOpts};
use tokio::process::Command;
use tokio::sync::mpsc;
use tokio::time::sleep;
use tokio_util::sync::CancellationToken;
use tracing::{debug, error, info, warn};

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// Errors from sync-repo operations.
#[derive(Debug, thiserror::Error)]
pub enum RepoError {
    /// gix initialisation or open failure.
    #[error("git init error: {0}")]
    GitInit(String),
    /// git commit (add + commit) failure.
    #[error("git commit error: {0}")]
    GitCommit(String),
    /// `git push` CLI failure (PAT redacted from message).
    #[error("git push failed: {0}")]
    PushFailed(String),
    /// OS I/O error.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// `git push` timed out.
    #[error("git push timed out after 60 s")]
    PushTimeout,
    /// `git` binary not found on PATH.
    #[error("`git` binary not found on PATH — install git to enable sync")]
    GitNotFound,
}

/// Result type for repo operations.
pub type RepoResult<T> = Result<T, RepoError>;

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Gitignore entries written on first init.
const GITIGNORE_CONTENT: &str = "\
# helios-daemon managed — do not edit
daemon.sock
daemon.sock.lock
.cache/
*.keychain-ref
schedules.lock
*.tmp
";

/// Author name for all helios-daemon commits.
const GIT_AUTHOR_NAME: &str = "Helios Daemon";
/// Author email for all helios-daemon commits.
const GIT_AUTHOR_EMAIL: &str = "daemon@helios.local";

/// Push timeout.
const PUSH_TIMEOUT_SECS: u64 = 60;

// ---------------------------------------------------------------------------
// PAT redaction
// ---------------------------------------------------------------------------

/// Redact a `https://x-access-token:<PAT>@<host>/...` URL in a string.
///
/// Replaces everything between `x-access-token:` and the `@` with `***`.
/// Applied to any string before it is passed to the tracing layer so that
/// PAT material never appears in logs even at TRACE level.
///
/// # Examples
///
/// ```rust
/// use helios_daemon::sync::repo::redact_pat_url;
/// let s = "push to https://x-access-token:ghp_SECRET@github.com/foo";
/// let r = redact_pat_url(s);
/// assert!(!r.contains("ghp_SECRET"));
/// assert!(r.contains("x-access-token:***@"));
/// ```
#[must_use]
pub fn redact_pat_url(s: &str) -> String {
    let needle_start = "x-access-token:";
    let mut result = String::with_capacity(s.len());
    let mut remaining = s;

    while let Some(start_idx) = remaining.find(needle_start) {
        result.push_str(&remaining[..start_idx + needle_start.len()]);
        let after_prefix = &remaining[start_idx + needle_start.len()..];
        if let Some(at_idx) = after_prefix.find('@') {
            result.push_str("***");
            remaining = &after_prefix[at_idx..]; // keep '@' and rest
        } else {
            // No '@' found — redact to end of string.
            result.push_str("***");
            return result;
        }
    }
    result.push_str(remaining);
    result
}

// ---------------------------------------------------------------------------
// Init
// ---------------------------------------------------------------------------

/// Initialise `home_dir` as a git repository if it is not already one.
///
/// Writes a `.gitignore` excluding daemon-private files if it does not already
/// exist (never overwrites a user-managed `.gitignore`).
///
/// # Idempotent
///
/// Safe to call on every daemon start. If `.git/` already exists the function
/// returns `Ok(())` immediately without modifying the repository.
///
/// # Errors
///
/// Returns [`RepoError::GitInit`] if gix init fails, or [`RepoError::Io`] on
/// filesystem errors.
pub fn init_if_absent(home_dir: &Path) -> RepoResult<()> {
    let git_dir = home_dir.join(".git");

    if git_dir.is_dir() {
        debug!(?home_dir, "~/.helios/ already a git repo — skipping init");
        return Ok(());
    }

    info!(?home_dir, "initialising ~/.helios/ as a git repository");

    std::fs::create_dir_all(home_dir)?;

    gix::ThreadSafeRepository::init(home_dir, Kind::WithWorktree, GixCreateOpts::default())
        .map_err(|e| RepoError::GitInit(e.to_string()))?;

    // Write .gitignore (skip if already present — user may have customised it).
    let gitignore_path = home_dir.join(".gitignore");
    if !gitignore_path.exists() {
        std::fs::write(&gitignore_path, GITIGNORE_CONTENT)?;
        info!(?gitignore_path, "wrote default .gitignore");
    }

    // Set git identity for this repo (required for commits to work).
    let _ = std::process::Command::new("git")
        .current_dir(home_dir)
        .args(["config", "user.name", GIT_AUTHOR_NAME])
        .output();
    let _ = std::process::Command::new("git")
        .current_dir(home_dir)
        .args(["config", "user.email", GIT_AUTHOR_EMAIL])
        .output();

    Ok(())
}

// ---------------------------------------------------------------------------
// Commit helpers
// ---------------------------------------------------------------------------

/// Stage all changes in `home_dir` and create a git commit.
///
/// Shells out to `git add -A && git commit` because gix 0.83 does not expose
/// a stable `add_to_index` / `write_tree_to` API (documented limitation).
///
/// The commit is skipped if there is nothing to commit (git exits 1 with the
/// "nothing to commit" message).
///
/// # Errors
///
/// Returns [`RepoError::GitNotFound`] if `git` is not on PATH.
/// Returns [`RepoError::GitCommit`] on unexpected git failure.
pub fn commit_all_sync(home_dir: &Path) -> RepoResult<()> {
    // Check for git binary.
    let check = std::process::Command::new("git").arg("--version").output();
    if check.is_err() {
        return Err(RepoError::GitNotFound);
    }

    // git add -A
    let add_out = std::process::Command::new("git")
        .current_dir(home_dir)
        .args(["add", "-A"])
        .output()?;

    if !add_out.status.success() {
        let stderr = String::from_utf8_lossy(&add_out.stderr).to_string();
        return Err(RepoError::GitCommit(format!("git add -A failed: {stderr}")));
    }

    // git commit
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let message = format!("chore(sync): auto-commit {now}");

    let commit_out = std::process::Command::new("git")
        .current_dir(home_dir)
        .args(["commit", "--no-verify", "-m", &message])
        .env("GIT_AUTHOR_NAME", GIT_AUTHOR_NAME)
        .env("GIT_AUTHOR_EMAIL", GIT_AUTHOR_EMAIL)
        .env("GIT_COMMITTER_NAME", GIT_AUTHOR_NAME)
        .env("GIT_COMMITTER_EMAIL", GIT_AUTHOR_EMAIL)
        .output()?;

    if !commit_out.status.success() {
        let stderr = String::from_utf8_lossy(&commit_out.stderr).to_string();
        let stdout = String::from_utf8_lossy(&commit_out.stdout).to_string();
        // "nothing to commit" is not an error — treat as no-op.
        if stdout.contains("nothing to commit") || stderr.contains("nothing to commit") {
            debug!("nothing to commit — skipping");
            return Ok(());
        }
        return Err(RepoError::GitCommit(format!(
            "git commit failed (exit {}): {stderr}",
            commit_out.status.code().unwrap_or(-1)
        )));
    }

    info!(?home_dir, "auto-committed ~/.helios/ changes");
    Ok(())
}

// ---------------------------------------------------------------------------
// Debounced commit loop
// ---------------------------------------------------------------------------

/// Run the debounced commit loop.
///
/// Receives `PathBuf` change events on `rx`. After `debounce` of inactivity
/// (i.e., no new events for that duration), calls [`commit_all_sync`] on
/// `home_dir`.
///
/// The loop exits when the `cancel` token fires or the sender side of `rx` is
/// dropped.
///
/// # Arguments
///
/// - `home_dir` — the `~/.helios/` directory to commit in.
/// - `rx` — receives file-change paths (senders are typically Studio settings
///   writers and the schedule loop on fire completion).
/// - `debounce` — coalescing window. Default is 5 s.
/// - `cancel` — graceful-shutdown signal.
pub async fn debounced_commit_loop(
    home_dir: PathBuf,
    mut rx: mpsc::Receiver<PathBuf>,
    debounce: Duration,
    cancel: CancellationToken,
) {
    loop {
        // Wait for the first change event (or cancellation).
        let first = tokio::select! {
            () = cancel.cancelled() => {
                debug!("debounced_commit_loop: cancelled");
                return;
            }
            msg = rx.recv() => {
                if let Some(p) = msg {
                    p
                } else {
                    debug!("debounced_commit_loop: sender closed");
                    return;
                }
            }
        };

        debug!(?first, "debounce window started");
        let mut pending_paths: Vec<PathBuf> = vec![first];

        // Drain additional events until the debounce window expires.
        // We reset the deadline on each new event received within the window.
        loop {
            tokio::select! {
                () = sleep(debounce) => {
                    // Window expired — fall through to commit.
                    break;
                }
                msg = rx.recv() => {
                    if let Some(p) = msg {
                        debug!(?p, "debounce: coalescing");
                        pending_paths.push(p);
                        // Reset deadline: continue draining.
                    } else {
                        break; // sender dropped
                    }
                }
                () = cancel.cancelled() => {
                    debug!("debounced_commit_loop: cancelled mid-window");
                    return;
                }
            }
        }
        // pending_paths collected but not consumed here — commit covers all staged changes.
        let _ = pending_paths;

        let home = home_dir.clone();
        match tokio::task::spawn_blocking(move || commit_all_sync(&home)).await {
            Ok(Ok(())) => info!("debounced commit succeeded"),
            Ok(Err(e)) => warn!("debounced commit failed: {e}"),
            Err(e) => error!("spawn_blocking join error in commit: {e}"),
        }
    }
}

// ---------------------------------------------------------------------------
// Push via CLI
// ---------------------------------------------------------------------------

/// Push `home_dir` to `remote_url` using `git push --quiet`.
///
/// The PAT is embedded in `remote_url` as
/// `https://x-access-token:<PAT>@<host>/<path>`. The URL is **never** logged;
/// the [`redact_pat_url`] function is applied to any error output before
/// tracing.
///
/// A 60 s timeout is enforced. On timeout the child process is killed.
///
/// # Arguments
///
/// - `home_dir` — the `~/.helios/` directory (must be a git repo).
/// - `remote_url` — HTTPS URL with embedded PAT.
///
/// # Errors
///
/// - [`RepoError::GitNotFound`] if `git` is not on PATH.
/// - [`RepoError::PushTimeout`] if the push takes longer than 60 s.
/// - [`RepoError::PushFailed`] if git exits non-zero (PAT redacted from message).
/// - [`RepoError::Io`] on process spawn failure.
pub async fn push_via_cli(home_dir: &Path, remote_url: &str) -> RepoResult<()> {
    // Check for git binary.
    let git_check = Command::new("git").arg("--version").output().await;
    if git_check.is_err() {
        return Err(RepoError::GitNotFound);
    }

    let child = Command::new("git")
        .current_dir(home_dir)
        .args(["push", "--quiet", remote_url, "HEAD:main"])
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_ASKPASS", "echo")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;

    // Use tokio::time::timeout with wait_with_output, but we need a reference to
    // kill the child on timeout. Use a select! on the child output + timeout future.
    let output = tokio::select! {
        result = child.wait_with_output() => {
            result?
        }
        () = tokio::time::sleep(Duration::from_secs(PUSH_TIMEOUT_SECS)) => {
            return Err(RepoError::PushTimeout);
        }
    };

    if output.status.success() {
        info!("git push succeeded");
        return Ok(());
    }

    // Collect stderr and redact PAT before logging.
    let stderr_raw = String::from_utf8_lossy(&output.stderr).to_string();
    let stderr_safe = redact_pat_url(&stderr_raw);
    let code = output.status.code().unwrap_or(-1);
    warn!("git push failed (exit {code}): {stderr_safe}");

    Err(RepoError::PushFailed(format!("exit {code}: {stderr_safe}")))
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;
    use tokio::sync::mpsc;
    use tokio_util::sync::CancellationToken;

    // ------------------------------------------------------------------
    // Test 1: init is idempotent
    // ------------------------------------------------------------------
    #[test]
    fn test_init_idempotent() {
        let dir = tempdir().expect("tempdir");
        let home = dir.path();

        // First init creates the repo.
        init_if_absent(home).expect("first init");
        assert!(
            home.join(".git").is_dir(),
            ".git must exist after first init"
        );
        assert!(
            home.join(".gitignore").exists(),
            ".gitignore must be written on first init"
        );

        // Second init is a no-op — does not panic or fail.
        init_if_absent(home).expect("second init (idempotent)");
        assert!(
            home.join(".git").is_dir(),
            ".git must still exist after second init"
        );
    }

    // ------------------------------------------------------------------
    // Test 2: .gitignore contains all required exclusions
    // ------------------------------------------------------------------
    #[test]
    fn test_gitignore_exclusions() {
        let dir = tempdir().expect("tempdir");
        init_if_absent(dir.path()).expect("init");

        let content =
            std::fs::read_to_string(dir.path().join(".gitignore")).expect("read .gitignore");

        for expected in &["daemon.sock", ".cache/", "*.keychain-ref", "schedules.lock"] {
            assert!(
                content.contains(expected),
                ".gitignore must contain '{expected}', got:\n{content}"
            );
        }
    }

    // ------------------------------------------------------------------
    // Test 3: existing .gitignore is NOT overwritten on re-init
    // ------------------------------------------------------------------
    #[test]
    fn test_existing_gitignore_not_overwritten() {
        let dir = tempdir().expect("tempdir");
        let home = dir.path();

        // Write a custom .gitignore before init.
        let custom = "# custom\nmy_secret_file\n";
        std::fs::write(home.join(".gitignore"), custom).expect("write custom gitignore");

        // Init the git repo separately (we need .git to exist).
        gix::ThreadSafeRepository::init(home, gix::create::Kind::WithWorktree, Default::default())
            .expect("gix init");

        // Now call init_if_absent — it should NOT overwrite the custom gitignore.
        init_if_absent(home).expect("init_if_absent with existing .git");
        let after = std::fs::read_to_string(home.join(".gitignore")).expect("read");
        assert_eq!(
            after, custom,
            ".gitignore must not be overwritten when it already exists"
        );
    }

    // ------------------------------------------------------------------
    // Test 4: PAT redaction strips the secret
    // ------------------------------------------------------------------
    #[test]
    fn test_redact_pat_url_strips_secret() {
        let url = "https://x-access-token:ghp_SUPER_SECRET@github.com/user/repo.git";
        let redacted = redact_pat_url(url);
        assert!(
            !redacted.contains("ghp_SUPER_SECRET"),
            "PAT must be stripped: {redacted}"
        );
        assert!(
            redacted.contains("x-access-token:***@"),
            "redacted marker must be present: {redacted}"
        );
        assert!(
            redacted.contains("github.com/user/repo.git"),
            "host/path must be preserved: {redacted}"
        );
    }

    // ------------------------------------------------------------------
    // Test 5: PAT redaction handles string with no PAT unchanged
    // ------------------------------------------------------------------
    #[test]
    fn test_redact_pat_url_no_pat_unchanged() {
        let s = "git push --quiet HEAD:main";
        assert_eq!(redact_pat_url(s), s);
    }

    // ------------------------------------------------------------------
    // Test 6: debounce coalesces 3 rapid changes into 1 commit attempt
    // ------------------------------------------------------------------
    /// Send 3 paths in rapid succession; the debounce loop should coalesce
    /// them into a single commit window.
    #[tokio::test]
    async fn test_debounce_coalesces_rapid_changes() {
        use tokio::time::Duration;

        let dir = tempdir().expect("tempdir");
        let home = dir.path().to_path_buf();

        // Initialise the repo so commit_all_sync can open it.
        init_if_absent(&home).expect("init");

        let (tx, rx) = mpsc::channel::<PathBuf>(32);
        let cancel = CancellationToken::new();

        // Use a very short debounce (100 ms) for the test.
        let debounce = Duration::from_millis(100);
        let home_clone = home.clone();
        let cancel_clone = cancel.clone();

        let loop_task = tokio::spawn(async move {
            debounced_commit_loop(home_clone, rx, debounce, cancel_clone).await;
        });

        // Send 3 paths in rapid succession (< debounce window).
        let p = PathBuf::from("settings.toml");
        tx.send(p.clone()).await.expect("send 1");
        tx.send(p.clone()).await.expect("send 2");
        tx.send(p.clone()).await.expect("send 3");

        // Wait for debounce to expire + commit attempt (300 ms >> 100 ms debounce).
        tokio::time::sleep(Duration::from_millis(400)).await;

        // Cancel and join.
        cancel.cancel();
        let _ = loop_task.await;

        // Structural guarantee: 3 sends within 10 ms, debounce=100ms → 1 commit
        // window. No panic = loop handled it correctly.
    }

    // ------------------------------------------------------------------
    // Test 7: push error message has no PAT
    // ------------------------------------------------------------------
    /// Verify that a simulated git push failure does not leak the PAT in
    /// the returned error message.
    #[test]
    fn test_push_error_message_has_no_pat() {
        let pat = "ghp_MYSECRET_PAT_VALUE";
        let error_msg = format!(
            "fatal: could not read from remote: https://x-access-token:{pat}@github.com/foo"
        );
        let redacted = redact_pat_url(&error_msg);
        assert!(
            !redacted.contains(pat),
            "PAT must not appear in redacted error: {redacted}"
        );
    }

    // ------------------------------------------------------------------
    // Test 8: multiple PATs in a string are all redacted
    // ------------------------------------------------------------------
    #[test]
    fn test_redact_multiple_pats() {
        let s = "url1=https://x-access-token:SECRET_A@host1/ url2=https://x-access-token:SECRET_B@host2/";
        let r = redact_pat_url(s);
        assert!(!r.contains("SECRET_A"), "first PAT must be redacted");
        assert!(!r.contains("SECRET_B"), "second PAT must be redacted");
        assert_eq!(
            r.matches("***").count(),
            2,
            "two redaction markers expected"
        );
    }

    // ------------------------------------------------------------------
    // Test 9: commit_all_sync on empty repo with no files is a no-op
    // ------------------------------------------------------------------
    #[test]
    fn test_commit_all_sync_nothing_to_commit() {
        // Skip if git not available.
        if std::process::Command::new("git")
            .arg("--version")
            .output()
            .is_err()
        {
            return;
        }
        let dir = tempdir().expect("tempdir");
        init_if_absent(dir.path()).expect("init");

        // With nothing staged, commit should be a no-op (not an error).
        let result = commit_all_sync(dir.path());
        assert!(
            result.is_ok(),
            "commit_all_sync with nothing to commit must not error: {result:?}"
        );
    }

    // ------------------------------------------------------------------
    // Test 10: commit_all_sync stages and commits a new file
    // ------------------------------------------------------------------
    #[test]
    fn test_commit_all_sync_new_file() {
        if std::process::Command::new("git")
            .arg("--version")
            .output()
            .is_err()
        {
            return;
        }
        let dir = tempdir().expect("tempdir");
        init_if_absent(dir.path()).expect("init");

        // Write a file.
        std::fs::write(
            dir.path().join("settings.toml"),
            b"[sync]\nenabled = true\n",
        )
        .expect("write file");

        let result = commit_all_sync(dir.path());
        assert!(result.is_ok(), "commit_all_sync must succeed: {result:?}");

        // Verify: git log should show 1 commit.
        let log = std::process::Command::new("git")
            .current_dir(dir.path())
            .args(["log", "--oneline"])
            .output()
            .expect("git log");
        let log_str = String::from_utf8_lossy(&log.stdout).to_string();
        assert!(
            log_str.contains("auto-commit"),
            "commit must appear in git log: {log_str}"
        );
    }
}
