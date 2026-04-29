//! The [`ArtifactStore`] trait — byte-level artifact versioning contract.
//!
//! Implementations are `Send + Sync + 'static` for use behind `Arc`.
//! All methods are async to accommodate `spawn_blocking` wrappers around
//! synchronous git operations.

use async_trait::async_trait;
use helios_core::error::HeliosResult;

use crate::types::{DiffPlan, VersionRef};

/// Byte-level artifact versioning contract.
///
/// Implementations are `Send + Sync + 'static` for use behind `Arc`.
/// All methods are async to accommodate `spawn_blocking` wrappers around
/// synchronous git operations.
///
/// # Object Safety
///
/// This trait is object-safe — `Box<dyn ArtifactStore>` and
/// `Arc<dyn ArtifactStore>` are valid. This is required for the provider
/// registry pattern where the concrete backend is selected at runtime.
#[async_trait]
pub trait ArtifactStore: Send + Sync + 'static {
    /// Commit a new version of an artifact.
    ///
    /// `artifact_id` scopes the commit to a path within the repo.
    /// `content` is the raw bytes of the artifact.
    /// Returns a [`VersionRef`] (gitoxide commit oid) for the new version.
    async fn commit_artifact(
        &self,
        artifact_id: &str,
        content: &[u8],
        message: &str,
    ) -> HeliosResult<VersionRef>;

    /// List all versions of an artifact, ordered newest-first.
    async fn list_versions(&self, artifact_id: &str) -> HeliosResult<Vec<VersionRef>>;

    /// Compute a line-level diff between two versions of an artifact.
    async fn diff(
        &self,
        artifact_id: &str,
        from: VersionRef,
        to: VersionRef,
    ) -> HeliosResult<DiffPlan>;
}
