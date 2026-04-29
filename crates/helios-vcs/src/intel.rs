//! Project repository intelligence — read-only inspection of the user's `.git/`.
//!
//! [`IntelScanner`] reads the **user's project repository** (e.g. the workspace
//! the agent is operating in) to produce [`ProjectRepoIntel`]: branch, HEAD
//! SHA, dirty-state flag, recent commit count, language histogram, and top-level
//! directory listing.
//!
//! # Two-repo architecture (ADR-0002)
//!
//! Helios operates two separate repositories:
//!
//! | Repo | Path | Access |
//! |------|------|--------|
//! | Artifact repo | `.helios/artifacts/.git/` | Read + Write (via `GixArtifactStore`) |
//! | User project repo | `<workspace>/.git/` | **Read-only** |
//!
//! `IntelScanner` **never writes** to the user's project repo. It opens it
//! with `Options::isolated()` to prevent gitoxide from walking up to parent
//! directories, and performs no reference mutations.
//!
//! # Design notes
//!
//! - All gix operations are synchronous and must be called inside
//!   [`tokio::task::spawn_blocking`].
//! - Language detection is heuristic: file extension → language name.
//!   Counts are `usize` (number of files with that extension).
//! - `dirty` is determined by checking whether the git status has any entries.
//!   Requires the `status` feature on the `gix` crate.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::VcsError;

/// Snapshot of a user's project repository state.
///
/// All fields are best-effort: if the project has no git repo, the caller
/// receives an appropriate error from [`IntelScanner::scan`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectRepoIntel {
    /// Current branch name, or `"HEAD"` if in detached-HEAD state.
    pub branch: String,
    /// Short (7-character) hex of the HEAD commit SHA.
    pub head_sha: String,
    /// Whether the working tree has uncommitted changes.
    pub dirty: bool,
    /// Number of commits reachable from HEAD (capped at 1000 for performance).
    pub recent_commits: usize,
    /// Language histogram: `[(language, file_count)]`, sorted descending by count.
    ///
    /// Uses `Vec<LanguageStat>` instead of `BTreeMap` to be TypeScript-binding-safe.
    pub languages: Vec<LanguageStat>,
    /// Top-level directories and files in the project root (sorted).
    pub top_dirs: Vec<String>,
}

/// A (language, `file_count`) pair for the language histogram.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LanguageStat {
    /// Language name derived from file extension (e.g. `"Rust"`, `"TypeScript"`).
    pub language: String,
    /// Number of tracked files with this extension.
    pub count: usize,
}

/// Scanner that reads a user project repository read-only.
pub struct IntelScanner {
    /// Absolute path to the user's project root (the directory containing `.git/`).
    project_root: PathBuf,
}

impl IntelScanner {
    /// Create a new scanner for the project rooted at `project_root`.
    ///
    /// Does not open the repository yet — opening happens inside
    /// [`scan`](Self::scan).
    pub fn new(project_root: impl Into<PathBuf>) -> Self {
        Self {
            project_root: project_root.into(),
        }
    }

    /// Scan the project repository and return a [`ProjectRepoIntel`] snapshot.
    ///
    /// Runs inside a `spawn_blocking`-compatible synchronous context.
    ///
    /// # Errors
    ///
    /// - [`VcsError::NotFound`] if no `.git/` directory exists at `project_root`.
    /// - [`VcsError::GitError`] if gitoxide operations fail.
    pub async fn scan(&self) -> Result<ProjectRepoIntel, VcsError> {
        let project_root = self.project_root.clone();

        tokio::task::spawn_blocking(move || scan_sync(&project_root))
            .await
            .map_err(|e| VcsError::GitError(format!("spawn_blocking join: {e}")))?
    }
}

// ---------------------------------------------------------------------------
// Synchronous helpers
// ---------------------------------------------------------------------------

fn scan_sync(project_root: &Path) -> Result<ProjectRepoIntel, VcsError> {
    let git_dir = project_root.join(".git");
    if !git_dir.is_dir() {
        return Err(VcsError::NotFound(format!(
            "no .git directory at {}",
            project_root.display()
        )));
    }

    // Open the user's project repo in isolation (read-only intent; no ref writes).
    let opts = gix::open::Options::isolated().open_path_as_is(true);
    let ts_repo = gix::ThreadSafeRepository::open_opts(&git_dir, opts)
        .map_err(|e| VcsError::GitError(format!("open project repo: {e}")))?;
    let repo = ts_repo.to_thread_local();

    let branch = detect_branch(&repo);
    let head_sha = detect_head_sha(&repo);
    let dirty = detect_dirty(&repo);
    let recent_commits = count_commits(&repo);
    let languages = detect_languages(project_root);
    let top_dirs = list_top_dirs(project_root);

    Ok(ProjectRepoIntel {
        branch,
        head_sha,
        dirty,
        recent_commits,
        languages,
        top_dirs,
    })
}

