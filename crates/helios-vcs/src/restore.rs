//! Restore and per-hunk accept/reject for artifact versions.
//!
//! Provides two operations:
//!
//! 1. [`restore_to_version`] — restore an artifact to an earlier committed
//!    version by reading its blob and committing it as the new HEAD.
//!
//! 2. [`apply_hunks`] — SC3 per-hunk accept/reject. Reads the base content
//!    at a given version, applies only the caller-selected hunks from a
//!    [`DiffPlan`], and commits the result as a new version.
//!
//! # Design notes
//!
//! - Both operations write to the **artifact repo** (`.helios/artifacts/.git/`).
//! - All gix operations run inside [`tokio::task::spawn_blocking`].
//! - Write serialisation uses the same lock as [`crate::GixArtifactStore`].
//! - Per-hunk application uses the `similar` crate's `TextDiff` +
//!   `DiffOp` machinery to identify line regions; accepted hunks keep the
//!   "new" lines, rejected hunks keep the "old" lines.

use std::fmt::Write as _;

use similar::TextDiff;

use crate::error::VcsError;
use crate::gix_store::GixArtifactStore;
use crate::types::{DiffPlan, VersionRef};

// ---------------------------------------------------------------------------
// Internal tagged-op type — placed at module level to satisfy clippy
// `items_after_statements`.
// ---------------------------------------------------------------------------

/// An op tagged with either "always keep" (Equal) or "belongs to hunk N".
#[derive(Clone)]
enum TaggedOp {
    /// An equal (unchanged) region — always emitted verbatim.
    Equal(similar::DiffOp),
    /// A changed region belonging to the given hunk index.
    Changed { op: similar::DiffOp, hunk: usize },
}

// ---------------------------------------------------------------------------
// Public async API
// ---------------------------------------------------------------------------

/// Restore `artifact_id` to the content stored at `target_version`.
///
/// Reads the blob from the artifact repo at `target_version` and commits it
/// as a new version with a descriptive message. The artifact's HEAD advances
/// to this new commit, but the old history is preserved.
///
/// # Returns
///
/// The [`VersionRef`] of the new commit produced by the restore.
///
/// # Errors
///
/// - [`VcsError::NotFound`] if `target_version` does not contain the artifact.
/// - [`VcsError::GitError`] on gix failure.
pub async fn restore_to_version(
    store: &GixArtifactStore,
    artifact_id: &str,
    target_version: VersionRef,
) -> Result<VersionRef, VcsError> {
    let repo_handle = store.repo_handle().clone();
    let write_lock = store.write_lock().clone();
    let artifact_id = artifact_id.to_owned();

    tokio::task::spawn_blocking(move || {
        let _guard = write_lock.blocking_lock();
        restore_to_version_sync(&repo_handle, &artifact_id, target_version)
    })
    .await
    .map_err(|e| VcsError::GitError(format!("spawn_blocking join: {e}")))?
}

/// Apply a subset of hunks from `plan` to the base version of `artifact_id`.
///
/// SC3 per-hunk accept/reject: the caller provides a [`DiffPlan`] (typically
/// produced by [`crate::ArtifactStore::diff`]) and a list of hunk indices to
/// **accept**. Accepted hunks take the "new" lines; rejected hunks keep the
/// "old" lines. The merged result is committed as a new version.
///
/// # Parameters
///
/// - `store`: the `GixArtifactStore` (provides the repo handle and write lock).
/// - `artifact_id`: the artifact to operate on.
/// - `plan`: a [`DiffPlan`] between `from` and `to` versions.
/// - `accepted_hunk_indices`: indices into `plan.hunks` to accept (0-based).
///   Indices outside `plan.hunks.len()` are silently ignored.
///
/// # Returns
///
/// The [`VersionRef`] of the newly committed version.
///
/// # Errors
///
/// - [`VcsError::NotFound`] if `plan.from` does not contain the artifact.
/// - [`VcsError::GitError`] on gix failure.
pub async fn apply_hunks(
    store: &GixArtifactStore,
    artifact_id: &str,
    plan: DiffPlan,
    accepted_hunk_indices: Vec<usize>,
) -> Result<VersionRef, VcsError> {
    let repo_handle = store.repo_handle().clone();
    let write_lock = store.write_lock().clone();
    let artifact_id = artifact_id.to_owned();

    tokio::task::spawn_blocking(move || {
        let _guard = write_lock.blocking_lock();
        apply_hunks_sync(&repo_handle, &artifact_id, &plan, &accepted_hunk_indices)
    })
    .await
    .map_err(|e| VcsError::GitError(format!("spawn_blocking join: {e}")))?
}

