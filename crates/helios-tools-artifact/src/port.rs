//! `ArtifactPort` trait — the storage contract for artifact CRUD.
//!
//! Designed as a Lunaris-shaped interface: all operations are async, all
//! mutations are append-only (MVCC). The in-memory implementation lives in
//! [`crate::store::InMemoryArtifactStore`]; the Lunaris backend will drop in
//! at Phase 9 without changing any consumer code.

use async_trait::async_trait;
use helios_core::error::HeliosResult;
use helios_core::id::HlcStamp;

use crate::types::{
    Artifact, ArtifactId, ArtifactKind, ArtifactSummary, ArtifactVersion, CreatedBy, SessionId,
    VersionId,
};

/// Async MVCC storage contract for artifacts.
///
/// All implementations must be `Send + Sync + 'static` for use in
/// `Arc<dyn ArtifactPort>` across concurrent sessions.
///
/// # MVCC invariant
///
/// Versions are append-only. No version is ever mutated or deleted.
#[async_trait]
pub trait ArtifactPort: Send + Sync + 'static {
    /// Create a new artifact with an initial version.
    ///
    /// Returns the newly minted `(ArtifactId, VersionId)`. The initial
    /// version has `version_number = 1`.
    async fn create(
        &self,
        session_id: SessionId,
        kind: ArtifactKind,
        title: String,
        content: String,
    ) -> HeliosResult<(ArtifactId, VersionId)>;

    /// Append a new version to an existing artifact.
    ///
    /// Returns `(VersionId, version_number)` for the newly created version.
    ///
    /// # Errors
    ///
    /// Returns an error if the artifact does not exist.
    async fn update(
        &self,
        artifact_id: ArtifactId,
        content: String,
        description: Option<String>,
    ) -> HeliosResult<(VersionId, u32)>;

    /// Get a single version of an artifact.
    ///
    /// If `at` is `None`, returns the latest version. If `at` is
    /// `Some(hlc)`, returns the latest version created at or before that
    /// timestamp.
    ///
    /// # Errors
    ///
    /// Returns an error if the artifact does not exist, or if no version
    /// satisfies the timestamp constraint.
    async fn get(
        &self,
        artifact_id: ArtifactId,
        at: Option<HlcStamp>,
    ) -> HeliosResult<ArtifactVersion>;

    /// Get the full artifact including all versions.
    ///
    /// # Errors
    ///
    /// Returns an error if the artifact does not exist.
    async fn get_full(&self, artifact_id: ArtifactId) -> HeliosResult<Artifact>;

    /// List artifact summaries for a session.
    ///
    /// Results are sorted by `created_at` descending. If `limit` is `Some(n)`,
    /// at most `n` summaries are returned.
    async fn list(
        &self,
        session_id: SessionId,
        limit: Option<u32>,
    ) -> HeliosResult<Vec<ArtifactSummary>>;

    /// Get the content of a specific version by its `VersionId`.
    ///
    /// # Errors
    ///
    /// Returns an error if the artifact or version does not exist.
    async fn get_version_content(
        &self,
        artifact_id: ArtifactId,
        version_id: VersionId,
    ) -> HeliosResult<String>;

    /// List all artifact summaries across all sessions, optionally filtered
    /// by a title-substring query.
    ///
    /// This is the v1 cross-session listing method. The `query` parameter
    /// performs a case-insensitive title substring match. When `query` is
    /// `None`, all artifacts are returned.
    ///
    /// Results are sorted by `created_at` descending. If `limit` is `Some(n)`,
    /// at most `n` summaries are returned.
    ///
    /// The default implementation returns an empty vec (backward compatible
    /// with existing `ArtifactPort` implementors that only support
    /// session-scoped listing).
    async fn list_all(
        &self,
        query: Option<&str>,
        limit: Option<u32>,
    ) -> HeliosResult<Vec<ArtifactSummary>> {
        // Default: no cross-session support.
        // Overridden by InMemoryArtifactStore.
        let _ = (query, limit);
        Ok(Vec::new())
    }

    /// Append a new version with an explicit `created_by` author tag.
    ///
    /// This extends [`update`](Self::update) to support user-authored
    /// versions (ART-06). The default implementation ignores `created_by`
    /// and delegates to [`update`](Self::update) for backward compatibility.
    ///
    /// # Errors
    ///
    /// Returns an error if the artifact does not exist.
    async fn update_with_author(
        &self,
        artifact_id: ArtifactId,
        content: String,
        description: Option<String>,
        _created_by: CreatedBy,
    ) -> HeliosResult<(VersionId, u32)> {
        self.update(artifact_id, content, description).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// Compile-time proof that `ArtifactPort` is object-safe.
    #[test]
    fn test_artifact_port_is_object_safe() {
        // If this compiles, the trait is object-safe.
        fn _assert_object_safe(_: Arc<dyn ArtifactPort>) {}
    }
}
