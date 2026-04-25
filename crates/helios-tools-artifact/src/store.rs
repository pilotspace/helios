//! `InMemoryArtifactStore` — in-memory MVCC artifact storage.
//!
//! Append-only version history backed by a `HashMap<ArtifactId, Artifact>`
//! protected by a `tokio::sync::RwLock`. Suitable for development and
//! testing; the Lunaris backend drops in at Phase 9 via the same
//! `ArtifactPort` trait.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};

use async_trait::async_trait;
use helios_core::error::{HeliosResult, ToolError};
use helios_core::id::HlcStamp;
use tokio::sync::RwLock;

use crate::port::ArtifactPort;
use crate::types::{
    Artifact, ArtifactId, ArtifactKind, ArtifactSummary, ArtifactVersion, CreatedBy, SessionId,
    VersionId,
};

/// In-memory MVCC artifact store.
///
/// All versions are append-only: once created, a version is never mutated
/// or deleted. Thread-safe via `tokio::sync::RwLock`.
///
/// Uses an internal HLC counter to guarantee monotonic timestamps even when
/// multiple operations occur within the same millisecond.
pub struct InMemoryArtifactStore {
    /// The artifact storage map.
    artifacts: RwLock<HashMap<ArtifactId, Artifact>>,
    /// Monotonic HLC counter for sub-millisecond ordering.
    hlc_counter: AtomicU32,
}

impl InMemoryArtifactStore {
    /// Create a new empty store.
    #[must_use]
    pub fn new() -> Self {
        Self {
            artifacts: RwLock::new(HashMap::new()),
            hlc_counter: AtomicU32::new(0),
        }
    }

    /// Generate a monotonic HLC stamp. If the wall clock hasn't advanced
    /// since the last call, the counter is bumped to preserve ordering.
    fn next_hlc(&self) -> HlcStamp {
        #[allow(clippy::cast_sign_loss)]
        let wall_ms = chrono::Utc::now().timestamp_millis() as u64;
        let counter = self.hlc_counter.fetch_add(1, Ordering::Relaxed);
        HlcStamp::from_parts(wall_ms, counter, 0)
    }
}

impl Default for InMemoryArtifactStore {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl ArtifactPort for InMemoryArtifactStore {
    async fn create(
        &self,
        _session_id: SessionId,
        _kind: ArtifactKind,
        _title: String,
        _content: String,
    ) -> HeliosResult<(ArtifactId, VersionId)> {
        todo!("create not yet implemented")
    }

    async fn update(
        &self,
        _artifact_id: ArtifactId,
        _content: String,
        _description: Option<String>,
    ) -> HeliosResult<(VersionId, u32)> {
        todo!("update not yet implemented")
    }

    async fn get(
        &self,
        _artifact_id: ArtifactId,
        _at: Option<HlcStamp>,
    ) -> HeliosResult<ArtifactVersion> {
        todo!("get not yet implemented")
    }

    async fn get_full(&self, _artifact_id: ArtifactId) -> HeliosResult<Artifact> {
        todo!("get_full not yet implemented")
    }

    async fn list(
        &self,
        _session_id: SessionId,
        _limit: Option<u32>,
    ) -> HeliosResult<Vec<ArtifactSummary>> {
        todo!("list not yet implemented")
    }

