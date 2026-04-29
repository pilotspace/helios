//! Branch management for the artifact repository.
//!
//! Provides create, list, and delete operations on branches (refs under
//! `refs/heads/`) inside the `.helios/artifacts/.git/` repository.
//!
//! # Design notes
//!
//! - All operations target the **artifact repo** (`.helios/artifacts/.git/`),
//!   never the user's project repo.
//! - Branch creation requires a non-empty HEAD so the new branch has a target
//!   commit. Call [`crate::ArtifactStore::commit_artifact`] at least once
//!   before creating a branch.
//! - All gix operations run inside [`tokio::task::spawn_blocking`] to avoid
//!   blocking the async runtime.

use gix::refs::Target;
use gix::refs::transaction::{Change, LogChange, PreviousValue, RefEdit, RefLog};
use std::sync::Arc;
use tokio::sync::Mutex;

use crate::error::VcsError;

/// Create a new branch in the artifact repository at the current HEAD commit.
///
/// # Parameters
/// - `repo_handle`: thread-safe handle to the artifact gix repository.
/// - `write_lock`: shared write-serialisation mutex (same one used by commits).
/// - `branch_name`: short name without `refs/heads/` prefix (e.g. `"feature/x"`).
///
/// # Errors
///
/// - [`VcsError::GitError`] if the repo HEAD is unborn (no commits yet).
/// - [`VcsError::GitError`] if gix reference mutation fails.
pub async fn create_branch(
    repo_handle: gix::ThreadSafeRepository,
    write_lock: Arc<Mutex<()>>,
    branch_name: String,
) -> Result<(), VcsError> {
    tokio::task::spawn_blocking(move || {
        let _guard = write_lock.blocking_lock();
        create_branch_sync(&repo_handle, &branch_name)
    })
    .await
    .map_err(|e| VcsError::GitError(format!("spawn_blocking join: {e}")))??;
    Ok(())
}

/// Delete a branch from the artifact repository.
///
/// # Errors
///
/// - [`VcsError::NotFound`] if the branch does not exist.
/// - [`VcsError::GitError`] if gix reference mutation fails.
pub async fn delete_branch(
    repo_handle: gix::ThreadSafeRepository,
    write_lock: Arc<Mutex<()>>,
    branch_name: String,
) -> Result<(), VcsError> {
    tokio::task::spawn_blocking(move || {
        let _guard = write_lock.blocking_lock();
        delete_branch_sync(&repo_handle, &branch_name)
    })
    .await
    .map_err(|e| VcsError::GitError(format!("spawn_blocking join: {e}")))??;
    Ok(())
}

/// List all branch names in the artifact repository (sorted alphabetically).
///
/// Returns short names without the `refs/heads/` prefix.
///
/// # Errors
///
/// Returns [`VcsError::GitError`] if gix reference iteration fails.
pub async fn list_branches(
    repo_handle: gix::ThreadSafeRepository,
) -> Result<Vec<String>, VcsError> {
    tokio::task::spawn_blocking(move || list_branches_sync(&repo_handle))
        .await
        .map_err(|e| VcsError::GitError(format!("spawn_blocking join: {e}")))?
}

// ---------------------------------------------------------------------------
// Synchronous helpers (run inside spawn_blocking)
// ---------------------------------------------------------------------------

fn create_branch_sync(
    repo_handle: &gix::ThreadSafeRepository,
    branch_name: &str,
) -> Result<(), VcsError> {
    let repo = repo_handle.to_thread_local();

    // Require a non-empty HEAD so the branch has a valid target.
    let head_id = repo
        .head()
        .map_err(|e| VcsError::GitError(format!("read HEAD: {e}")))?
        .into_peeled_id()
        .map_err(|e| {
            VcsError::GitError(format!(
                "HEAD is unborn — commit at least one artifact before creating a branch: {e}"
            ))
        })?
        .detach();

    let full_name = format!("refs/heads/{branch_name}");

    // Explicitly reject duplicate: gix MustNotExist allows same-target
    // idempotent updates, so we enforce uniqueness ourselves.
    if repo
        .try_find_reference(full_name.as_str())
        .map_err(|e| VcsError::GitError(format!("check ref existence {full_name}: {e}")))?
        .is_some()
    {
        return Err(VcsError::GitError(format!(
            "branch '{branch_name}' already exists"
        )));
    }

    let edit = RefEdit {
        change: Change::Update {
            log: LogChange {
                mode: RefLog::AndReference,
                force_create_reflog: false,
                message: format!("branch: created {branch_name}").into(),
            },
            expected: PreviousValue::MustNotExist,
            new: Target::Object(head_id),
        },
        name: full_name
            .clone()
            .try_into()
            .map_err(|e| VcsError::GitError(format!("invalid ref name {full_name}: {e}")))?,
        deref: false,
    };

    repo.edit_reference(edit)
        .map_err(|e| VcsError::GitError(format!("create branch {branch_name}: {e}")))?;

    Ok(())
}

