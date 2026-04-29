//! Gitoxide-backed [`ArtifactStore`] implementation.
//!
//! [`GixArtifactStore`] stores artifact versions as commits in a dedicated
//! git repository at `<workspace>/.helios/artifacts/`. Each artifact is a
//! blob at `<artifact_id>/content` inside the commit tree.
//!
//! All gitoxide operations are synchronous and run inside
//! [`tokio::task::spawn_blocking`]. A [`tokio::sync::Mutex`] serialises
//! write operations so that concurrent `commit_artifact` calls do not race
//! on HEAD updates.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use gix::object::tree::EntryKind;
use helios_core::error::HeliosResult;
use tokio::sync::Mutex;
use tracing::instrument;

use crate::diff::compute_diff;
use crate::error::VcsError;
use crate::store::ArtifactStore;
use crate::types::{DiffPlan, VersionRef};

/// Synthetic author/committer identity for all artifact commits.
const AUTHOR_NAME: &str = "Helios Agent";
/// Synthetic email for all artifact commits.
const AUTHOR_EMAIL: &str = "helios@localhost";

/// Relative path from workspace root to the artifact repository.
const ARTIFACT_REPO_REL: &str = ".helios/artifacts";

/// Gitoxide-backed artifact store.
///
/// Stores artifact versions as commits in a dedicated git repository.
/// Thread-safe: the inner [`gix::ThreadSafeRepository`] is `Send + Sync`,
/// and a [`tokio::sync::Mutex`] serialises write operations.
pub struct GixArtifactStore {
    /// Absolute path to the workspace root (parent of `.helios/`).
    workspace: PathBuf,
    /// The gitoxide thread-safe repository handle (`Send + Sync + Clone`).
    repo: gix::ThreadSafeRepository,
    /// Write-serialisation lock. Acquired *inside* `spawn_blocking`, so it
    /// is never held across an `.await` point.
    write_lock: Arc<Mutex<()>>,
}

impl std::fmt::Debug for GixArtifactStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GixArtifactStore")
            .field("workspace", &self.workspace)
            .finish_non_exhaustive()
    }
}

impl GixArtifactStore {
    /// Open (or create) the artifact repository at `<workspace>/.helios/artifacts/`.
    ///
    /// If the directory does not exist it is created via `gix::init()`.
    /// If it already exists it is opened with `open_path_as_is(true)` to
    /// prevent gitoxide from discovering a parent `.git/` directory.
    ///
    /// # Errors
    ///
    /// Returns [`VcsError::GitError`] if initialisation or opening fails.
    pub fn open(workspace: impl Into<PathBuf>) -> Result<Self, VcsError> {
        let workspace = workspace.into();
        let repo_path = workspace.join(ARTIFACT_REPO_REL);
        let repo = open_or_init(&repo_path)?;
        Ok(Self {
            workspace,
            repo,
            write_lock: Arc::new(Mutex::new(())),
        })
    }

    /// Return the absolute path to the workspace root.
    pub fn workspace(&self) -> &Path {
        &self.workspace
    }

    /// Return a reference to the underlying thread-safe repository handle.
    ///
    /// Used by sibling modules (`branch`, `log`, `restore`, `blame`, `intel`)
    /// to pass the handle into their `spawn_blocking` tasks.
    pub fn repo_handle(&self) -> &gix::ThreadSafeRepository {
        &self.repo
    }

    /// Return a reference to the write-serialisation mutex.
    ///
    /// Used by sibling modules so all writes to the artifact repo share
    /// the same serialisation point.
    pub fn write_lock(&self) -> &Arc<Mutex<()>> {
        &self.write_lock
    }
}

/// Open an existing artifact repo or initialise a new one.
fn open_or_init(repo_path: &Path) -> Result<gix::ThreadSafeRepository, VcsError> {
    let git_dir = repo_path.join(".git");
    if git_dir.is_dir() {
        // Existing repo — open the .git dir directly with isolation
        // (open_path_as_is prevents parent discovery).
        let opts = gix::open::Options::isolated().open_path_as_is(true);
        gix::ThreadSafeRepository::open_opts(git_dir, opts)
            .map_err(|e| VcsError::GitError(format!("failed to open artifact repo: {e}")))
    } else {
        // New repo — create with worktree.
        std::fs::create_dir_all(repo_path).map_err(VcsError::IoError)?;
        gix::ThreadSafeRepository::init(
            repo_path,
            gix::create::Kind::WithWorktree,
            gix::create::Options::default(),
        )
        .map_err(|e| VcsError::GitError(format!("failed to init artifact repo: {e}")))
    }
}

