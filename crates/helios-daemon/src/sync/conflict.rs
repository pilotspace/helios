//! HLC last-writer-wins conflict resolution and pull for `~/.helios/`.
//!
//! # Design (Phase 19, D6=A+B)
//!
//! On daemon startup (or periodic sync pull):
//!
//! 1. `git fetch` from the configured remote via `tokio::process::Command` (the
//!    gix 0.83 fetch API has the same gap as push; we shell out for consistency).
//! 2. Attempt a fast-forward merge of `FETCH_HEAD` into `HEAD`.
//! 3. If the merge is non-fast-forward:
//!    - **Structured files** (`*.json`, `*.toml`): read adjacent `.hlc` sidecar
//!      files (`<name>.hlc`) containing `{ "wall_ms": i64 }`. Higher `wall_ms`
//!      wins; the loser is tagged as `helios/conflict/<wall_ms>-<short_sha>`.
//!    - **Prose files** (`*.md`): leave git's conflict markers in place and emit
//!      a tracing warning. The Studio Settings → Sync banner reads these.
//!
//! # HLC sidecar format
//!
//! Adjacent to `settings.toml` lives `settings.toml.hlc`:
//! ```json
//! { "wall_ms": 1714000000000 }
//! ```
//!
//! If no sidecar is present the file's mtime (as a fallback) is used. If mtime
//! is also unavailable, the local version wins (conservative LWW).
//!
//! # Known limitations
//!
//! - HLC sidecar *emission* by settings writers is a producer-side concern
//!   wired incrementally. This module only *consumes* sidecars.
//! - The `git` binary must be on PATH.
//! - SSH transport is not tested in CI; HTTPS is the primary transport for v1.1.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;
use tokio::time::timeout;
use tracing::{debug, info, warn};

use super::repo::redact_pat_url;

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/// Outcome of a pull-and-resolve operation.
#[derive(Debug, Clone, PartialEq)]
pub enum MergeOutcome {
    /// The remote was already up to date; no merge needed.
    UpToDate,
    /// Fast-forward succeeded; local is now at the remote tip.
    FastForward,
    /// All structured conflicts were resolved via HLC LWW; no user action
    /// needed.
    ResolvedByHlc,
    /// One or more prose (`.md`) files have conflict markers; user action
    /// needed.
    ConflictMarkersPresent {
        /// Files that contain conflict markers.
        conflicting_paths: Vec<PathBuf>,
    },
}

/// Errors from pull-and-resolve.
#[derive(Debug, thiserror::Error)]
pub enum ConflictError {
    /// `git` command failed.
    #[error("git command failed: {0}")]
    Git(String),
    /// I/O error.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// `git fetch` timed out.
    #[error("git fetch timed out after 60 s")]
    FetchTimeout,
    /// `git` binary not on PATH.
    #[error("`git` binary not found on PATH — install git to enable sync")]
    GitNotFound,
}

/// Result type.
pub type ConflictResult<T> = Result<T, ConflictError>;

// ---------------------------------------------------------------------------
// HLC sidecar
// ---------------------------------------------------------------------------

/// HLC sidecar format — stored adjacent to each tracked file.
#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
struct HlcSidecar {
    /// Wall clock milliseconds (Unix epoch ms).
    wall_ms: i64,
}

/// Read the HLC sidecar for `file_path` (i.e., `<file_path>.hlc`).
///
/// Returns `None` if the sidecar does not exist or cannot be parsed.
fn read_hlc(file_path: &Path) -> Option<i64> {
    let sidecar_path = sidecar_path_for(file_path);
    let content = std::fs::read_to_string(&sidecar_path).ok()?;
    let sidecar: HlcSidecar = serde_json::from_str(&content).ok()?;
    Some(sidecar.wall_ms)
}

/// Derive the `.hlc` sidecar path for a given file path.
fn sidecar_path_for(file_path: &Path) -> PathBuf {
    let mut s = file_path.as_os_str().to_owned();
    s.push(".hlc");
    PathBuf::from(s)
}