fn delete_branch_sync(
    repo_handle: &gix::ThreadSafeRepository,
    branch_name: &str,
) -> Result<(), VcsError> {
    let repo = repo_handle.to_thread_local();

    let full_name = format!("refs/heads/{branch_name}");

    // Verify the branch exists first.
    let existing = repo
        .try_find_reference(full_name.as_str())
        .map_err(|e| VcsError::GitError(format!("find reference {full_name}: {e}")))?
        .ok_or_else(|| VcsError::NotFound(format!("branch {branch_name} not found")))?;

    let current_target = existing.inner.target.clone();

    let edit = RefEdit {
        change: Change::Delete {
            log: RefLog::AndReference,
            expected: PreviousValue::MustExistAndMatch(current_target),
        },
        name: full_name
            .clone()
            .try_into()
            .map_err(|e| VcsError::GitError(format!("invalid ref name {full_name}: {e}")))?,
        deref: false,
    };

    repo.edit_reference(edit)
        .map_err(|e| VcsError::GitError(format!("delete branch {branch_name}: {e}")))?;

    Ok(())
}

fn list_branches_sync(repo_handle: &gix::ThreadSafeRepository) -> Result<Vec<String>, VcsError> {
    let repo = repo_handle.to_thread_local();

    let refs = repo
        .references()
        .map_err(|e| VcsError::GitError(format!("references(): {e}")))?;

    let branches = refs
        .local_branches()
        .map_err(|e| VcsError::GitError(format!("local_branches(): {e}")))?;

    let mut names = Vec::new();
    for r in branches {
        let r = r.map_err(|e| VcsError::GitError(format!("iterate branch: {e}")))?;
        // Strip the "refs/heads/" prefix.
        let full = r.name().as_bstr().to_string();
        let short = full.strip_prefix("refs/heads/").unwrap_or(&full).to_owned();
        names.push(short);
    }
    names.sort();
    Ok(names)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use tempfile::TempDir;
    use tokio::sync::Mutex;

    use crate::gix_store::GixArtifactStore;
    use crate::store::ArtifactStore;

    use super::*;

    struct BranchHarness {
        _tmp: TempDir,
        repo_handle: gix::ThreadSafeRepository,
        write_lock: Arc<Mutex<()>>,
    }

    impl BranchHarness {
        async fn new() -> Self {
            let tmp = tempfile::tempdir().expect("tmpdir");
            let store = GixArtifactStore::open(tmp.path()).expect("open store");
            // Seed with one commit so HEAD is born.
            store
                .commit_artifact("seed", b"init", "initial commit")
                .await
                .expect("seed commit");
            let repo_handle = store.repo_handle().clone();
            let write_lock = store.write_lock().clone();
            Self {
                _tmp: tmp,
                repo_handle,
                write_lock,
            }
        }
    }

    // ── 1. test_list_branches_empty ──

    #[tokio::test]
    async fn test_list_branches_empty() {
        let h = BranchHarness::new().await;
        let branches = list_branches(h.repo_handle.clone())
            .await
            .expect("list_branches");
        // A fresh repo typically has no `refs/heads/*` until after the first commit
        // moves HEAD to a named ref. In our init, HEAD is symbolic → main/master
        // may or may not exist depending on the default-branch config.
        // We just check it doesn't error.
        let _ = branches; // type-check only
    }

    // ── 2. test_create_branch_then_list ──

    #[tokio::test]
    async fn test_create_branch_then_list() {
        let h = BranchHarness::new().await;
        create_branch(
            h.repo_handle.clone(),
            h.write_lock.clone(),
            "feat/alpha".to_owned(),
        )
        .await
        .expect("create_branch");
        let branches = list_branches(h.repo_handle.clone())
            .await
            .expect("list_branches");
        assert!(
            branches.iter().any(|b| b == "feat/alpha"),
            "expected feat/alpha in {branches:?}"
        );
    }

    // ── 3. test_create_duplicate_branch_errors ──

    #[tokio::test]
    async fn test_create_duplicate_branch_errors() {
        let h = BranchHarness::new().await;
        create_branch(
            h.repo_handle.clone(),
            h.write_lock.clone(),
            "dup".to_owned(),
        )
        .await
        .expect("first create ok");
        let result = create_branch(
            h.repo_handle.clone(),
            h.write_lock.clone(),
            "dup".to_owned(),
        )
        .await;
        assert!(result.is_err(), "duplicate branch creation must fail");
    }

    // ── 4. test_delete_branch ──

    #[tokio::test]
    async fn test_delete_branch() {
        let h = BranchHarness::new().await;
        create_branch(
            h.repo_handle.clone(),
            h.write_lock.clone(),
            "to-delete".to_owned(),
        )
        .await
        .expect("create");
        delete_branch(
            h.repo_handle.clone(),
            h.write_lock.clone(),
            "to-delete".to_owned(),
        )
        .await
        .expect("delete");
        let branches = list_branches(h.repo_handle.clone()).await.expect("list");
        assert!(
            !branches.iter().any(|b| b == "to-delete"),
            "branch should be gone"
        );
    }

    // ── 5. test_delete_nonexistent_branch_errors ──

    #[tokio::test]
    async fn test_delete_nonexistent_branch_errors() {
        let h = BranchHarness::new().await;
        let result = delete_branch(
            h.repo_handle.clone(),
            h.write_lock.clone(),
            "ghost".to_owned(),
        )
        .await;
        assert!(
            matches!(result, Err(VcsError::NotFound(_))),
            "expected NotFound, got {result:?}"
        );
    }
}