// ---------------------------------------------------------------------------
// Synchronous helpers (run inside spawn_blocking)
// ---------------------------------------------------------------------------

fn restore_to_version_sync(
    repo_handle: &gix::ThreadSafeRepository,
    artifact_id: &str,
    target_version: VersionRef,
) -> Result<VersionRef, VcsError> {
    let repo = repo_handle.to_thread_local();
    let content = read_blob_at_version_sync(&repo, artifact_id, &target_version)?;

    // Build a 7-char short hex for the restore message.
    let short_hex: String =
        target_version
            .oid
            .iter()
            .take(4)
            .fold(String::with_capacity(8), |mut s, b| {
                let _ = write!(s, "{b:02x}");
                s
            });
    let message = format!("restore {artifact_id} to {short_hex}");
    commit_content_sync(repo_handle, artifact_id, &content, &message)
}

/// Tag each `DiffOp` with its hunk index (non-Equal runs are grouped into
/// consecutive hunks separated by Equal regions).
fn tag_ops(ops: &[similar::DiffOp]) -> (Vec<TaggedOp>, usize) {
    let mut tagged = Vec::with_capacity(ops.len());
    let mut hunk_counter: usize = 0;
    let mut in_hunk = false;

    for &op in ops {
        if let similar::DiffOp::Equal { .. } = op {
            if in_hunk {
                hunk_counter += 1;
                in_hunk = false;
            }
            tagged.push(TaggedOp::Equal(op));
        } else {
            in_hunk = true;
            tagged.push(TaggedOp::Changed {
                op,
                hunk: hunk_counter,
            });
        }
    }
    let total = if in_hunk {
        hunk_counter + 1
    } else {
        hunk_counter
    };
    (tagged, total)
}

/// Emit lines from `src` at [start, start+len).
fn push_lines(output: &mut String, src: &[&str], start: usize, len: usize) {
    for line in src.iter().skip(start).take(len) {
        output.push_str(line);
        output.push('\n');
    }
}

fn apply_hunks_sync(
    repo_handle: &gix::ThreadSafeRepository,
    artifact_id: &str,
    plan: &DiffPlan,
    accepted_hunk_indices: &[usize],
) -> Result<VersionRef, VcsError> {
    let repo = repo_handle.to_thread_local();

    let base_content = read_blob_at_version_sync(&repo, artifact_id, &plan.from)?;
    let base_text = String::from_utf8_lossy(&base_content);

    let target_content = read_blob_at_version_sync(&repo, artifact_id, &plan.to)?;
    let target_text = String::from_utf8_lossy(&target_content);

    // Re-compute ops directly (no unified-diff builder — avoids usize overflow
    // that the context_radius path can trigger).
    let diff = TextDiff::from_lines(base_text.as_ref(), target_text.as_ref());
    let (tagged, total_hunks) = tag_ops(diff.ops());

    if total_hunks == 0 {
        let message = format!("apply hunks to {artifact_id} (no changes)");
        return commit_content_sync(repo_handle, artifact_id, &base_content, &message);
    }

    let old_lines: Vec<&str> = base_text.lines().collect();
    let new_lines: Vec<&str> = target_text.lines().collect();
    let mut output = String::new();

    for t in &tagged {
        match t {
            TaggedOp::Equal(op) => {
                if let similar::DiffOp::Equal { old_index, len, .. } = op {
                    push_lines(&mut output, &old_lines, *old_index, *len);
                }
            },
            TaggedOp::Changed { op, hunk } => {
                let accepted = accepted_hunk_indices.contains(hunk);
                match op {
                    similar::DiffOp::Replace {
                        old_index,
                        old_len,
                        new_index,
                        new_len,
                    } => {
                        if accepted {
                            push_lines(&mut output, &new_lines, *new_index, *new_len);
                        } else {
                            push_lines(&mut output, &old_lines, *old_index, *old_len);
                        }
                    },
                    similar::DiffOp::Delete {
                        old_index, old_len, ..
                    } => {
                        if !accepted {
                            push_lines(&mut output, &old_lines, *old_index, *old_len);
                        }
                    },
                    similar::DiffOp::Insert {
                        new_index, new_len, ..
                    } => {
                        if accepted {
                            push_lines(&mut output, &new_lines, *new_index, *new_len);
                        }
                    },
                    similar::DiffOp::Equal { .. } => {
                        // Unreachable: Equal ops are tagged as TaggedOp::Equal above.
                    },
                }
            },
        }
    }

    let message = format!(
        "apply {} of {total_hunks} hunks to {artifact_id}",
        accepted_hunk_indices.len(),
    );
    commit_content_sync(repo_handle, artifact_id, output.as_bytes(), &message)
}

