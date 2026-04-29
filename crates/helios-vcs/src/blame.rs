//! Simplified blame for artifact content.
//!
//! [`blame_artifact`] annotates each line of an artifact's current content
//! with the [`VersionRef`] of the commit that last changed it.
//!
//! # Algorithm
//!
//! This uses an O(versions × lines) rev-walk approach rather than the native
//! `gix::blame` API which is marked unstable in gix 0.83. For each line we
//! track the last version that changed it by diffing adjacent commits.
//!
//! Upgrade path: once `gix::blame` stabilises (Phase 15) this module can be
//! replaced with the native implementation without changing the public API.
//!
//! # Design notes
//!
//! - Read-only: no locks required.
//! - All gix operations run inside [`tokio::task::spawn_blocking`].
//! - Returns one [`BlameLine`] per line of the artifact's current content
//!   (newest HEAD version).

use crate::error::VcsError;
use crate::gix_store::GixArtifactStore;
use crate::types::VersionRef;

/// A single line annotated with the commit that last changed it.
#[derive(Debug, Clone)]
pub struct BlameLine {
    /// 1-based line number in the current artifact content.
    pub line_no: usize,
    /// The text of the line (without trailing newline).
    pub content: String,
    /// The version (commit) that last modified this line.
    pub version: VersionRef,
}

/// Annotate every line of `artifact_id`'s current HEAD content with the
/// [`VersionRef`] of the commit that last changed it.
///
/// Returns one [`BlameLine`] per line, in document order (line 1 first).
/// If the artifact has no committed versions, returns an empty `Vec`.
///
/// # Errors
///
/// Returns [`VcsError::GitError`] if rev-walk or object lookup fails.
pub async fn blame_artifact(
    store: &GixArtifactStore,
    artifact_id: &str,
) -> Result<Vec<BlameLine>, VcsError> {
    let repo_handle = store.repo_handle().clone();
    let artifact_id = artifact_id.to_owned();

    tokio::task::spawn_blocking(move || blame_artifact_sync(&repo_handle, &artifact_id))
        .await
        .map_err(|e| VcsError::GitError(format!("spawn_blocking join: {e}")))?
}

// ---------------------------------------------------------------------------
// Synchronous implementation
// ---------------------------------------------------------------------------

fn blame_artifact_sync(
    repo_handle: &gix::ThreadSafeRepository,
    artifact_id: &str,
) -> Result<Vec<BlameLine>, VcsError> {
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

    // Walk from HEAD, collecting all commits that contain this artifact.
    // We store them oldest-first so we can iterate from first to last.
    let walk = repo
        .rev_walk([head_id])
        .all()
        .map_err(|e| VcsError::GitError(format!("rev_walk: {e}")))?;

    let mut artifact_commits: Vec<(gix::ObjectId, String)> = Vec::new();

    for info_result in walk {
        let info = info_result.map_err(|e| VcsError::GitError(format!("rev_walk iter: {e}")))?;
        let commit_id = info.id;

        let Some(blob_content) = read_blob_opt(&repo, &entry_path, commit_id)? else {
            continue; // This commit doesn't contain the artifact.
        };
        artifact_commits.push((commit_id, blob_content));
    }

    if artifact_commits.is_empty() {
        return Ok(vec![]);
    }

    // Reverse to oldest-first for the forward pass.
    artifact_commits.reverse();

    // The current content is the newest version (last after reversing).
    let current_content = artifact_commits.last().expect("non-empty").1.clone();
    let current_lines: Vec<&str> = current_content.lines().collect();
    let n_lines = current_lines.len();

    if n_lines == 0 {
        return Ok(vec![]);
    }

    // blame[i] = VersionRef of the commit that last changed line i (0-indexed).
    // Initialise with the first (oldest) commit that introduced the artifact.
    let first_commit = artifact_commits[0].0;
    let first_ref = commit_id_to_version_ref(&repo, first_commit)?;
    let mut blame: Vec<VersionRef> = vec![first_ref; n_lines];

    // Forward pass: for each consecutive pair, diff and update blame for
    // lines that changed.
    for window in artifact_commits.windows(2) {
        let (old_id, ref old_text) = window[0];
        let (new_id, ref new_text) = window[1];
        let _ = old_id; // old_id not needed here; diff is text-based.

        let new_ref = commit_id_to_version_ref(&repo, new_id)?;

        // Compute which new-side lines were introduced by this commit.
        let diff = similar::TextDiff::from_lines(old_text.as_str(), new_text.as_str());
        for op in diff.ops() {
            match op {
                similar::DiffOp::Replace {
                    new_index, new_len, ..
                }
                | similar::DiffOp::Insert {
                    new_index, new_len, ..
                } => {
                    // These new-side lines were added/changed in this commit.
                    for (line_idx, slot) in
                        blame.iter_mut().enumerate().skip(*new_index).take(*new_len)
                    {
                        let _ = line_idx;
                        *slot = new_ref;
                    }
                },
                _ => {},
            }
        }
    }

    // Build the output.
    let result = current_lines
        .iter()
        .enumerate()
        .map(|(i, line)| BlameLine {
            line_no: i + 1,
            content: (*line).to_owned(),
            version: blame[i],
        })
        .collect();

    Ok(result)
}

