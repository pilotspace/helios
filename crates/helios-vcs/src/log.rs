//! Artifact version log — paginated commit history for a single artifact.
//!
//! [`artifact_log`] walks the artifact repo's commit history from HEAD and
//! returns only the commits that touched `<artifact_id>/content`, optionally
//! limited to `limit` most-recent entries.
//!
//! # Design notes
//!
//! - Read-only: no locks required, safe to call concurrently.
//! - Runs inside [`tokio::task::spawn_blocking`] because gix ops are sync.
//! - Returns [`VersionRef`] slices (newest-first) matching the convention
//!   established by [`crate::ArtifactStore::list_versions`].

use crate::error::VcsError;
use crate::gix_store::GixArtifactStore;
use crate::types::VersionRef;

/// Return up to `limit` most-recent versions of `artifact_id`.
///
/// If `limit` is `None` all versions are returned (equivalent to
/// [`crate::ArtifactStore::list_versions`] but without going through the
/// trait).
///
/// # Errors
///
/// Returns [`VcsError::GitError`] if rev-walk or object lookup fails.
pub async fn artifact_log(
    store: &GixArtifactStore,
    artifact_id: &str,
    limit: Option<usize>,
) -> Result<Vec<VersionRef>, VcsError> {
    let repo_handle = store.repo_handle().clone();
    let artifact_id = artifact_id.to_owned();

    tokio::task::spawn_blocking(move || artifact_log_sync(&repo_handle, &artifact_id, limit))
        .await
        .map_err(|e| VcsError::GitError(format!("spawn_blocking join: {e}")))?
}

// ---------------------------------------------------------------------------
// Synchronous helpers
// ---------------------------------------------------------------------------

fn artifact_log_sync(
    repo_handle: &gix::ThreadSafeRepository,
    artifact_id: &str,
    limit: Option<usize>,
) -> Result<Vec<VersionRef>, VcsError> {
    let repo = repo_handle.to_thread_local();

    let Some(head_id) = repo
        .head()
        .ok()
        .and_then(|h| h.into_peeled_id().ok())
        .map(gix::Id::detach)
    else {
        return Ok(vec![]); // Empty repo.
    };

    let entry_path = format!("{artifact_id}/content");
    let mut versions = Vec::new();
    // Track the last-seen blob OID to emit only commits that **changed** the
    // artifact (mirrors `git log -- <path>` semantics). A `None` means we have
    // not yet seen any commit containing this artifact.
    let mut last_blob_id: Option<gix::ObjectId> = None;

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

        let tree_id = commit
            .tree_id()
            .map_err(|e| VcsError::GitError(format!("tree_id from commit: {e}")))?;

        let tree = repo
            .find_object(tree_id.detach())
            .map_err(|e| VcsError::GitError(format!("find tree: {e}")))?
            .try_into_tree()
            .map_err(|e| VcsError::GitError(format!("decode tree: {e}")))?;

        // Resolve the blob for this artifact in this commit's tree.
        let current_blob = tree
            .lookup_entry_by_path(&entry_path)
            .ok()
            .flatten()
            .map(|entry| entry.object_id());

        match (current_blob, last_blob_id) {
            (None, _) => {
                // Artifact not present in this commit — skip.
            },
            (Some(blob), Some(prev)) if blob == prev => {
                // Same blob as the previous (newer) commit — this commit didn't
                // change the artifact content, skip it.
            },
            (Some(blob), _) => {
                // Blob changed (or first occurrence) — this commit modified the artifact.
                if limit.is_some_and(|cap| versions.len() >= cap) {
                    break;
                }

                let decoded = commit
                    .decode()
                    .map_err(|e| VcsError::GitError(format!("decode commit fields: {e}")))?;
                let timestamp = decoded
                    .author()
                    .map_err(|e| VcsError::GitError(format!("decode author: {e}")))?
                    .seconds();

                let mut oid_bytes = [0u8; 20];
                oid_bytes.copy_from_slice(commit_id.as_bytes());

                versions.push(VersionRef {
                    oid: oid_bytes,
                    timestamp,
                });
                last_blob_id = Some(blob);
            },
        }
    }

    Ok(versions)
}