    async fn get_version_content(
        &self,
        _artifact_id: ArtifactId,
        _version_id: VersionId,
    ) -> HeliosResult<String> {
        todo!("get_version_content not yet implemented")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_create_returns_ids_and_version_one() {
        let store = InMemoryArtifactStore::new();
        let session = SessionId::new();
        let (art_id, ver_id) = store
            .create(session, ArtifactKind::Code, "test".into(), "fn main() {}".into())
            .await
            .expect("create should succeed");

        // IDs should have the right prefixes
        assert!(art_id.to_string().starts_with("art_"));
        assert!(ver_id.to_string().starts_with("ver_"));

        // Get the full artifact and verify version_number = 1
        let artifact = store.get_full(art_id).await.expect("get_full");
        assert_eq!(artifact.versions.len(), 1);
        assert_eq!(artifact.versions[0].version_number, 1);
        assert_eq!(artifact.versions[0].version_id, ver_id);
    }

    #[tokio::test]
    async fn test_update_increments_version_number() {
        let store = InMemoryArtifactStore::new();
        let session = SessionId::new();
        let (art_id, _v1) = store
            .create(session, ArtifactKind::Code, "test".into(), "v1".into())
            .await
            .expect("create");

        let (v2_id, v2_num) = store
            .update(art_id, "v2".into(), Some("updated".into()))
            .await
            .expect("update");
        assert_eq!(v2_num, 2);

        let (v3_id, v3_num) = store
            .update(art_id, "v3".into(), None)
            .await
            .expect("update 2");
        assert_eq!(v3_num, 3);
        assert_ne!(v2_id, v3_id);

        // Old version still accessible
        let artifact = store.get_full(art_id).await.expect("get_full");
        assert_eq!(artifact.versions.len(), 3);
        assert_eq!(artifact.versions[0].content, "v1");
        assert_eq!(artifact.versions[1].content, "v2");
        assert_eq!(artifact.versions[2].content, "v3");
    }

    #[tokio::test]
    async fn test_get_latest_returns_most_recent() {
        let store = InMemoryArtifactStore::new();
        let session = SessionId::new();
        let (art_id, _) = store
            .create(session, ArtifactKind::Markdown, "doc".into(), "# v1".into())
            .await
            .expect("create");
        store.update(art_id, "# v2".into(), None).await.expect("update");

        let latest = store.get(art_id, None).await.expect("get latest");
        assert_eq!(latest.content, "# v2");
        assert_eq!(latest.version_number, 2);
    }

    #[tokio::test]
    async fn test_get_at_hlc_returns_version_at_time() {
        let store = InMemoryArtifactStore::new();
        let session = SessionId::new();
        let (art_id, _) = store
            .create(session, ArtifactKind::Code, "test".into(), "v1".into())
            .await
            .expect("create");

        // Capture the HLC between v1 and v2
        let v1 = store.get(art_id, None).await.expect("get v1");
        let between_hlc = HlcStamp::from_parts(
            v1.created_at.wall_ms,
            v1.created_at.counter + 1_000_000,
            0,
        );

        store.update(art_id, "v2".into(), None).await.expect("update");

        // Query at the HLC between v1 and v2 should return v1
        let result = store.get(art_id, Some(between_hlc)).await.expect("get at hlc");
        assert_eq!(result.content, "v1");
        assert_eq!(result.version_number, 1);
    }

    #[tokio::test]
    async fn test_get_at_hlc_before_any_version_errors() {
        let store = InMemoryArtifactStore::new();
        let session = SessionId::new();
        let (art_id, _) = store
            .create(session, ArtifactKind::Code, "test".into(), "v1".into())
            .await
            .expect("create");

        // HLC at time zero — before any version
        let ancient = HlcStamp::ZERO;
        let err = store
            .get(art_id, Some(ancient))
            .await
            .expect_err("should fail for ancient HLC");
        // Should be a tool error indicating not found
        assert!(
            err.to_string().contains("not found") || err.to_string().contains("no version"),
            "unexpected error: {err}"
        );
    }

    #[tokio::test]
    async fn test_list_returns_summaries_bounded_by_limit() {
        let store = InMemoryArtifactStore::new();
        let session = SessionId::new();

        // Create 3 artifacts
        for i in 0..3 {
            store
                .create(session, ArtifactKind::Code, format!("art-{i}"), format!("content-{i}"))
                .await
                .expect("create");
        }

        // List with limit=2
        let summaries = store.list(session, Some(2)).await.expect("list");
        assert_eq!(summaries.len(), 2);

        // List without limit — all 3
        let all = store.list(session, None).await.expect("list all");
        assert_eq!(all.len(), 3);
    }

    #[tokio::test]
    async fn test_list_empty_session() {
        let store = InMemoryArtifactStore::new();
        let session = SessionId::new();
        let summaries = store.list(session, None).await.expect("list");
        assert!(summaries.is_empty());
    }

    #[tokio::test]
    async fn test_get_version_content_specific_version() {
        let store = InMemoryArtifactStore::new();
        let session = SessionId::new();
        let (art_id, v1_id) = store
            .create(session, ArtifactKind::Code, "test".into(), "version-1".into())
            .await
            .expect("create");
        let (v2_id, _) = store
            .update(art_id, "version-2".into(), None)
            .await
            .expect("update");

        let c1 = store.get_version_content(art_id, v1_id).await.expect("v1 content");
        assert_eq!(c1, "version-1");

        let c2 = store.get_version_content(art_id, v2_id).await.expect("v2 content");
        assert_eq!(c2, "version-2");
    }

    #[tokio::test]
    async fn test_update_nonexistent_errors() {
        let store = InMemoryArtifactStore::new();
        let fake_id = ArtifactId::new();
        let err = store
            .update(fake_id, "content".into(), None)
            .await
            .expect_err("should fail for nonexistent artifact");
        assert!(
            err.to_string().contains("not found"),
            "unexpected error: {err}"
        );
    }
}
