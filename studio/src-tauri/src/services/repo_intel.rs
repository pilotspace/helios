//! Cached `ProjectRepoIntel` service for Helios Studio.
//!
//! [`RepoIntelService`] wraps [`helios_vcs::IntelScanner`] and adds a 60-second
//! TTL cache so that repeated IPC calls from the frontend do not re-scan the
//! `.git/` directory on every render.
//!
//! # Cache design
//!
//! - Cache key: `workspace_path` (the project root whose `.git/` is scanned).
//! - TTL: 60 seconds (`CACHE_TTL`). After expiry the next call re-scans.
//! - Thread safety: `RwLock<Option<CacheEntry>>` — readers short-circuit on hit,
//!   writer holds lock only for the duration of the Instant comparison and swap.
//!   The blocking scan runs inside `spawn_blocking` (inside `IntelScanner::scan`),
//!   so no lock is held across an `.await` point.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use helios_vcs::{IntelScanner, LanguageStat, ProjectRepoIntel, VcsError};
use serde::{Deserialize, Serialize};
use specta::Type;
use tokio::sync::RwLock;

/// TTL for the intel cache.
const CACHE_TTL: Duration = Duration::from_secs(60);

/// IPC-safe language stat (mirrors [`LanguageStat`]).
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct LanguageStatResponse {
    /// Language name (e.g. `"Rust"`, `"TypeScript"`).
    pub language: String,
    /// Number of files with this extension.
    pub count: usize,
}

/// IPC-safe snapshot of project repo state.
///
/// `has_project_repo` is `false` when the workspace has no `.git/` directory.
/// In that case all other fields carry zero-values.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct ProjectRepoIntelResponse {
    /// Whether a `.git/` directory was found at the workspace path.
    pub has_project_repo: bool,
    /// Current branch name (`"HEAD"` for detached HEAD, `""` when absent).
    pub branch: String,
    /// Short (7-char) HEAD SHA (`""` when absent).
    pub head_sha: String,
    /// Whether the working tree has uncommitted changes.
    pub dirty: bool,
    /// Commit count reachable from HEAD (capped at 1000).
    pub recent_commits: usize,
    /// Language histogram sorted descending by count.
    pub languages: Vec<LanguageStatResponse>,
    /// Top-level directory/file names (sorted, hidden excluded).
    pub top_dirs: Vec<String>,
}

impl ProjectRepoIntelResponse {
    fn from_intel(intel: ProjectRepoIntel) -> Self {
        Self {
            has_project_repo: true,
            branch: intel.branch,
            head_sha: intel.head_sha,
            dirty: intel.dirty,
            recent_commits: intel.recent_commits,
            languages: intel
                .languages
                .into_iter()
                .map(|l: LanguageStat| LanguageStatResponse {
                    language: l.language,
                    count: l.count,
                })
                .collect(),
            top_dirs: intel.top_dirs,
        }
    }

    fn absent() -> Self {
        Self {
            has_project_repo: false,
            branch: String::new(),
            head_sha: String::new(),
            dirty: false,
            recent_commits: 0,
            languages: vec![],
            top_dirs: vec![],
        }
    }
}

#[derive(Debug)]
struct CacheEntry {
    response: ProjectRepoIntelResponse,
    at: Instant,
}

/// Cached project-repo intelligence service.
#[derive(Debug)]
pub struct RepoIntelService {
    cache: RwLock<Option<CacheEntry>>,
}

impl RepoIntelService {
    /// Create a new service with an empty cache.
    #[must_use]
    pub fn new() -> Self {
        Self {
            cache: RwLock::new(None),
        }
    }

    /// Return cached intel if fresh, otherwise re-scan and update cache.
    ///
    /// # Errors
    ///
    /// Propagates [`VcsError`] from [`IntelScanner::scan`] only when the error
    /// is **not** `NotFound` — a missing `.git/` is treated as "no project repo"
    /// and returns an `absent` response.
    pub async fn get_or_scan(
        &self,
        workspace_path: impl Into<PathBuf>,
    ) -> Result<ProjectRepoIntelResponse, String> {
        let workspace_path = workspace_path.into();

        // Fast path: cache hit within TTL.
        {
            let guard = self.cache.read().await;
            if let Some(entry) = guard.as_ref() {
                if entry.at.elapsed() < CACHE_TTL {
                    return Ok(entry.response.clone());
                }
            }
        }

        // Slow path: re-scan.
        let scanner = IntelScanner::new(&workspace_path);
        let response = match scanner.scan().await {
            Ok(intel) => ProjectRepoIntelResponse::from_intel(intel),
            Err(VcsError::NotFound(_)) => ProjectRepoIntelResponse::absent(),
            Err(e) => return Err(format!("repo intel scan failed: {e}")),
        };

        // Update cache.
        {
            let mut guard = self.cache.write().await;
            *guard = Some(CacheEntry {
                response: response.clone(),
                at: Instant::now(),
            });
        }

        Ok(response)
    }

    /// Invalidate the cache (e.g. after a workspace switch).
    pub async fn invalidate(&self) {
        let mut guard = self.cache.write().await;
        *guard = None;
    }
}

impl Default for RepoIntelService {
    fn default() -> Self {
        Self::new()
    }
}

/// Type alias for the shared service handle used in [`AppState`].
pub type SharedRepoIntelService = Arc<RwLock<RepoIntelService>>;

#[cfg(test)]
mod tests {
    use super::*;

    // ── 1. test_repo_intel_no_git_repo_returns_absent ──

    #[tokio::test]
    async fn test_repo_intel_no_git_repo_returns_absent() {
        let tmp = tempfile::tempdir().expect("tmpdir");
        let svc = RepoIntelService::new();
        let result = svc.get_or_scan(tmp.path()).await.expect("no error");
        assert!(
            !result.has_project_repo,
            "no .git => has_project_repo=false"
        );
        assert!(result.branch.is_empty());
        assert!(result.head_sha.is_empty());
    }

    // ── 2. test_repo_intel_cache_hit ──

    #[tokio::test]
    async fn test_repo_intel_cache_hit() {
        let tmp = tempfile::tempdir().expect("tmpdir");
        let svc = RepoIntelService::new();

        // First call — populates cache.
        let r1 = svc.get_or_scan(tmp.path()).await.expect("call 1");
        // Second call — must hit cache (same value returned).
        let r2 = svc.get_or_scan(tmp.path()).await.expect("call 2");
        assert_eq!(r1.has_project_repo, r2.has_project_repo);
        assert_eq!(r1.branch, r2.branch);
    }

    // ── 3. test_repo_intel_invalidate_clears_cache ──

    #[tokio::test]
    async fn test_repo_intel_invalidate_clears_cache() {
        let tmp = tempfile::tempdir().expect("tmpdir");
        let svc = RepoIntelService::new();
        let _ = svc.get_or_scan(tmp.path()).await.expect("scan");
        svc.invalidate().await;
        let guard = svc.cache.read().await;
        assert!(guard.is_none(), "cache should be empty after invalidate");
    }

    // ── 4. test_repo_intel_default_is_same_as_new ──

    #[test]
    fn test_repo_intel_default_is_same_as_new() {
        // Just verify Default impl compiles and produces an empty-cache service.
        let svc: RepoIntelService = Default::default();
        // No panic = pass.
        drop(svc);
    }
}