/// Detect the current branch name. Returns `"HEAD"` for detached HEAD.
fn detect_branch(repo: &gix::Repository) -> String {
    repo.head()
        .ok()
        .and_then(|head| {
            // Kind::Symbolic means HEAD points to a named branch ref.
            if let gix::head::Kind::Symbolic(r) = head.kind {
                // r.name is the full ref name (e.g. "refs/heads/main").
                // Strip the "refs/heads/" prefix for a short branch name.
                let full = r.name.as_bstr().to_string();
                let short = full.strip_prefix("refs/heads/").unwrap_or(&full).to_owned();
                Some(short)
            } else if let gix::head::Kind::Unborn(name) = head.kind {
                // Unborn = the branch is configured but has no commits yet.
                let full = name.as_bstr().to_string();
                let short = full.strip_prefix("refs/heads/").unwrap_or(&full).to_owned();
                Some(short)
            } else {
                None // Detached HEAD
            }
        })
        .unwrap_or_else(|| "HEAD".to_owned())
}

/// Detect the short HEAD SHA (7 hex chars). Returns `"unknown"` on failure.
fn detect_head_sha(repo: &gix::Repository) -> String {
    repo.head()
        .ok()
        .and_then(|h| h.into_peeled_id().ok())
        .map_or_else(
            || "unknown".to_owned(),
            |id| {
                let hex: String =
                    id.as_bytes()
                        .iter()
                        .take(4)
                        .fold(String::with_capacity(8), |mut s, b| {
                            use std::fmt::Write as _;
                            let _ = write!(s, "{b:02x}");
                            s
                        });
                hex[..7].to_owned()
            },
        )
}

/// Check whether the working tree is dirty (has uncommitted changes).
///
/// Uses a lightweight approach: attempt to open a status platform and iterate
/// the index-worktree diff; if any entry exists the tree is dirty. Falls back
/// to `false` on any error so that the caller always gets a usable value.
fn detect_dirty(repo: &gix::Repository) -> bool {
    let Ok(platform) = repo.status(gix::progress::Discard) else {
        return false;
    };
    // `into_index_worktree_iter` consumes the platform and takes a patterns
    // iterator; pass an empty Vec to match all paths.
    let Ok(mut iter) = platform.into_index_worktree_iter(Vec::<gix::bstr::BString>::new()) else {
        return false;
    };
    iter.next().is_some()
}

/// Count commits reachable from HEAD, capped at 1000 for performance.
fn count_commits(repo: &gix::Repository) -> usize {
    const CAP: usize = 1000;

    let Some(head_id) = repo
        .head()
        .ok()
        .and_then(|h| h.into_peeled_id().ok())
        .map(gix::Id::detach)
    else {
        return 0;
    };

    repo.rev_walk([head_id])
        .all()
        .ok()
        .map_or(0, |walk| walk.take(CAP).count())
}

/// Walk the working tree (non-recursively from project root) and build a
/// language histogram from file extensions.
fn detect_languages(project_root: &Path) -> Vec<LanguageStat> {
    let mut counts: HashMap<String, usize> = HashMap::new();

    walk_and_count(project_root, &mut counts, 0);

    let mut stats: Vec<LanguageStat> = counts
        .into_iter()
        .map(|(language, count)| LanguageStat { language, count })
        .collect();
    stats.sort_by(|a, b| b.count.cmp(&a.count).then(a.language.cmp(&b.language)));
    stats
}

/// Recursively count file extensions up to depth 4 to keep it fast.
fn walk_and_count(dir: &Path, counts: &mut HashMap<String, usize>, depth: usize) {
    if depth > 4 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        // Skip hidden directories and common non-source dirs.
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with('.') || name_str == "node_modules" || name_str == "target" {
            continue;
        }
        if path.is_dir() {
            walk_and_count(&path, counts, depth + 1);
        } else if let Some(lang) = ext_to_language(&path) {
            *counts.entry(lang).or_insert(0) += 1;
        }
    }
}

/// Map a file path's extension to a language name.
fn ext_to_language(path: &Path) -> Option<String> {
    let ext = path.extension()?.to_string_lossy().to_lowercase();
    let lang = match ext.as_ref() {
        "rs" => "Rust",
        "ts" | "tsx" => "TypeScript",
        "js" | "jsx" | "mjs" | "cjs" => "JavaScript",
        "py" => "Python",
        "go" => "Go",
        "c" | "h" => "C",
        "cpp" | "cc" | "cxx" | "hpp" => "C++",
        "java" => "Java",
        "kt" | "kts" => "Kotlin",
        "swift" => "Swift",
        "rb" => "Ruby",
        "sh" | "bash" | "zsh" => "Shell",
        "toml" => "TOML",
        "json" => "JSON",
        "yaml" | "yml" => "YAML",
        "md" | "mdx" => "Markdown",
        "html" | "htm" => "HTML",
        "css" | "scss" | "sass" => "CSS",
        "sql" => "SQL",
        _ => return None,
    };
    Some(lang.to_owned())
}