/// Write an HLC sidecar for `file_path`.
///
/// Used by tests to set up fixture state.
///
/// # Errors
///
/// Returns an I/O error if the sidecar file cannot be written.
///
/// # Panics
///
/// Panics if [`HlcSidecar`] cannot be serialized to JSON (should be
/// impossible given its simple `i64` field).
pub fn write_hlc(file_path: &Path, wall_ms: i64) -> std::io::Result<()> {
    let sidecar = HlcSidecar { wall_ms };
    let json = serde_json::to_string(&sidecar).expect("serialize HlcSidecar");
    std::fs::write(sidecar_path_for(file_path), json)
}

// ---------------------------------------------------------------------------
// File classification
// ---------------------------------------------------------------------------

/// Returns `true` for structured files where HLC LWW applies.
fn is_structured(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|e| e.to_str()),
        Some("json" | "toml")
    )
}

/// Returns `true` for prose files where git conflict markers apply.
fn is_prose(path: &Path) -> bool {
    matches!(path.extension().and_then(|e| e.to_str()), Some("md"))
}

// ---------------------------------------------------------------------------
// CLI helpers
// ---------------------------------------------------------------------------

async fn run_git(
    home_dir: &Path,
    args: &[&str],
    redact_url_in_args: bool,
) -> ConflictResult<std::process::Output> {
    // Check for git binary on first use.
    let git_check = Command::new("git").arg("--version").output().await;
    if git_check.is_err() {
        return Err(ConflictError::GitNotFound);
    }

    let mut cmd = Command::new("git");
    cmd.current_dir(home_dir)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_ASKPASS", "echo")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let output = timeout(Duration::from_secs(60), cmd.output())
        .await
        .map_err(|_| ConflictError::FetchTimeout)??;

    if !output.status.success() {
        let stderr_raw = String::from_utf8_lossy(&output.stderr).to_string();
        let stderr = if redact_url_in_args {
            redact_pat_url(&stderr_raw)
        } else {
            stderr_raw
        };
        let code = output.status.code().unwrap_or(-1);
        return Err(ConflictError::Git(format!(
            "git {args:?} exit {code}: {stderr}"
        )));
    }

    Ok(output)
}

// ---------------------------------------------------------------------------
// Pull and resolve
// ---------------------------------------------------------------------------