/// Commit arbitrary `content` bytes as a new version of `artifact_id`.
///
/// Mirrors the logic in `GixArtifactStore::commit_artifact` but runs
/// synchronously inside `spawn_blocking`.
fn commit_content_sync(
    repo_handle: &gix::ThreadSafeRepository,
    artifact_id: &str,
    content: &[u8],
    message: &str,
) -> Result<VersionRef, VcsError> {
    use gix::object::tree::EntryKind;

    let repo = repo_handle.to_thread_local();

    let blob_id = repo
        .write_blob(content)
        .map_err(|e| VcsError::GitError(format!("write blob: {e}")))?;

    let head_commit = repo
        .head()
        .ok()
        .and_then(|h| h.into_peeled_id().ok())
        .map(gix::Id::detach);

    let empty_tree = gix::objs::Tree::empty();
    let base_tree_id = if let Some(parent) = head_commit {
        let commit_obj = repo
            .find_object(parent)
            .map_err(|e| VcsError::GitError(format!("find parent commit: {e}")))?;
        let commit = commit_obj
            .try_into_commit()
            .map_err(|e| VcsError::GitError(format!("decode parent commit: {e}")))?;
        commit
            .tree_id()
            .map_err(|e| VcsError::GitError(format!("read tree id from commit: {e}")))?
            .detach()
    } else {
        repo.write_object(&empty_tree)
            .map_err(|e| VcsError::GitError(format!("write empty tree: {e}")))?
            .detach()
    };

    let tree_obj = repo
        .find_object(base_tree_id)
        .map_err(|e| VcsError::GitError(format!("find base tree: {e}")))?
        .try_into_tree()
        .map_err(|e| VcsError::GitError(format!("decode base tree: {e}")))?;

    let tree_path = format!("{artifact_id}/content");
    let mut editor = tree_obj
        .edit()
        .map_err(|e| VcsError::GitError(format!("create tree editor: {e}")))?;
    editor
        .upsert(&tree_path, EntryKind::Blob, blob_id.detach())
        .map_err(|e| VcsError::GitError(format!("upsert tree entry: {e}")))?;
    let new_tree_id = editor
        .write()
        .map_err(|e| VcsError::GitError(format!("write tree: {e}")))?
        .detach();

    let now = chrono::Utc::now().timestamp();
    let time_str = format!("{now} +0000");
    let sig = gix::actor::SignatureRef {
        name: "Helios Agent".into(),
        email: "helios@localhost".into(),
        time: &time_str,
    };

    let parents: Vec<gix::ObjectId> = head_commit.iter().copied().collect();
    let commit_id = repo
        .commit_as(sig, sig, "HEAD", message, new_tree_id, parents)
        .map_err(|e| VcsError::GitError(format!("commit: {e}")))?;

    let mut oid_bytes = [0u8; 20];
    oid_bytes.copy_from_slice(commit_id.as_bytes());
    Ok(VersionRef {
        oid: oid_bytes,
        timestamp: now,
    })
}