/// Build a `gix_actor::SignatureRef` with the synthetic Helios identity and
/// the given Unix-seconds timestamp.
fn synthetic_signature(time_buf: &str) -> gix::actor::SignatureRef<'_> {
    gix::actor::SignatureRef {
        name: AUTHOR_NAME.into(),
        email: AUTHOR_EMAIL.into(),
        time: time_buf,
    }
}

/// Format a Unix-seconds timestamp into the git signature time format:
/// `<seconds> +0000`.
fn format_git_time(unix_secs: i64) -> String {
    format!("{unix_secs} +0000")
}

#[async_trait]
impl ArtifactStore for GixArtifactStore {
    #[instrument(skip(self, content), fields(artifact_id, msg_len = message.len()))]
    async fn commit_artifact(
        &self,
        artifact_id: &str,
        content: &[u8],
        message: &str,
    ) -> HeliosResult<VersionRef> {
        let repo_handle = self.repo.clone();
        let write_lock = self.write_lock.clone();
        let artifact_id = artifact_id.to_owned();
        let content = content.to_vec();
        let message = message.to_owned();

        let version = tokio::task::spawn_blocking(move || {
            // Acquire write lock inside spawn_blocking — never held across .await.
            let _guard = write_lock.blocking_lock();
            commit_artifact_sync(&repo_handle, &artifact_id, &content, &message)
        })
        .await
        .map_err(|e| VcsError::GitError(format!("spawn_blocking join error: {e}")))??;

        Ok(version)
    }

    #[instrument(skip(self), fields(artifact_id))]
    async fn list_versions(&self, artifact_id: &str) -> HeliosResult<Vec<VersionRef>> {
        let repo_handle = self.repo.clone();
        let artifact_id = artifact_id.to_owned();

        let versions =
            tokio::task::spawn_blocking(move || list_versions_sync(&repo_handle, &artifact_id))
                .await
                .map_err(|e| VcsError::GitError(format!("spawn_blocking join error: {e}")))??;

        Ok(versions)
    }

    #[instrument(skip(self), fields(artifact_id))]
    async fn diff(
        &self,
        artifact_id: &str,
        from: VersionRef,
        to: VersionRef,
    ) -> HeliosResult<DiffPlan> {
        let repo_handle = self.repo.clone();
        let artifact_id = artifact_id.to_owned();

        let plan =
            tokio::task::spawn_blocking(move || diff_sync(&repo_handle, &artifact_id, from, to))
                .await
                .map_err(|e| VcsError::GitError(format!("spawn_blocking join error: {e}")))??;

        Ok(plan)
    }
}

// ---------------------------------------------------------------------------
// Synchronous helpers (run inside spawn_blocking)
// ---------------------------------------------------------------------------