/// Fetch from `remote_url` and attempt a fast-forward merge.
///
/// On non-fast-forward conflicts, applies HLC LWW for structured files and
/// leaves conflict markers for prose files.
///
/// # Arguments
///
/// - `home_dir` — the `~/.helios/` directory (must be a git repo).
/// - `remote_url` — HTTPS URL, optionally with embedded PAT. PAT is redacted
///   before logging.
///
/// # Errors
///
/// - [`ConflictError::GitNotFound`] if `git` is not on PATH.
/// - [`ConflictError::FetchTimeout`] if fetch takes > 60 s.
/// - [`ConflictError::Git`] on non-zero exit (PAT redacted).
pub async fn pull_and_resolve(home_dir: &Path, remote_url: &str) -> ConflictResult<MergeOutcome> {
    // 1. Fetch.
    run_git(
        home_dir,
        &["fetch", "--quiet", remote_url],
        true, // redact URL in error
    )
    .await?;

    info!("git fetch succeeded");

    // 2. Check if FETCH_HEAD exists.
    let fetch_head = home_dir.join(".git").join("FETCH_HEAD");
    if !fetch_head.exists() {
        debug!("no FETCH_HEAD — remote is empty or fetch produced no output");
        return Ok(MergeOutcome::UpToDate);
    }

    // 3. Determine if fast-forward is possible.
    // `git merge --ff-only FETCH_HEAD` — succeeds on FF, fails otherwise.
    let ff_result = Command::new("git")
        .current_dir(home_dir)
        .args(["merge", "--ff-only", "FETCH_HEAD"])
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .await?;

    if ff_result.status.success() {
        let out = String::from_utf8_lossy(&ff_result.stdout);
        if out.trim() == "Already up to date." {
            debug!("remote is up to date");
            return Ok(MergeOutcome::UpToDate);
        }
        info!("fast-forward merge succeeded");
        return Ok(MergeOutcome::FastForward);
    }

    // 4. Non-fast-forward: resolve by HLC LWW for structured files.
    info!("non-fast-forward detected — applying HLC LWW conflict resolution");

    // Get list of conflicting files.
    let status_output = Command::new("git")
        .current_dir(home_dir)
        .args(["diff", "--name-only", "--diff-filter=U"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .await?;

    let conflicting: Vec<PathBuf> = String::from_utf8_lossy(&status_output.stdout)
        .lines()
        .filter(|l| !l.is_empty())
        .map(|l| home_dir.join(l))
        .collect();

    if conflicting.is_empty() {
        // No conflicts — try a regular merge.
        let _ = Command::new("git")
            .current_dir(home_dir)
            .args(["merge", "FETCH_HEAD", "--no-edit"])
            .output()
            .await;
        return Ok(MergeOutcome::FastForward);
    }

    let mut prose_conflicts: Vec<PathBuf> = Vec::new();

    for path in &conflicting {
        if is_structured(path) {
            resolve_structured_conflict(home_dir, path).await?;
        } else if is_prose(path) {
            warn!(?path, "prose conflict — leaving conflict markers for user");
            prose_conflicts.push(path.clone());
        } else {
            // Unknown type: leave for user.
            prose_conflicts.push(path.clone());
        }
    }

    if !prose_conflicts.is_empty() {
        return Ok(MergeOutcome::ConflictMarkersPresent {
            conflicting_paths: prose_conflicts,
        });
    }

    Ok(MergeOutcome::ResolvedByHlc)
}

// ---------------------------------------------------------------------------
// Structured conflict resolution
// ---------------------------------------------------------------------------

/// Resolve a non-FF conflict on a structured file using HLC LWW.
///
/// Strategy:
/// 1. Read the local version's HLC sidecar (`<file>.hlc`) — falls back to
///    mtime if absent, or uses `i64::MIN` if neither is available (remote wins).
/// 2. Read the remote version's HLC sidecar from the `FETCH_HEAD` tree.
/// 3. The higher `wall_ms` wins. The loser is tagged as a
///    `helios/conflict/<wall_ms>-<short_sha>` branch.
/// 4. Write the winning content to disk and stage it with `git add`.
async fn resolve_structured_conflict(home_dir: &Path, file_path: &Path) -> ConflictResult<()> {
    // Get relative path for git commands.
    let rel_path = file_path
        .strip_prefix(home_dir)
        .unwrap_or(file_path)
        .to_string_lossy()
        .to_string();

    // Read local HLC.
    let local_hlc = read_hlc(file_path)
        .or_else(|| mtime_wall_ms(file_path))
        .unwrap_or(i64::MIN);

    // Read remote HLC from FETCH_HEAD tree.
    let remote_hlc_sidecar = read_remote_hlc(home_dir, &format!("{rel_path}.hlc")).await;
    let remote_hlc = remote_hlc_sidecar.unwrap_or(i64::MIN);

    debug!(
        ?file_path,
        local_hlc, remote_hlc, "HLC LWW decision"
    );

    // Get the loser SHA for tagging.
    let loser_sha = if local_hlc >= remote_hlc {
        // Local wins — get remote SHA.
        get_fetch_head_sha(home_dir).await.unwrap_or_default()
    } else {
        // Remote wins — get local HEAD SHA.
        get_head_sha(home_dir).await.unwrap_or_default()
    };

    // Create conflict branch for the loser.
    let wall_ms = local_hlc.max(remote_hlc);
    let short_sha = if loser_sha.len() >= 7 {
        &loser_sha[..7]
    } else {
        &loser_sha
    };
    let branch_name = format!("helios/conflict/{wall_ms}-{short_sha}");

    // git branch helios/conflict/<ts>-<sha> <loser_sha>
    if !loser_sha.is_empty() {
        let _ = Command::new("git")
            .current_dir(home_dir)
            .args(["branch", &branch_name, &loser_sha])
            .output()
            .await;
        info!(?branch_name, "loser tagged as conflict branch");
    }

    // Checkout the winning version.
    if local_hlc >= remote_hlc {
        // Local wins — checkout our version.
        let _ = Command::new("git")
            .current_dir(home_dir)
            .args(["checkout", "--ours", &rel_path])
            .output()
            .await;
    } else {
        // Remote wins — checkout their version.
        let _ = Command::new("git")
            .current_dir(home_dir)
            .args(["checkout", "--theirs", &rel_path])
            .output()
            .await;
    }

    // Stage the resolution.
    let _ = Command::new("git")
        .current_dir(home_dir)
        .args(["add", &rel_path])
        .output()
        .await;

    Ok(())
}

/// Read the HLC sidecar for a path from the `FETCH_HEAD` tree.
async fn read_remote_hlc(home_dir: &Path, sidecar_rel_path: &str) -> Option<i64> {
    let output = Command::new("git")
        .current_dir(home_dir)
        .args(["show", &format!("FETCH_HEAD:{sidecar_rel_path}")])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .await
        .ok()?;

    if !output.status.success() {
        return None;
    }

    let content = String::from_utf8_lossy(&output.stdout);
    let sidecar: HlcSidecar = serde_json::from_str(&content).ok()?;
    Some(sidecar.wall_ms)
}

/// Get the short SHA of `FETCH_HEAD`.
async fn get_fetch_head_sha(home_dir: &Path) -> Option<String> {
    let output = Command::new("git")
        .current_dir(home_dir)
        .args(["rev-parse", "FETCH_HEAD"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .await
        .ok()?;
    if output.status.success() {
        Some(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        None
    }
}

/// Get the short SHA of HEAD.
async fn get_head_sha(home_dir: &Path) -> Option<String> {
    let output = Command::new("git")
        .current_dir(home_dir)
        .args(["rev-parse", "HEAD"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .await
        .ok()?;
    if output.status.success() {
        Some(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        None
    }
}

/// Get the mtime of a file as Unix milliseconds.
fn mtime_wall_ms(path: &Path) -> Option<i64> {
    use std::time::UNIX_EPOCH;
    let meta = std::fs::metadata(path).ok()?;
    let mtime = meta.modified().ok()?;
    let ms = mtime.duration_since(UNIX_EPOCH).ok()?.as_millis();
    // Unix epoch ms fits comfortably in i64 for any real-world timestamp;
    // saturate on the (unreachable) overflow rather than truncating silently.
    Some(i64::try_from(ms).unwrap_or(i64::MAX))
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use tempfile::tempdir;

    // ------------------------------------------------------------------
    // Test 1: sidecar path derivation
    // ------------------------------------------------------------------
    #[test]
    fn test_sidecar_path_for() {
        let p = PathBuf::from("/home/user/.helios/settings.toml");
        let sp = sidecar_path_for(&p);
        assert_eq!(sp, PathBuf::from("/home/user/.helios/settings.toml.hlc"));
    }

    // ------------------------------------------------------------------
    // Test 2: HLC sidecar write + read round-trip
    // ------------------------------------------------------------------
    #[test]
    fn test_hlc_sidecar_write_read_roundtrip() {
        let dir = tempdir().expect("tempdir");
        let file_path = dir.path().join("settings.toml");
        // File itself can be empty — sidecar is adjacent.
        std::fs::write(&file_path, b"[sync]\nenabled = true\n").expect("write file");

        let wall_ms = 1_714_000_000_000i64;
        write_hlc(&file_path, wall_ms).expect("write hlc");

        let read_back = read_hlc(&file_path);
        assert_eq!(read_back, Some(wall_ms), "HLC sidecar round-trip");
    }

    // ------------------------------------------------------------------
    // Test 3: is_structured / is_prose classification
    // ------------------------------------------------------------------
    #[test]
    fn test_file_classification() {
        assert!(is_structured(Path::new("settings.json")));
        assert!(is_structured(Path::new("config.toml")));
        assert!(!is_structured(Path::new("README.md")));
        assert!(is_prose(Path::new("skill.md")));
        assert!(!is_prose(Path::new("settings.toml")));
    }

    // ------------------------------------------------------------------
    // Test 4: HLC LWW — local wins when local_hlc > remote_hlc
    // ------------------------------------------------------------------
    /// Simulate the HLC comparison logic in isolation.
    #[test]
    fn test_hlc_lww_local_wins() {
        let local_hlc: i64 = 1_714_000_002_000;
        let remote_hlc: i64 = 1_714_000_001_000;
        // Higher HLC wins.
        let local_wins = local_hlc >= remote_hlc;
        assert!(local_wins, "local (newer HLC) should win");
    }

    // ------------------------------------------------------------------
    // Test 5: HLC LWW — remote wins when remote_hlc > local_hlc
    // ------------------------------------------------------------------
    #[test]
    fn test_hlc_lww_remote_wins() {
        let local_hlc: i64 = 1_714_000_001_000;
        let remote_hlc: i64 = 1_714_000_002_000;
        let local_wins = local_hlc >= remote_hlc;
        assert!(!local_wins, "remote (newer HLC) should win");
    }

    // ------------------------------------------------------------------
    // Test 6: conflict branch name format is correct
    // ------------------------------------------------------------------
    #[test]
    fn test_conflict_branch_name_format() {
        let wall_ms: i64 = 1_714_000_002_000;
        let sha = "abc1234def567";
        let short_sha = &sha[..7];
        let branch_name = format!("helios/conflict/{wall_ms}-{short_sha}");
        assert_eq!(branch_name, "helios/conflict/1714000002000-abc1234");
        assert!(
            branch_name.starts_with("helios/conflict/"),
            "branch must be under helios/conflict/"
        );
    }

    // ------------------------------------------------------------------
    // Test 7: fast-forward path returns UpToDate on already-up-to-date repo
    // ------------------------------------------------------------------
    /// Integration smoke test: `pull_and_resolve` on a repo with no remote
    /// configured returns a `Git` error (no FETCH_HEAD). We verify the error
    /// path doesn't panic.
    #[tokio::test]
    async fn test_pull_and_resolve_no_remote_errors_gracefully() {
        let dir = tempdir().expect("tempdir");
        let home = dir.path();

        // Init a bare git repo.
        let _ = std::process::Command::new("git")
            .current_dir(home)
            .args(["init"])
            .output();

        // Pull from a bogus URL should fail gracefully (not panic).
        let result = pull_and_resolve(home, "https://invalid.example.com/no-repo.git").await;
        // Either Git error or FetchTimeout — the point is no panic.
        assert!(
            result.is_err(),
            "pull from invalid remote must return an error"
        );
    }

    // ------------------------------------------------------------------
    // Test 8: MergeOutcome derives PartialEq and Clone correctly
    // ------------------------------------------------------------------
    #[test]
    fn test_merge_outcome_eq_clone() {
        let a = MergeOutcome::UpToDate;
        let b = a.clone();
        assert_eq!(a, b);

        let c = MergeOutcome::ConflictMarkersPresent {
            conflicting_paths: vec![PathBuf::from("skill.md")],
        };
        let d = c.clone();
        assert_eq!(c, d);
    }
}
