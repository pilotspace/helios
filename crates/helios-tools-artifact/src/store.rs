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
        session_id: SessionId,
        kind: ArtifactKind,
        title: String,
        content: String,
    ) -> HeliosResult<(ArtifactId, VersionId)> {
        let artifact_id = ArtifactId::new();
        let version_id = VersionId::new();
        let now = self.next_hlc();

        let version = ArtifactVersion {
            version_id,
            version_number: 1,
            content,
            kind,
            title: title.clone(),
            created_by: CreatedBy::Agent,
            created_at: now,
            description: None,
        };

        let artifact = Artifact {
            id: artifact_id,
            session_id,
            kind,
            title,
            versions: vec![version],
            created_at: now,
        };

        let mut map = self.artifacts.write().await;
        map.insert(artifact_id, artifact);

        Ok((artifact_id, version_id))
    }

    async fn update(
        &self,
        artifact_id: ArtifactId,
        content: String,
        description: Option<String>,
    ) -> HeliosResult<(VersionId, u32)> {
        let mut map = self.artifacts.write().await;
        let artifact = map.get_mut(&artifact_id).ok_or_else(|| {
            helios_core::error::HeliosError::Tool(ToolError::MemoryError(format!(
                "artifact {artifact_id} not found"
            )))
        })?;

        let version_number = artifact.versions.last().map_or(1, |v| v.version_number + 1);
        let version_id = VersionId::new();
        let now = self.next_hlc();

        let version = ArtifactVersion {
            version_id,
            version_number,
            content,
            kind: artifact.kind,
            title: artifact.title.clone(),
            created_by: CreatedBy::Agent,
            created_at: now,
            description,
        };

        artifact.versions.push(version);

        Ok((version_id, version_number))
    }

    async fn get(
        &self,
        artifact_id: ArtifactId,
        at: Option<HlcStamp>,
    ) -> HeliosResult<ArtifactVersion> {
        let map = self.artifacts.read().await;
        let artifact = map.get(&artifact_id).ok_or_else(|| {
            helios_core::error::HeliosError::Tool(ToolError::MemoryError(format!(
                "artifact {artifact_id} not found"
            )))
        })?;

        match at {
            None => {
                // Return the latest version.
                artifact.versions.last().cloned().ok_or_else(|| {
                    helios_core::error::HeliosError::Tool(ToolError::MemoryError(format!(
                        "artifact {artifact_id} has no versions"
                    )))
                })
            },
            Some(hlc) => {
                // Find the latest version created at or before `hlc`.
                artifact
                    .versions
                    .iter()
                    .rev()
                    .find(|v| v.created_at <= hlc)
                    .cloned()
                    .ok_or_else(|| {
                        helios_core::error::HeliosError::Tool(ToolError::MemoryError(format!(
                            "no version of artifact {artifact_id} found at or before {hlc}"
                        )))
                    })
            },
        }
    }

    async fn get_full(&self, artifact_id: ArtifactId) -> HeliosResult<Artifact> {
        let map = self.artifacts.read().await;
        map.get(&artifact_id).cloned().ok_or_else(|| {
            helios_core::error::HeliosError::Tool(ToolError::MemoryError(format!(
                "artifact {artifact_id} not found"
            )))
        })
    }

    async fn list(
        &self,
        session_id: SessionId,
        limit: Option<u32>,
    ) -> HeliosResult<Vec<ArtifactSummary>> {
        let map = self.artifacts.read().await;
        let mut summaries: Vec<ArtifactSummary> = map
            .values()
            .filter(|a| a.session_id == session_id)
            .filter_map(|a| {
                let latest = a.versions.last()?;
                Some(ArtifactSummary {
                    id: a.id,
                    title: a.title.clone(),
                    kind: a.kind,
                    #[allow(clippy::cast_possible_truncation)]
                    version_count: a.versions.len() as u32, // Safe: artifacts will never have 2^32 versions
                    latest_version_id: latest.version_id,
                    created_at: a.created_at,
                    updated_at: latest.created_at,
                })
            })
            .collect();

        // Sort by created_at descending.
        summaries.sort_by(|a, b| b.created_at.cmp(&a.created_at));

        if let Some(n) = limit {
            summaries.truncate(n as usize);
        }

        Ok(summaries)
    }

    async fn get_version_content(
        &self,
        artifact_id: ArtifactId,
        version_id: VersionId,
    ) -> HeliosResult<String> {
        let map = self.artifacts.read().await;
        let artifact = map.get(&artifact_id).ok_or_else(|| {
            helios_core::error::HeliosError::Tool(ToolError::MemoryError(format!(
                "artifact {artifact_id} not found"
            )))
        })?;

        artifact
            .versions
            .iter()
            .find(|v| v.version_id == version_id)
            .map(|v| v.content.clone())
            .ok_or_else(|| {
                helios_core::error::HeliosError::Tool(ToolError::MemoryError(format!(
                    "version {version_id} not found in artifact {artifact_id}"
                )))
            })
    }

    async fn list_all(
        &self,
        query: Option<&str>,
        limit: Option<u32>,
    ) -> HeliosResult<Vec<ArtifactSummary>> {
        let map = self.artifacts.read().await;
        let mut summaries: Vec<ArtifactSummary> = map
            .values()
            .filter(|a| {
                // V1: case-insensitive title substring filter.
                // Full RRF-hybrid recall from Lunaris is a later-phase upgrade.
                match query {
                    Some(q) if !q.is_empty() => a.title.to_lowercase().contains(&q.to_lowercase()),
                    _ => true,
                }
            })
            .filter_map(|a| {
                let latest = a.versions.last()?;
                Some(ArtifactSummary {
                    id: a.id,
                    title: a.title.clone(),
                    kind: a.kind,
                    #[allow(clippy::cast_possible_truncation)]
                    version_count: a.versions.len() as u32,
                    latest_version_id: latest.version_id,
                    created_at: a.created_at,
                    updated_at: latest.created_at,
                })
            })
            .collect();

        // Sort by created_at descending (most recent first).
        summaries.sort_by(|a, b| b.created_at.cmp(&a.created_at));

        if let Some(n) = limit {
            summaries.truncate(n as usize);
        }

        Ok(summaries)
    }

    async fn update_with_author(
        &self,
        artifact_id: ArtifactId,
        content: String,
        description: Option<String>,
        created_by: CreatedBy,
    ) -> HeliosResult<(VersionId, u32)> {
        let mut map = self.artifacts.write().await;
        let artifact = map.get_mut(&artifact_id).ok_or_else(|| {
            helios_core::error::HeliosError::Tool(ToolError::MemoryError(format!(
                "artifact {artifact_id} not found"
            )))
        })?;

        let version_number = artifact.versions.last().map_or(1, |v| v.version_number + 1);
        let version_id = VersionId::new();
        let now = self.next_hlc();

        let version = ArtifactVersion {
            version_id,
            version_number,
            content,
            kind: artifact.kind,
            title: artifact.title.clone(),
            created_by,
            created_at: now,
            description,
        };

        artifact.versions.push(version);

        Ok((version_id, version_number))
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
            .create(
                session,
                ArtifactKind::Code,
                "test".into(),
                "fn main() {}".into(),
            )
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
        store
            .update(art_id, "# v2".into(), None)
            .await
            .expect("update");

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

        // Capture v1's exact HLC stamp
        let v1 = store.get(art_id, None).await.expect("get v1");
        let v1_hlc = v1.created_at;

        store
            .update(art_id, "v2".into(), None)
            .await
            .expect("update");

        // Query at v1's exact HLC should return v1 (created_at <= hlc)
        let result = store
            .get(art_id, Some(v1_hlc))
            .await
            .expect("get at v1 hlc");
        assert_eq!(result.content, "v1");
        assert_eq!(result.version_number, 1);

        // Query at latest should return v2
        let latest = store.get(art_id, None).await.expect("get latest");
        assert_eq!(latest.content, "v2");
        assert_eq!(latest.version_number, 2);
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
                .create(
                    session,
                    ArtifactKind::Code,
                    format!("art-{i}"),
                    format!("content-{i}"),
                )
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
            .create(
                session,
                ArtifactKind::Code,
                "test".into(),
                "version-1".into(),
            )
            .await
            .expect("create");
        let (v2_id, _) = store
            .update(art_id, "version-2".into(), None)
            .await
            .expect("update");

        let c1 = store
            .get_version_content(art_id, v1_id)
            .await
            .expect("v1 content");
        assert_eq!(c1, "version-1");

        let c2 = store
            .get_version_content(art_id, v2_id)
            .await
            .expect("v2 content");
        assert_eq!(c2, "version-2");
    }

    #[tokio::test]
    async fn test_list_all_returns_across_sessions() {
        let store = InMemoryArtifactStore::new();
        let session_a = SessionId::new();
        let session_b = SessionId::new();

        store
            .create(
                session_a,
                ArtifactKind::Code,
                "file_a.rs".into(),
                "a".into(),
            )
            .await
            .expect("create a");
        store
            .create(
                session_b,
                ArtifactKind::Markdown,
                "file_b.md".into(),
                "b".into(),
            )
            .await
            .expect("create b");

        // list_all with no query returns all
        let all = store.list_all(None, None).await.expect("list_all");
        assert_eq!(all.len(), 2, "should list artifacts across sessions");

        // list_all with query filters by title substring
        let filtered = store
            .list_all(Some("file_a"), None)
            .await
            .expect("list_all filtered");
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].title, "file_a.rs");
    }

    #[tokio::test]
    async fn test_list_all_case_insensitive_query() {
        let store = InMemoryArtifactStore::new();
        let session = SessionId::new();

        store
            .create(
                session,
                ArtifactKind::Code,
                "Dashboard.tsx".into(),
                "x".into(),
            )
            .await
            .expect("create");

        let results = store
            .list_all(Some("dashboard"), None)
            .await
            .expect("case-insensitive search");
        assert_eq!(results.len(), 1, "case-insensitive match should find it");
    }

    #[tokio::test]
    async fn test_list_all_with_limit() {
        let store = InMemoryArtifactStore::new();
        let session = SessionId::new();

        for i in 0..5 {
            store
                .create(
                    session,
                    ArtifactKind::Code,
                    format!("art-{i}"),
                    format!("content-{i}"),
                )
                .await
                .expect("create");
        }

        let limited = store
            .list_all(None, Some(3))
            .await
            .expect("list_all limited");
        assert_eq!(limited.len(), 3, "should respect limit");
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