/// Commit artifact content synchronously.
///
/// 1. Create a thread-local `Repository` from the `ThreadSafeRepository`.
/// 2. Write the content as a blob.
/// 3. Build a tree with `<artifact_id>/content` pointing to the blob.
///    If HEAD already has a tree, start from that tree so other artifacts
///    are preserved.
/// 4. Create a commit with the synthetic author, the tree, and HEAD as parent.
/// 5. Return a `VersionRef` with the commit oid and timestamp.
fn commit_artifact_sync(
    repo_handle: &gix::ThreadSafeRepository,
    artifact_id: &str,
    content: &[u8],
    message: &str,
) -> Result<VersionRef, VcsError> {
    let repo = repo_handle.to_thread_local();

    // 1. Write blob
    let blob_id = repo
        .write_blob(content)
        .map_err(|e| VcsError::GitError(format!("write blob: {e}")))?;

    // 2. Determine parent commit and base tree
    let head_commit = resolve_head_commit(&repo);

    // 3. Build tree using the tree editor
    let tree_path = format!("{artifact_id}/content");
    let tree_id = build_tree(&repo, head_commit.as_ref(), &tree_path, blob_id.detach())?;

    // 4. Timestamp
    let now = chrono::Utc::now().timestamp();
    let time_str = format_git_time(now);
    let sig = synthetic_signature(&time_str);

    // 5. Create commit with reference update
    let parents: Vec<gix::ObjectId> = head_commit.iter().copied().collect();
    let commit_id = repo
        .commit_as(sig, sig, "HEAD", message, tree_id, parents)
        .map_err(|e| VcsError::GitError(format!("commit: {e}")))?;

    // 6. Build VersionRef
    let mut oid_bytes = [0u8; 20];
    oid_bytes.copy_from_slice(commit_id.as_bytes());

    Ok(VersionRef {
        oid: oid_bytes,
        timestamp: now,
    })
}

/// Resolve HEAD to a commit oid, or `None` if the repo is empty (unborn HEAD).
fn resolve_head_commit(repo: &gix::Repository) -> Option<gix::ObjectId> {
    repo.head()
        .ok()
        .and_then(|head| head.into_peeled_id().ok())
        .map(gix::Id::detach)
}

/// Build a tree that contains `<path>` pointing to `blob_id`.
///
/// If there is a parent commit, starts from the parent's tree so that
/// entries for other artifacts are preserved.
fn build_tree(
    repo: &gix::Repository,
    parent_oid: Option<&gix::ObjectId>,
    path: &str,
    blob_id: gix::ObjectId,
) -> Result<gix::ObjectId, VcsError> {
    // Get base tree (from parent commit, or empty)
    let empty_tree = gix::objs::Tree::empty();
    let base_tree_id = if let Some(parent) = parent_oid {
        let commit_obj = repo
            .find_object(*parent)
            .map_err(|e| VcsError::GitError(format!("find parent commit: {e}")))?;
        let commit = commit_obj
            .try_into_commit()
            .map_err(|e| VcsError::GitError(format!("decode parent commit: {e}")))?;
        let tree_id = commit
            .tree_id()
            .map_err(|e| VcsError::GitError(format!("read tree id from commit: {e}")))?;
        tree_id.detach()
    } else {
        // Write the empty tree to the ODB so we can load it for the editor.
        repo.write_object(&empty_tree)
            .map_err(|e| VcsError::GitError(format!("write empty tree: {e}")))?
            .detach()
    };

    // Load the tree and use the editor to upsert the artifact entry.
    let tree_obj = repo
        .find_object(base_tree_id)
        .map_err(|e| VcsError::GitError(format!("find base tree: {e}")))?
        .try_into_tree()
        .map_err(|e| VcsError::GitError(format!("decode base tree: {e}")))?;

    let mut editor = tree_obj
        .edit()
        .map_err(|e| VcsError::GitError(format!("create tree editor: {e}")))?;

    editor
        .upsert(path, EntryKind::Blob, blob_id)
        .map_err(|e| VcsError::GitError(format!("upsert tree entry: {e}")))?;

    let new_tree_id = editor
        .write()
        .map_err(|e| VcsError::GitError(format!("write tree: {e}")))?;

    Ok(new_tree_id.detach())
}