#[cfg(test)]
mod tests {
    use crate::gix_store::GixArtifactStore;
    use crate::store::ArtifactStore;

    use super::*;

    // ── 1. test_artifact_log_empty ──

    #[tokio::test]
    async fn test_artifact_log_empty() {
        let tmp = tempfile::tempdir().expect("tmpdir");
        let store = GixArtifactStore::open(tmp.path()).expect("open");
        let log = artifact_log(&store, "nobody", None).await.expect("log");
        assert!(log.is_empty(), "empty repo yields empty log");
    }

    // ── 2. test_artifact_log_ordering ──

    #[tokio::test]
    async fn test_artifact_log_ordering() {
        let tmp = tempfile::tempdir().expect("tmpdir");
        let store = GixArtifactStore::open(tmp.path()).expect("open");

        let v1 = store
            .commit_artifact("art", b"v1", "first")
            .await
            .expect("v1");
        let v2 = store
            .commit_artifact("art", b"v2", "second")
            .await
            .expect("v2");

        let log = artifact_log(&store, "art", None).await.expect("log");
        assert_eq!(log.len(), 2, "both versions in log");
        // Newest-first: v2 then v1.
        assert_eq!(log[0].oid, v2.oid, "newest first");
        assert_eq!(log[1].oid, v1.oid, "oldest last");
    }

    // ── 3. test_artifact_log_limit ──

    #[tokio::test]
    async fn test_artifact_log_limit() {
        let tmp = tempfile::tempdir().expect("tmpdir");
        let store = GixArtifactStore::open(tmp.path()).expect("open");

        for i in 0u8..5 {
            store
                .commit_artifact("art", &[i], &format!("v{i}"))
                .await
                .expect("commit");
        }

        let log = artifact_log(&store, "art", Some(3)).await.expect("log");
        assert_eq!(log.len(), 3, "limit=3 returns exactly 3");
    }

    // ── 4. test_artifact_log_isolates_artifact ──

    #[tokio::test]
    async fn test_artifact_log_isolates_artifact() {
        let tmp = tempfile::tempdir().expect("tmpdir");
        let store = GixArtifactStore::open(tmp.path()).expect("open");

        // Commits for "alpha" and "beta" are interleaved.
        store
            .commit_artifact("alpha", b"a1", "a1")
            .await
            .expect("a1");
        store
            .commit_artifact("beta", b"b1", "b1")
            .await
            .expect("b1");
        store
            .commit_artifact("alpha", b"a2", "a2")
            .await
            .expect("a2");

        let alpha_log = artifact_log(&store, "alpha", None)
            .await
            .expect("alpha log");
        let beta_log = artifact_log(&store, "beta", None).await.expect("beta log");

        assert_eq!(alpha_log.len(), 2, "alpha has 2 versions");
        assert_eq!(beta_log.len(), 1, "beta has 1 version");
    }

    // ── 5. test_100_version_stress ──
    //
    // SC4: verify the artifact log scales to 100 committed versions without
    // error or truncation.

    #[tokio::test]
    async fn test_100_version_stress() {
        let tmp = tempfile::tempdir().expect("tmpdir");
        let store = GixArtifactStore::open(tmp.path()).expect("open");

        for i in 0u8..100 {
            store
                .commit_artifact("stress-art", &[i], &format!("version {i}"))
                .await
                .unwrap_or_else(|e| panic!("commit {i} failed: {e}"));
        }

        let log = artifact_log(&store, "stress-art", None)
            .await
            .expect("100-version log");
        assert_eq!(log.len(), 100, "all 100 versions must be present in log");

        // Newest-first invariant: timestamps must be non-increasing.
        // (Two commits in the same wall-clock second are allowed to be equal.)
        for pair in log.windows(2) {
            assert!(
                pair[0].timestamp >= pair[1].timestamp,
                "log must be newest-first: {} < {}",
                pair[0].timestamp,
                pair[1].timestamp
            );
        }
    }
}