/// Read the blob content for `artifact_id` at `version`.
fn read_blob_at_version_sync(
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

#[cfg(test)]
mod tests {
    use crate::diff::compute_diff;
    use crate::gix_store::GixArtifactStore;
    use crate::store::ArtifactStore;

    use super::*;

    async fn seed_store(tmp: &tempfile::TempDir, content: &[u8]) -> (GixArtifactStore, VersionRef) {
        let store = GixArtifactStore::open(tmp.path()).expect("open store");
        let vr = store
            .commit_artifact("art", content, "initial")
            .await
            .expect("commit");
        (store, vr)
    }

    // ── 1. test_restore_to_version_roundtrip ──

    #[tokio::test]
    async fn test_restore_to_version_roundtrip() {
        let tmp = tempfile::tempdir().expect("tmpdir");
        let (store, v1) = seed_store(&tmp, b"original content\n").await;
        store
            .commit_artifact("art", b"modified content\n", "modify")
            .await
            .expect("v2");
        let v_restored = restore_to_version(&store, "art", v1)
            .await
            .expect("restore");
        let diff = store.diff("art", v1, v_restored).await.expect("diff");
        assert!(
            diff.hunks.is_empty(),
            "restored version should match original — no diff expected"
        );
    }

    // ── 2. test_restore_creates_new_commit ──

    #[tokio::test]
    async fn test_restore_creates_new_commit() {
        let tmp = tempfile::tempdir().expect("tmpdir");
        let (store, v1) = seed_store(&tmp, b"line1\nline2\n").await;
        store
            .commit_artifact("art", b"changed\n", "change")
            .await
            .expect("v2");
        let v_restored = restore_to_version(&store, "art", v1)
            .await
            .expect("restore");
        assert_ne!(
            v_restored.oid, v1.oid,
            "restore should produce a new commit"
        );
    }

    // ── 3. test_restore_nonexistent_version_errors ──

    #[tokio::test]
    async fn test_restore_nonexistent_version_errors() {
        let tmp = tempfile::tempdir().expect("tmpdir");
        let store = GixArtifactStore::open(tmp.path()).expect("open");
        store
            .commit_artifact("art", b"x", "seed")
            .await
            .expect("seed");
        let ghost = VersionRef {
            oid: [0xDE; 20],
            timestamp: 0,
        };
        let result = restore_to_version(&store, "art", ghost).await;
        assert!(result.is_err(), "restoring a nonexistent version must fail");
    }

    // ── 4. test_apply_hunks_accept_all ──

    #[tokio::test]
    async fn test_apply_hunks_accept_all() {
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
        let plan = store.diff("art", v1, v2).await.expect("diff");
        let n_hunks = plan.hunks.len();
        let v_result = apply_hunks(&store, "art", plan, (0..n_hunks).collect())
            .await
            .expect("apply_hunks");
        let check = store.diff("art", v2, v_result).await.expect("check");
        assert!(
            check.hunks.is_empty(),
            "accepting all hunks should yield content identical to target"
        );
    }

    // ── 5. test_apply_hunks_reject_all ──

    #[tokio::test]
    async fn test_apply_hunks_reject_all() {
        let tmp = tempfile::tempdir().expect("tmpdir");
        let store = GixArtifactStore::open(tmp.path()).expect("open");
        let v1 = store
            .commit_artifact("art", b"alpha\nbeta\ngamma\n", "v1")
            .await
            .expect("v1");
        let v2 = store
            .commit_artifact("art", b"alpha\nBETA\ngamma\n", "v2")
            .await
            .expect("v2");
        let plan = store.diff("art", v1, v2).await.expect("diff");
        let v_result = apply_hunks(&store, "art", plan, vec![])
            .await
            .expect("apply_hunks reject all");
        let check = store.diff("art", v1, v_result).await.expect("check");
        assert!(
            check.hunks.is_empty(),
            "rejecting all hunks should yield content identical to base"
        );
    }

    // ── 6. test_apply_hunks_partial_accept ──

    #[tokio::test]
    async fn test_apply_hunks_partial_accept() {
        let tmp = tempfile::tempdir().expect("tmpdir");
        let store = GixArtifactStore::open(tmp.path()).expect("open");
        // Two change regions far enough apart to produce two hunks.
        let old = b"a\nb\nc\nd\ne\nf\ng\nh\ni\nj\nk\nl\nm\nn\no\np\n";
        let new = b"A\nb\nc\nd\ne\nf\ng\nh\ni\nj\nk\nl\nm\nn\no\nP\n";
        let v1 = store.commit_artifact("art", old, "v1").await.expect("v1");
        let v2 = store.commit_artifact("art", new, "v2").await.expect("v2");
        let plan = store.diff("art", v1, v2).await.expect("diff");
        if plan.hunks.len() < 2 {
            return; // Diff engine merged into one hunk — skip.
        }
        let v_result = apply_hunks(&store, "art", plan, vec![0])
            .await
            .expect("apply_hunks partial");
        let d1 = store.diff("art", v1, v_result).await.expect("d1");
        let d2 = store.diff("art", v2, v_result).await.expect("d2");
        assert!(!d1.hunks.is_empty(), "partial result must differ from base");
        assert!(
            !d2.hunks.is_empty(),
            "partial result must differ from target"
        );
    }

    // ── 7. test_apply_hunks_no_changes ──

    #[tokio::test]
    async fn test_apply_hunks_no_changes() {
        let tmp = tempfile::tempdir().expect("tmpdir");
        let store = GixArtifactStore::open(tmp.path()).expect("open");
        let content = b"same\ncontent\n";
        let v1 = store
            .commit_artifact("art", content, "v1")
            .await
            .expect("v1");
        let v2 = store
            .commit_artifact("art", content, "v2-same")
            .await
            .expect("v2");
        let plan = compute_diff(content, content, v1, v2);
        assert!(plan.hunks.is_empty());
        let v_result = apply_hunks(&store, "art", plan, vec![])
            .await
            .expect("apply_hunks no changes");
        assert_ne!(v_result.oid, [0u8; 20]);
    }
}