/// List all versions of an artifact by walking the commit log from HEAD.
///
/// Filters commits to those that contain a tree entry at
/// `<artifact_id>/content`. Returns newest-first.
fn list_versions_sync(
    repo_handle: &gix::ThreadSafeRepository,
    artifact_id: &str,
) -> Result<Vec<VersionRef>, VcsError> {
    let repo = repo_handle.to_thread_local();

    let Some(head_id) = resolve_head_commit(&repo) else {
        return Ok(vec![]); // Empty repo — no versions.
    };

    let entry_path = format!("{artifact_id}/content");
    let mut versions = Vec::new();

    // Walk the commit ancestry from HEAD.
    let walk = repo
        .rev_walk([head_id])
        .all()
        .map_err(|e| VcsError::GitError(format!("rev_walk: {e}")))?;

    for info_result in walk {
        let info = info_result.map_err(|e| VcsError::GitError(format!("rev_walk iter: {e}")))?;

        let commit_id = info.id;
        let commit_obj = repo
            .find_object(commit_id)
            .map_err(|e| VcsError::GitError(format!("find commit {commit_id}: {e}")))?;

        let commit = commit_obj
            .try_into_commit()
            .map_err(|e| VcsError::GitError(format!("decode commit {commit_id}: {e}")))?;

        // Check if this commit's tree contains our artifact entry.
        let tree_id = commit
            .tree_id()
            .map_err(|e| VcsError::GitError(format!("tree_id from commit: {e}")))?;

        let tree_obj = repo
            .find_object(tree_id.detach())
            .map_err(|e| VcsError::GitError(format!("find tree: {e}")))?
            .try_into_tree()
            .map_err(|e| VcsError::GitError(format!("decode tree: {e}")))?;

        if tree_contains_path(&repo, &tree_obj, &entry_path) {
            // Extract timestamp from commit author time.
            let decoded = commit
                .decode()
                .map_err(|e| VcsError::GitError(format!("decode commit fields: {e}")))?;

            let author_sig = decoded
                .author()
                .map_err(|e| VcsError::GitError(format!("decode author: {e}")))?;
            let timestamp = author_sig.seconds();

            let mut oid_bytes = [0u8; 20];
            oid_bytes.copy_from_slice(commit_id.as_bytes());

            versions.push(VersionRef {
                oid: oid_bytes,
                timestamp,
            });
        }
    }

    Ok(versions)
}

/// Check whether a tree (recursively) contains an entry at the given
/// slash-separated path.
fn tree_contains_path(_repo: &gix::Repository, tree: &gix::Tree<'_>, path: &str) -> bool {
    // Use the tree's lookup to find the entry by walking path components.
    tree.lookup_entry_by_path(path).ok().flatten().is_some()
}

/// Read the blob content for an artifact at a specific commit version.
///
/// Resolves `version.oid` → commit → tree → `<artifact_id>/content` → blob bytes.
fn read_blob_at_version(
    repo: &gix::Repository,
    artifact_id: &str,
    version: &VersionRef,
) -> Result<Vec<u8>, VcsError> {
    let oid = gix::ObjectId::from_bytes_or_panic(&version.oid);

    let commit_obj = repo
        .find_object(oid)
        .map_err(|e| VcsError::NotFound(format!("commit {oid}: {e}")))?;

    let commit = commit_obj
        .try_into_commit()
        .map_err(|e| VcsError::NotFound(format!("decode commit {oid}: {e}")))?;

    let tree_id = commit
        .tree_id()
        .map_err(|e| VcsError::GitError(format!("tree_id from commit {oid}: {e}")))?;

    let tree = repo
        .find_object(tree_id.detach())
        .map_err(|e| VcsError::GitError(format!("find tree: {e}")))?
        .try_into_tree()
        .map_err(|e| VcsError::GitError(format!("decode tree: {e}")))?;

    let entry_path = format!("{artifact_id}/content");
    let entry = tree
        .lookup_entry_by_path(&entry_path)
        .map_err(|e| VcsError::GitError(format!("lookup {entry_path}: {e}")))?
        .ok_or_else(|| VcsError::NotFound(format!("entry {entry_path} in commit {oid}")))?;

    let blob = repo
        .find_object(entry.object_id())
        .map_err(|e| VcsError::GitError(format!("find blob: {e}")))?;

    Ok(blob.data.clone())
}