/// Read blob text for `entry_path` at `commit_id`, or `None` if not present.
fn read_blob_opt(
    repo: &gix::Repository,
    entry_path: &str,
    commit_id: gix::ObjectId,
) -> Result<Option<String>, VcsError> {
    let commit_obj = repo
        .find_object(commit_id)
        .map_err(|e| VcsError::GitError(format!("find commit {commit_id}: {e}")))?;
    let commit = commit_obj
        .try_into_commit()
        .map_err(|e| VcsError::GitError(format!("decode commit {commit_id}: {e}")))?;
    let tree_id = commit
        .tree_id()
        .map_err(|e| VcsError::GitError(format!("tree_id: {e}")))?;
    let tree = repo
        .find_object(tree_id.detach())
        .map_err(|e| VcsError::GitError(format!("find tree: {e}")))?
        .try_into_tree()
        .map_err(|e| VcsError::GitError(format!("decode tree: {e}")))?;

    let Some(entry) = tree
        .lookup_entry_by_path(entry_path)
        .map_err(|e| VcsError::GitError(format!("lookup {entry_path}: {e}")))?
    else {
        return Ok(None);
    };

    let blob = repo
        .find_object(entry.object_id())
        .map_err(|e| VcsError::GitError(format!("find blob: {e}")))?;

    Ok(Some(String::from_utf8_lossy(&blob.data).into_owned()))
}

/// Extract commit timestamp and build a `VersionRef`.
fn commit_id_to_version_ref(
    repo: &gix::Repository,
    commit_id: gix::ObjectId,
) -> Result<VersionRef, VcsError> {
    let obj = repo
        .find_object(commit_id)
        .map_err(|e| VcsError::GitError(format!("find commit {commit_id}: {e}")))?;
    let commit = obj
        .try_into_commit()
        .map_err(|e| VcsError::GitError(format!("decode commit {commit_id}: {e}")))?;
    let decoded = commit
        .decode()
        .map_err(|e| VcsError::GitError(format!("decode commit fields: {e}")))?;
    let timestamp = decoded
        .author()
        .map_err(|e| VcsError::GitError(format!("decode author: {e}")))?
        .seconds();

    let mut oid_bytes = [0u8; 20];
    oid_bytes.copy_from_slice(commit_id.as_bytes());
    Ok(VersionRef {
        oid: oid_bytes,
        timestamp,
    })
}

#[cfg(test)]
mod tests {
    use crate::gix_store::GixArtifactStore;
    use crate::store::ArtifactStore;

    use super::*;

    // ── 1. test_blame_empty_repo ──

    #[tokio::test]
    async fn test_blame_empty_repo() {
        let tmp = tempfile::tempdir().expect("tmpdir");
        let store = GixArtifactStore::open(tmp.path()).expect("open");
        let lines = blame_artifact(&store, "nobody").await.expect("blame");
        assert!(lines.is_empty(), "empty repo should produce empty blame");
    }

    // ── 2. test_blame_single_commit ──
    // All lines in a single-commit artifact trace back to that commit.