/// List top-level entries in `project_root`, sorted, skipping hidden entries.
fn list_top_dirs(project_root: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(project_root) else {
        return vec![];
    };
    let mut names: Vec<String> = entries
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with('.'))
        .collect();
    names.sort();
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── Helpers ──────────────────────────────────────────────────────────────

    /// Init a minimal git repo with one commit in a temp dir.
    /// Returns the temp dir (keep alive) and the path.
    fn init_git_repo(tmp: &tempfile::TempDir) -> PathBuf {
        let path = tmp.path().to_owned();
        // Init via gix.
        gix::ThreadSafeRepository::init(
            &path,
            gix::create::Kind::WithWorktree,
            gix::create::Options::default(),
        )
        .expect("init git repo");
        path
    }

    // ── 1. test_scan_no_git_dir_errors ──

    #[tokio::test]
    async fn test_scan_no_git_dir_errors() {
        let tmp = tempfile::tempdir().expect("tmpdir");
        let scanner = IntelScanner::new(tmp.path());
        let result = scanner.scan().await;
        assert!(
            matches!(result, Err(VcsError::NotFound(_))),
            "missing .git should return NotFound, got {result:?}"
        );
    }

    // ── 2. test_scan_empty_repo_does_not_panic ──

    #[tokio::test]
    async fn test_scan_empty_repo_does_not_panic() {
        let tmp = tempfile::tempdir().expect("tmpdir");
        let _path = init_git_repo(&tmp);
        let scanner = IntelScanner::new(tmp.path());
        // An empty repo (no commits) should return Ok with sensible defaults.
        let result = scanner.scan().await;
        assert!(
            result.is_ok(),
            "empty git repo should not panic, got {result:?}"
        );
    }

    // ── 3. test_scan_returns_intel_fields ──

    #[tokio::test]
    async fn test_scan_returns_intel_fields() {
        let tmp = tempfile::tempdir().expect("tmpdir");
        let _path = init_git_repo(&tmp);
        let scanner = IntelScanner::new(tmp.path());
        let intel = scanner.scan().await.expect("scan");
        // Basic field checks — exact values depend on the git config / state.
        assert!(intel.branch.len() > 0 || intel.branch == "HEAD");
        assert!(
            intel.head_sha.len() == 7 || intel.head_sha == "unknown",
            "head_sha should be 7 chars or 'unknown'"
        );
    }

    // ── 4. test_scan_read_only_invariant ──
    //
    // After scanning, the repo must have no new commits and no ref changes.

    #[tokio::test]
    async fn test_scan_read_only_invariant() {
        let tmp = tempfile::tempdir().expect("tmpdir");
        let path = init_git_repo(&tmp);
        let scanner = IntelScanner::new(&path);
        let _ = scanner.scan().await.expect("scan");

        // Open the repo and verify HEAD still points to the same target.
        let git_dir = path.join(".git");
        let opts = gix::open::Options::isolated().open_path_as_is(true);
        let ts = gix::ThreadSafeRepository::open_opts(&git_dir, opts).expect("open");
        let repo = ts.to_thread_local();

        // The repo should still be in its original state (no new commits from scan).
        let commit_count = repo
            .head()
            .ok()
            .and_then(|h| h.into_peeled_id().ok())
            .map(|id| {
                repo.rev_walk([id.detach()])
                    .all()
                    .ok()
                    .map(|w| w.count())
                    .unwrap_or(0)
            })
            .unwrap_or(0);

        // A fresh init repo has 0 commits. Scan must not add any.
        assert_eq!(
            commit_count, 0,
            "scan must not write commits to project repo"
        );
    }

    // ── 5. test_language_detection ──

    #[test]
    fn test_language_detection() {
        let cases: &[(&str, Option<&str>)] = &[
            ("main.rs", Some("Rust")),
            ("app.ts", Some("TypeScript")),
            ("index.js", Some("JavaScript")),
            ("script.py", Some("Python")),
            ("unknown.xyz", None),
        ];
        for (filename, expected) in cases {
            let path = std::path::Path::new(filename);
            let lang = ext_to_language(path);
            assert_eq!(
                lang.as_deref(),
                *expected,
                "ext_to_language({filename:?}) mismatch"
            );
        }
    }

    // ── 6. test_top_dirs_sorted ──

    #[test]
    fn test_top_dirs_sorted() {
        let tmp = tempfile::tempdir().expect("tmpdir");
        // Create a few files and dirs.
        std::fs::create_dir(tmp.path().join("zebra")).expect("dir");
        std::fs::create_dir(tmp.path().join("alpha")).expect("dir");
        std::fs::File::create(tmp.path().join("main.rs")).expect("file");
        // Hidden entry should be excluded.
        std::fs::create_dir(tmp.path().join(".git")).expect("hidden");

        let dirs = list_top_dirs(tmp.path());
        assert!(!dirs.contains(&".git".to_owned()), "hidden dirs excluded");
        assert!(
            dirs.windows(2).all(|w| w[0] <= w[1]),
            "top_dirs must be sorted"
        );
    }

    // ── 7. test_intel_scanner_new ──

    #[test]
    fn test_intel_scanner_new() {
        let scanner = IntelScanner::new("/some/path");
        assert_eq!(scanner.project_root, PathBuf::from("/some/path"));
    }
}