/// Compute a line-level diff between two committed versions of an artifact.
fn diff_sync(
    repo_handle: &gix::ThreadSafeRepository,
    artifact_id: &str,
    from: VersionRef,
    to: VersionRef,
) -> Result<DiffPlan, VcsError> {
    let repo = repo_handle.to_thread_local();

    let old_content = read_blob_at_version(&repo, artifact_id, &from)?;
    let new_content = read_blob_at_version(&repo, artifact_id, &to)?;

    Ok(compute_diff(&old_content, &new_content, from, to))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Helper: create a `GixArtifactStore` in a fresh temp dir.
    fn store_in_tmp(tmp: &tempfile::TempDir) -> GixArtifactStore {
        GixArtifactStore::open(tmp.path()).expect("open store")
    }

    // ── 1. test_open_creates_repo_if_missing ──

    #[test]
    fn test_open_creates_repo_if_missing() {
        let tmp = tempfile::tempdir().expect("tmpdir");
        let _store = store_in_tmp(&tmp);
        let git_dir = tmp.path().join(ARTIFACT_REPO_REL).join(".git");
        assert!(git_dir.is_dir(), ".git dir should exist at {git_dir:?}");
    }

    // ── 2. test_open_idempotent ──

    #[test]
    fn test_open_idempotent() {
        let tmp = tempfile::tempdir().expect("tmpdir");
        let _s1 = store_in_tmp(&tmp);
        let _s2 = store_in_tmp(&tmp);
        // If we get here without error, idempotency holds.
    }

    // ── 3. test_commit_artifact_returns_version_ref ──

    #[tokio::test]
    async fn test_commit_artifact_returns_version_ref() {
        let tmp = tempfile::tempdir().expect("tmpdir");
        let store = store_in_tmp(&tmp);
        let vr = store
            .commit_artifact("test-artifact", b"hello", "initial")
            .await
            .expect("commit_artifact");
        assert_ne!(vr.oid, [0u8; 20], "oid should be non-zero");
        assert!(vr.timestamp > 0, "timestamp should be positive");
    }

    // ── 4. test_commit_artifact_content_roundtrip ──

    #[tokio::test]
    async fn test_commit_artifact_content_roundtrip() {
        let tmp = tempfile::tempdir().expect("tmpdir");
        let store = store_in_tmp(&tmp);
        let content = b"round-trip payload \xDE\xAD";
        let vr = store
            .commit_artifact("rt", content.as_slice(), "roundtrip")
            .await
            .expect("commit");

        // Read back: open repo, find commit, find tree entry, read blob.
        let repo = store.repo.to_thread_local();
        let oid = gix::ObjectId::from_bytes_or_panic(&vr.oid);
        let commit = repo
            .find_object(oid)
            .expect("find commit")
            .try_into_commit()
            .expect("as commit");
        let tree_id = commit.tree_id().expect("tree_id");
        let tree = repo
            .find_object(tree_id.detach())
            .expect("find tree")
            .try_into_tree()
            .expect("as tree");
        let entry = tree
            .lookup_entry_by_path("rt/content")
            .expect("lookup ok")
            .expect("entry exists");
        let blob = repo.find_object(entry.object_id()).expect("find blob");
        assert_eq!(blob.data.as_slice(), content.as_slice());
    }

    // ── 5. test_list_versions_empty_artifact ──

    #[tokio::test]
    async fn test_list_versions_empty_artifact() {
        let tmp = tempfile::tempdir().expect("tmpdir");
        let store = store_in_tmp(&tmp);
        // Commit something else so HEAD exists.
        store
            .commit_artifact("other", b"x", "other")
            .await
            .expect("commit other");
        let versions = store.list_versions("nonexistent").await.expect("list");
        assert!(versions.is_empty(), "should be empty for unknown artifact");
    }

    // ── 6. test_list_versions_ordering ──

    #[tokio::test]
    async fn test_list_versions_ordering() {
        let tmp = tempfile::tempdir().expect("tmpdir");
        let store = store_in_tmp(&tmp);
        let _v1 = store
            .commit_artifact("ordered", b"v1", "first")
            .await
            .expect("v1");
        let _v2 = store
            .commit_artifact("ordered", b"v2", "second")
            .await
            .expect("v2");
        let _v3 = store
            .commit_artifact("ordered", b"v3", "third")
            .await
            .expect("v3");

        let versions = store.list_versions("ordered").await.expect("list");
        assert_eq!(versions.len(), 3);
        // Newest-first: walk from HEAD means first returned is the latest commit.
        assert_eq!(versions[0].oid, _v3.oid);
        assert_eq!(versions[2].oid, _v1.oid);
    }

    // ── 7. test_list_versions_counts_match ──

    #[tokio::test]
    async fn test_list_versions_counts_match() {
        let tmp = tempfile::tempdir().expect("tmpdir");
        let store = store_in_tmp(&tmp);
        let n = 5;
        for i in 0..n {
            store
                .commit_artifact(
                    "counted",
                    format!("v{i}").as_bytes(),
                    &format!("commit {i}"),
                )
                .await
                .expect("commit");
        }
        let versions = store.list_versions("counted").await.expect("list");
        assert_eq!(versions.len(), n);
    }

    // ── 8. test_commit_uses_synthetic_author ──

    #[tokio::test]
    async fn test_commit_uses_synthetic_author() {
        let tmp = tempfile::tempdir().expect("tmpdir");
        let store = store_in_tmp(&tmp);
        let vr = store
            .commit_artifact("author-check", b"data", "check author")
            .await
            .expect("commit");

        let repo = store.repo.to_thread_local();
        let oid = gix::ObjectId::from_bytes_or_panic(&vr.oid);
        let commit = repo
            .find_object(oid)
            .expect("find")
            .try_into_commit()
            .expect("as commit");
        let decoded = commit.decode().expect("decode");
        let author_name = decoded.author().expect("decode author").name.to_string();
        assert!(
            author_name.contains("Helios"),
            "author should contain 'Helios', got: {author_name}"
        );
    }

    // ── 9. test_artifact_repo_isolation ──

    #[test]
    fn test_artifact_repo_isolation() {
        let tmp = tempfile::tempdir().expect("tmpdir");
        // Create a user .git/ in the parent (workspace) dir.
        let user_git = tmp.path().join(".git");
        std::fs::create_dir_all(&user_git).expect("create user .git");
        std::fs::write(user_git.join("HEAD"), "ref: refs/heads/main\n").expect("write HEAD");

        // Open the artifact store — it should NOT discover the parent .git/.
        let store = store_in_tmp(&tmp);
        let repo = store.repo.to_thread_local();
        let repo_git_dir = repo.git_dir().to_path_buf();
        let expected = tmp.path().join(ARTIFACT_REPO_REL).join(".git");
        assert_eq!(
            repo_git_dir, expected,
            "artifact repo should use its own .git, not parent's"
        );
    }

    // ── 10. test_diff_invalid_version_ref_errors ──

    #[tokio::test]
    async fn test_diff_invalid_version_ref_errors() {
        let tmp = tempfile::tempdir().expect("tmpdir");
        let store = store_in_tmp(&tmp);
        // Commit something so HEAD exists.
        let v1 = store
            .commit_artifact("diff-err", b"content", "v1")
            .await
            .expect("commit");

        // Use a fabricated VersionRef with an oid that doesn't exist.
        let fake = VersionRef {
            oid: [0xFF; 20],
            timestamp: 0,
        };

        let result = store.diff("diff-err", v1, fake).await;
        assert!(
            result.is_err(),
            "diff with non-existent VersionRef should error"
        );
        let err_msg = format!("{}", result.unwrap_err());
        // Should surface as a NotFound (or at least a VCS error).
        assert!(
            err_msg.contains("not found") || err_msg.contains("vcs"),
            "error should indicate not-found, got: {err_msg}"
        );
    }

    // ── 11. test_concurrent_commits_do_not_corrupt ──

    #[tokio::test]
    async fn test_concurrent_commits_do_not_corrupt() {
        let tmp = tempfile::tempdir().expect("tmpdir");
        let store = Arc::new(store_in_tmp(&tmp));
        let mut handles = Vec::new();

        for i in 0..10 {
            let s = store.clone();
            handles.push(tokio::spawn(async move {
                s.commit_artifact(
                    &format!("concurrent-{i}"),
                    format!("payload-{i}").as_bytes(),
                    &format!("concurrent commit {i}"),
                )
                .await
            }));
        }

        let mut successes = 0;
        for h in handles {
            let result = h.await.expect("join");
            result.expect("commit should succeed");
            successes += 1;
        }
        assert_eq!(successes, 10, "all 10 concurrent commits should succeed");
    }
}