    #[tokio::test]
    async fn test_blame_single_commit() {
        let tmp = tempfile::tempdir().expect("tmpdir");
        let store = GixArtifactStore::open(tmp.path()).expect("open");

        let v1 = store
            .commit_artifact("art", b"line1\nline2\nline3\n", "initial")
            .await
            .expect("v1");

        let lines = blame_artifact(&store, "art").await.expect("blame");
        assert_eq!(lines.len(), 3);
        for bl in &lines {
            assert_eq!(
                bl.version.oid, v1.oid,
                "all lines should blame v1 in a single-commit artifact"
            );
        }
    }

    // ── 3. test_blame_line_numbers ──

    #[tokio::test]
    async fn test_blame_line_numbers() {
        let tmp = tempfile::tempdir().expect("tmpdir");
        let store = GixArtifactStore::open(tmp.path()).expect("open");

        store
            .commit_artifact("art", b"a\nb\nc\n", "v1")
            .await
            .expect("v1");

        let lines = blame_artifact(&store, "art").await.expect("blame");
        assert_eq!(lines[0].line_no, 1);
        assert_eq!(lines[1].line_no, 2);
        assert_eq!(lines[2].line_no, 3);
        assert_eq!(lines[0].content, "a");
        assert_eq!(lines[1].content, "b");
        assert_eq!(lines[2].content, "c");
    }

    // ── 4. test_blame_changed_line_attributes_new_commit ──
    // After changing line 2, blame for line 2 should point to v2.

    #[tokio::test]
    async fn test_blame_changed_line_attributes_new_commit() {
        let tmp = tempfile::tempdir().expect("tmpdir");
        let store = GixArtifactStore::open(tmp.path()).expect("open");

        let v1 = store
            .commit_artifact("art", b"line1\nline2\nline3\n", "v1")
            .await
            .expect("v1");
        let v2 = store
            .commit_artifact("art", b"line1\nLINE2\nline3\n", "v2")
            .await
            .expect("v2");

        let lines = blame_artifact(&store, "art").await.expect("blame");
        assert_eq!(lines.len(), 3);

        // Line 1 (unchanged) should still blame v1.
        assert_eq!(
            lines[0].version.oid, v1.oid,
            "unchanged line should blame first commit"
        );
        // Line 2 (changed) should blame v2.
        assert_eq!(
            lines[1].version.oid, v2.oid,
            "changed line should blame the modifying commit"
        );
        // Line 3 (unchanged) should still blame v1.
        assert_eq!(
            lines[2].version.oid, v1.oid,
            "unchanged line should blame first commit"
        );
    }

    // ── 5. test_blame_added_line_attributes_new_commit ──

    #[tokio::test]
    async fn test_blame_added_line_attributes_new_commit() {
        let tmp = tempfile::tempdir().expect("tmpdir");
        let store = GixArtifactStore::open(tmp.path()).expect("open");

        store
            .commit_artifact("art", b"a\nb\n", "v1")
            .await
            .expect("v1");
        let v2 = store
            .commit_artifact("art", b"a\nnew\nb\n", "v2")
            .await
            .expect("v2");

        let lines = blame_artifact(&store, "art").await.expect("blame");
        assert_eq!(lines.len(), 3);
        // The inserted line "new" (line 2) should blame v2.
        assert_eq!(
            lines[1].version.oid, v2.oid,
            "inserted line should blame the inserting commit"
        );
    }

    // ── 6. test_blame_ignores_other_artifacts ──
    // Commits for a different artifact do not corrupt blame for this one.

    #[tokio::test]
    async fn test_blame_ignores_other_artifacts() {
        let tmp = tempfile::tempdir().expect("tmpdir");
        let store = GixArtifactStore::open(tmp.path()).expect("open");

        let v1 = store
            .commit_artifact("art", b"line1\nline2\n", "v1")
            .await
            .expect("v1");
        // Interleave commits for a different artifact.
        store
            .commit_artifact("other", b"x\n", "other-v1")
            .await
            .expect("other-v1");
        store
            .commit_artifact("other", b"y\n", "other-v2")
            .await
            .expect("other-v2");

        let lines = blame_artifact(&store, "art").await.expect("blame");
        assert_eq!(lines.len(), 2);
        // Both lines should still blame v1 (the only commit that touched "art").
        for bl in &lines {
            assert_eq!(
                bl.version.oid, v1.oid,
                "blame should not be corrupted by commits to other artifacts"
            );
        }
    }
}
