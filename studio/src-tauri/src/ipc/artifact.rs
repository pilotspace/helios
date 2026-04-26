//! Artifact IPC commands -- fetch, list, update, diff artifacts for frontend.
//!
//! This module provides:
//! - [`artifact_get`]: Fetch full artifact content by ID with ART-19 size limits
//! - [`artifact_list`]: List all artifact summaries for a session
//! - [`artifact_update`]: Save user edits as a new MVCC version (Phase 8, ART-06)
//! - [`artifact_versions`]: Retrieve version history for an artifact (ART-09)
//! - [`artifact_get_version`]: Fetch a specific version's content (ART-09)
//! - [`artifact_diff`]: Compute diff hunks between two versions (ART-10)
//!
//! # Design
//!
//! Commands extract `Arc<dyn ArtifactPort>` from `AppState` via
//! [`ArtifactManager::arc_port`] and immediately drop the `RwLock` guard.
//! This avoids holding a lock across `.await` points (clippy
//! `await_holding_lock = "deny"`).
//!
//! # Content size limits (ART-19)
//!
//! Before returning content to the frontend, `artifact_get` checks the
//! content byte size against per-kind limits. Oversized content is rejected
//! with an `Err(String)` to protect the IPC bridge from serialisation
//! pressure.

use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use specta::Type;

use helios_tools_artifact::{ArtifactKind, ArtifactPort, CreatedBy};

// ---------------------------------------------------------------------------
// Content size limits (ART-19)
// ---------------------------------------------------------------------------

/// Maximum content size in bytes for Markdown artifacts.
const LIMIT_MARKDOWN: usize = 200 * 1024; // 200 KB
/// Maximum content size in bytes for Code, JSON, SVG, Python, CSV, Mermaid.
const LIMIT_STANDARD: usize = 500 * 1024; // 500 KB
/// Maximum content size in bytes for HTML and React artifacts.
const LIMIT_RICH: usize = 1024 * 1024; // 1 MB

/// Return the ART-19 content size limit (in bytes) for a given artifact kind.
fn content_limit(kind: ArtifactKind) -> usize {
    match kind {
        ArtifactKind::Markdown => LIMIT_MARKDOWN,
        ArtifactKind::Code
        | ArtifactKind::Json
        | ArtifactKind::Svg
        | ArtifactKind::Python
        | ArtifactKind::Csv
        | ArtifactKind::Mermaid => LIMIT_STANDARD,
        ArtifactKind::Html | ArtifactKind::React => LIMIT_RICH,
    }
}

// ---------------------------------------------------------------------------
// Response types (Specta-compatible)
// ---------------------------------------------------------------------------

/// Full artifact content returned by [`artifact_get`].
#[derive(Debug, Clone, Serialize, Type)]
pub struct ArtifactResponse {
    /// Artifact identifier (prefixed string, e.g. `art_...`).
    pub artifact_id: String,
    /// Renderer kind name (e.g. `"code"`, `"markdown"`).
    pub kind: String,
    /// Human-readable title.
    pub title: String,
    /// Full content of the latest (or requested) version.
    pub content: String,
    /// Version identifier (prefixed string, e.g. `ver_...`).
    pub version_id: String,
    /// Monotonic version number (1, 2, 3, ...).
    pub version_number: u32,
    /// Who created this version (`"agent"` or `"user"`).
    pub created_by: String,
}

/// Lightweight artifact summary returned by [`artifact_list`].
#[derive(Debug, Clone, Serialize, Type)]
pub struct ArtifactSummaryResponse {
    /// Artifact identifier.
    pub artifact_id: String,
    /// Human-readable title.
    pub title: String,
    /// Renderer kind name.
    pub kind: String,
    /// Number of MVCC versions.
    pub version_count: u32,
    /// Most recent version identifier.
    pub latest_version_id: String,
    /// Unix ms timestamp of the most recent version (for "Last used" display).
    pub updated_at: u64,
}

/// Response from [`artifact_update`] after creating a new MVCC version.
#[derive(Debug, Clone, Serialize, Type)]
pub struct ArtifactUpdateResponse {
    /// Artifact identifier.
    pub artifact_id: String,
    /// Newly created version identifier.
    pub version_id: String,
    /// Monotonic version number of the new version.
    pub version_number: u32,
    /// Who created this version (`"agent"` or `"user"`).
    pub created_by: String,
}

/// Version metadata item returned by [`artifact_versions`].
#[derive(Debug, Clone, Serialize, Type)]
pub struct VersionInfoResponse {
    /// Version identifier (prefixed string, e.g. `ver_...`).
    pub version_id: String,
    /// Monotonic version number (1, 2, 3, ...).
    pub version_number: u32,
    /// Who created this version (`"agent"` or `"user"`).
    pub created_by: String,
    /// ISO-8601 timestamp of when this version was created.
    pub created_at: String,
    /// Optional description of the change.
    pub description: Option<String>,
}

/// A single diff hunk returned by [`artifact_diff`].
#[derive(Debug, Clone, Serialize, Type)]
pub struct DiffHunkResponse {
    /// The diff operation: `"insert"`, `"delete"`, or `"equal"`.
    pub op: String,
    /// Starting line in the old content (0-indexed).
    pub old_start: u32,
    /// Number of lines affected in old content.
    pub old_count: u32,
    /// Starting line in the new content (0-indexed).
    pub new_start: u32,
    /// Number of lines affected in new content.
    pub new_count: u32,
    /// The text content of this hunk.
    pub content: String,
}

/// Timeout for diff computation (T-08-03 DoS mitigation).
const DIFF_TIMEOUT: Duration = Duration::from_secs(5);

// ---------------------------------------------------------------------------
// Inner logic (testable without Tauri State)
// ---------------------------------------------------------------------------

/// Fetch a single artifact's latest version, enforcing ART-19 size limits.
///
/// # Errors
///
/// Returns `Err(String)` if:
/// - The `artifact_id` string cannot be parsed as an `ArtifactId`
/// - The artifact does not exist in the port
/// - The content exceeds the ART-19 size limit for its kind
async fn artifact_get_inner(
    port: Arc<dyn ArtifactPort>,
    artifact_id: String,
) -> Result<ArtifactResponse, String> {
    let parsed_id = artifact_id
        .parse::<helios_tools_artifact::ArtifactId>()
        .map_err(|e| format!("Invalid artifact ID: {e}"))?;

    let version = port
        .get(parsed_id, None)
        .await
        .map_err(|e| format!("Artifact not found: {e}"))?;

    // ART-19: enforce content size limit before serialising to frontend
    let limit = content_limit(version.kind);
    if version.content.len() > limit {
        return Err(format!(
            "Content exceeds size limit for {:?}: {} bytes > {} bytes",
            version.kind,
            version.content.len(),
            limit,
        ));
    }

    let created_by = match version.created_by {
        helios_tools_artifact::CreatedBy::Agent => "agent",
        helios_tools_artifact::CreatedBy::User => "user",
    };

    Ok(ArtifactResponse {
        artifact_id,
        kind: version.kind.renderer_name().to_string(),
        title: version.title,
        content: version.content,
        version_id: version.version_id.to_string(),
        version_number: version.version_number,
        created_by: created_by.to_string(),
    })
}

/// List artifact summaries, either session-scoped or cross-session.
///
/// # Parameters
///
/// - `session_id`: If `Some`, filters to artifacts in that session (existing
///   behavior).
/// - `project_id`: If `Some` (and `session_id` is `None`), lists all artifacts
///   across sessions. V1 does not filter by project --
///   `InMemoryArtifactStore` has no project concept. The parameter is accepted
///   for forward compatibility with Lunaris-backed storage.
/// - `query`: If `Some`, filters by case-insensitive title substring (v1
///   placeholder for MEM-S07; full RRF-hybrid recall from Lunaris is
///   deferred).
///
/// # Errors
///
/// Returns `Err(String)` if the `session_id` string cannot be parsed.
async fn artifact_list_inner(
    port: Arc<dyn ArtifactPort>,
    session_id: Option<String>,
    _project_id: Option<String>,
    query: Option<String>,
) -> Result<Vec<ArtifactSummaryResponse>, String> {
    let summaries = if let Some(sid) = session_id {
        // Session-scoped listing (existing behavior).
        let parsed_sid = sid
            .parse::<helios_tools_artifact::types::SessionId>()
            .map_err(|e| format!("Invalid session ID: {e}"))?;

        port.list(parsed_sid, None)
            .await
            .map_err(|e| format!("Failed to list artifacts: {e}"))?
    } else {
        // Cross-session listing via list_all (v1: title-substring filter).
        port.list_all(query.as_deref(), None)
            .await
            .map_err(|e| format!("Failed to list artifacts: {e}"))?
    };

    Ok(summaries
        .into_iter()
        .map(|s| ArtifactSummaryResponse {
            artifact_id: s.id.to_string(),
            title: s.title,
            kind: s.kind.renderer_name().to_string(),
            version_count: s.version_count,
            latest_version_id: s.latest_version_id.to_string(),
            updated_at: s.updated_at.wall_ms,
        })
        .collect())
}

/// Save user edits as a new MVCC version.
///
/// # T-08-02 spoofing defense
///
/// The `created_by` parameter is validated: only `"user"` is accepted from
/// the IPC bridge. Agent-authored updates go through the tool dispatch path,
/// never through IPC. This prevents a compromised frontend from spoofing
/// agent authorship.
///
/// # Errors
///
/// Returns `Err(String)` if:
/// - The `artifact_id` string cannot be parsed
/// - The artifact does not exist
/// - `created_by` is not `"user"`
async fn artifact_update_inner(
    port: Arc<dyn ArtifactPort>,
    artifact_id: String,
    content: String,
    created_by: String,
    description: Option<String>,
) -> Result<ArtifactUpdateResponse, String> {
    let parsed_id = artifact_id
        .parse::<helios_tools_artifact::ArtifactId>()
        .map_err(|e| format!("Invalid artifact ID: {e}"))?;

    // T-08-02: Only "user" is accepted from the IPC bridge.
    let author = match created_by.as_str() {
        "user" => CreatedBy::User,
        other => {
            return Err(format!(
                "Invalid created_by value '{other}': IPC updates must use created_by: \"user\""
            ));
        },
    };

    let (version_id, version_number) = port
        .update_with_author(parsed_id, content, description, author)
        .await
        .map_err(|e| format!("Artifact not found: {e}"))?;

    Ok(ArtifactUpdateResponse {
        artifact_id,
        version_id: version_id.to_string(),
        version_number,
        created_by: "user".to_string(),
    })
}

/// Retrieve full version history for an artifact.
///
/// # Errors
///
/// Returns `Err(String)` if the artifact does not exist.
async fn artifact_versions_inner(
    port: Arc<dyn ArtifactPort>,
    artifact_id: String,
) -> Result<Vec<VersionInfoResponse>, String> {
    let parsed_id = artifact_id
        .parse::<helios_tools_artifact::ArtifactId>()
        .map_err(|e| format!("Invalid artifact ID: {e}"))?;

    let artifact = port
        .get_full(parsed_id)
        .await
        .map_err(|e| format!("Artifact not found: {e}"))?;

    Ok(artifact
        .versions
        .into_iter()
        .map(|v| {
            let created_by = match v.created_by {
                CreatedBy::Agent => "agent",
                CreatedBy::User => "user",
            };
            // Convert HLC wall_ms to ISO-8601 for frontend display.
            #[allow(clippy::cast_possible_wrap)]
            let created_at = chrono::DateTime::from_timestamp_millis(v.created_at.wall_ms as i64)
                .map_or_else(
                    || v.created_at.to_string(),
                    |dt| dt.to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
                );
            VersionInfoResponse {
                version_id: v.version_id.to_string(),
                version_number: v.version_number,
                created_by: created_by.to_string(),
                created_at,
                description: v.description,
            }
        })
        .collect())
}

/// Fetch a specific version's content by version ID.
///
/// # Errors
///
/// Returns `Err(String)` if the artifact or version does not exist.
async fn artifact_get_version_inner(
    port: Arc<dyn ArtifactPort>,
    artifact_id: String,
    version_id: String,
) -> Result<ArtifactResponse, String> {
    let parsed_art_id = artifact_id
        .parse::<helios_tools_artifact::ArtifactId>()
        .map_err(|e| format!("Invalid artifact ID: {e}"))?;

    let parsed_ver_id = version_id
        .parse::<helios_tools_artifact::VersionId>()
        .map_err(|e| format!("Invalid version ID: {e}"))?;

    // Fetch full artifact to find the specific version's metadata + content.
    let artifact = port
        .get_full(parsed_art_id)
        .await
        .map_err(|e| format!("Artifact not found: {e}"))?;

    let version = artifact
        .versions
        .into_iter()
        .find(|v| v.version_id == parsed_ver_id)
        .ok_or_else(|| format!("Version {version_id} not found in artifact {artifact_id}"))?;

    let created_by = match version.created_by {
        CreatedBy::Agent => "agent",
        CreatedBy::User => "user",
    };

    Ok(ArtifactResponse {
        artifact_id,
        kind: version.kind.renderer_name().to_string(),
        title: version.title,
        content: version.content,
        version_id: version.version_id.to_string(),
        version_number: version.version_number,
        created_by: created_by.to_string(),
    })
}

/// Compute diff hunks between two versions of an artifact.
///
/// # T-08-03 DoS mitigation
///
/// Diff computation is bounded by a 5-second timeout. Content sizes are
/// already bounded by ART-19 limits (max 1 MB per version).
///
/// # Errors
///
/// Returns `Err(String)` if either version does not exist, or if the
/// diff computation exceeds the timeout.
async fn artifact_diff_inner(
    port: Arc<dyn ArtifactPort>,
    artifact_id: String,
    version_id_a: String,
    version_id_b: String,
) -> Result<Vec<DiffHunkResponse>, String> {
    let parsed_art_id = artifact_id
        .parse::<helios_tools_artifact::ArtifactId>()
        .map_err(|e| format!("Invalid artifact ID: {e}"))?;

    let parsed_ver_a = version_id_a
        .parse::<helios_tools_artifact::VersionId>()
        .map_err(|e| format!("Invalid version ID (a): {e}"))?;

    let parsed_ver_b = version_id_b
        .parse::<helios_tools_artifact::VersionId>()
        .map_err(|e| format!("Invalid version ID (b): {e}"))?;

    let content_a = port
        .get_version_content(parsed_art_id, parsed_ver_a)
        .await
        .map_err(|e| format!("Version A not found: {e}"))?;

    let content_b = port
        .get_version_content(parsed_art_id, parsed_ver_b)
        .await
        .map_err(|e| format!("Version B not found: {e}"))?;

    // T-08-03: bound diff computation with a timeout.
    let hunks = tokio::time::timeout(DIFF_TIMEOUT, async {
        tokio::task::spawn_blocking(move || {
            helios_tools_artifact::diff::diff_lines(&content_a, &content_b)
        })
        .await
    })
    .await
    .map_err(|_| "Diff computation timed out (5s limit)".to_string())?
    .map_err(|e| format!("Diff computation failed: {e}"))?;

    Ok(hunks
        .into_iter()
        .map(|h| {
            let op = match h.op {
                helios_tools_artifact::DiffOp::Insert => "insert",
                helios_tools_artifact::DiffOp::Delete => "delete",
                helios_tools_artifact::DiffOp::Equal => "equal",
            };
            DiffHunkResponse {
                op: op.to_string(),
                old_start: h.old_start,
                old_count: h.old_count,
                new_start: h.new_start,
                new_count: h.new_count,
                content: h.content,
            }
        })
        .collect())
}

// ---------------------------------------------------------------------------
// Tauri IPC commands
// ---------------------------------------------------------------------------

/// Fetch full artifact content by ID.
///
/// Parses the artifact ID, retrieves the latest version via [`ArtifactPort`],
/// enforces ART-19 content size limits, and returns an [`ArtifactResponse`].
///
/// # Errors
///
/// Returns `Err(String)` on invalid ID, missing artifact, or oversized content.
#[tauri::command]
#[specta::specta]
pub async fn artifact_get(
    artifact_id: String,
    state: tauri::State<'_, crate::app_state::AppState>,
) -> Result<ArtifactResponse, String> {
    let port = {
        let mgr = state.artifacts.read().await;
        mgr.arc_port()
    };
    artifact_get_inner(port, artifact_id).await
}

/// List artifact summaries, optionally cross-session.
///
/// When `session_id` is provided, returns session-scoped artifacts (existing
/// behavior). When `session_id` is `None` and `project_id` is provided,
/// returns all artifacts across sessions (v1: no real project scoping in
/// `InMemoryArtifactStore`). The `query` parameter filters by title substring
/// (v1 placeholder for MEM-S07 RRF-hybrid recall).
///
/// Returns summaries sorted by creation time (most recent first).
///
/// # Errors
///
/// Returns `Err(String)` on invalid session ID or storage error.
#[tauri::command]
#[specta::specta]
pub async fn artifact_list(
    session_id: Option<String>,
    project_id: Option<String>,
    query: Option<String>,
    state: tauri::State<'_, crate::app_state::AppState>,
) -> Result<Vec<ArtifactSummaryResponse>, String> {
    let port = {
        let mgr = state.artifacts.read().await;
        mgr.arc_port()
    };
    artifact_list_inner(port, session_id, project_id, query).await
}

/// Save user edits as a new MVCC version of an artifact.
///
/// Creates a new version with `created_by: "user"`. Agent-authored
/// updates go through the tool dispatch path, never through this IPC
/// command. See T-08-02 for spoofing defense rationale.
///
/// # Errors
///
/// Returns `Err(String)` on invalid ID, missing artifact, or invalid
/// `created_by` value.
#[tauri::command]
#[specta::specta]
pub async fn artifact_update(
    artifact_id: String,
    content: String,
    created_by: String,
    description: Option<String>,
    state: tauri::State<'_, crate::app_state::AppState>,
) -> Result<ArtifactUpdateResponse, String> {
    let port = {
        let mgr = state.artifacts.read().await;
        mgr.arc_port()
    };
    artifact_update_inner(port, artifact_id, content, created_by, description).await
}

/// Retrieve the version history for an artifact.
///
/// Returns all versions in creation order (oldest first), including
/// version number, author, timestamp, and optional description.
///
/// # Errors
///
/// Returns `Err(String)` on invalid ID or missing artifact.
#[tauri::command]
#[specta::specta]
pub async fn artifact_versions(
    artifact_id: String,
    state: tauri::State<'_, crate::app_state::AppState>,
) -> Result<Vec<VersionInfoResponse>, String> {
    let port = {
        let mgr = state.artifacts.read().await;
        mgr.arc_port()
    };
    artifact_versions_inner(port, artifact_id).await
}

/// Fetch a specific version's content by version ID.
///
/// Unlike [`artifact_get`] which returns the latest version, this command
/// retrieves any historical version by its `version_id`.
///
/// # Errors
///
/// Returns `Err(String)` on invalid IDs or if the version does not exist.
#[tauri::command]
#[specta::specta]
pub async fn artifact_get_version(
    artifact_id: String,
    version_id: String,
    state: tauri::State<'_, crate::app_state::AppState>,
) -> Result<ArtifactResponse, String> {
    let port = {
        let mgr = state.artifacts.read().await;
        mgr.arc_port()
    };
    artifact_get_version_inner(port, artifact_id, version_id).await
}

/// Compute structured diff hunks between two versions of an artifact.
///
/// Returns line-level diff hunks with insert/delete/equal operations,
/// suitable for rendering a side-by-side or unified diff view.
///
/// # Errors
///
/// Returns `Err(String)` on invalid IDs, missing versions, or diff timeout.
#[tauri::command]
#[specta::specta]
pub async fn artifact_diff(
    artifact_id: String,
    version_id_a: String,
    version_id_b: String,
    state: tauri::State<'_, crate::app_state::AppState>,
) -> Result<Vec<DiffHunkResponse>, String> {
    let port = {
        let mgr = state.artifacts.read().await;
        mgr.arc_port()
    };
    artifact_diff_inner(port, artifact_id, version_id_a, version_id_b).await
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use helios_tools_artifact::{ArtifactKind, InMemoryArtifactStore};

    /// Helper: create a store and return it as `Arc<dyn ArtifactPort>`.
    fn test_port() -> Arc<dyn ArtifactPort> {
        Arc::new(InMemoryArtifactStore::new())
    }

    #[tokio::test]
    async fn test_artifact_get_returns_content() {
        let port = test_port();
        let session_id = helios_tools_artifact::types::SessionId::new();
        let (art_id, _ver_id) = port
            .create(
                session_id,
                ArtifactKind::Code,
                "main.rs".into(),
                "fn main() {}".into(),
            )
            .await
            .expect("create should succeed");

        let resp = artifact_get_inner(port, art_id.to_string())
            .await
            .expect("artifact_get_inner should succeed");

        assert_eq!(resp.kind, "code");
        assert_eq!(resp.title, "main.rs");
        assert_eq!(resp.content, "fn main() {}");
        assert_eq!(resp.version_number, 1);
        assert_eq!(resp.created_by, "agent");
        assert!(resp.version_id.starts_with("ver_"));
    }

    #[tokio::test]
    async fn test_artifact_get_nonexistent_returns_error() {
        let port = test_port();
        let fake_id = helios_tools_artifact::ArtifactId::new();
        let result = artifact_get_inner(port, fake_id.to_string()).await;
        assert!(result.is_err(), "should fail for nonexistent artifact");
        assert!(
            result.unwrap_err().contains("not found"),
            "error should mention 'not found'"
        );
    }

    #[tokio::test]
    async fn test_artifact_get_malformed_id_returns_error() {
        let port = test_port();
        let result = artifact_get_inner(port, "not-a-valid-id".to_string()).await;
        assert!(result.is_err(), "should fail for malformed ID");
        assert!(
            result.unwrap_err().contains("Invalid artifact ID"),
            "error should mention invalid ID"
        );
    }

    #[tokio::test]
    async fn test_artifact_list_returns_summaries() {
        let port = test_port();
        let session_id = helios_tools_artifact::types::SessionId::new();

        port.create(
            session_id,
            ArtifactKind::Code,
            "file1.rs".into(),
            "code1".into(),
        )
        .await
        .expect("create 1");
        port.create(
            session_id,
            ArtifactKind::Markdown,
            "doc.md".into(),
            "# Hello".into(),
        )
        .await
        .expect("create 2");

        let summaries = artifact_list_inner(port, Some(session_id.to_string()), None, None)
            .await
            .expect("artifact_list_inner should succeed");

        assert_eq!(summaries.len(), 2, "should list 2 artifacts");
        let titles: Vec<&str> = summaries.iter().map(|s| s.title.as_str()).collect();
        assert!(titles.contains(&"file1.rs"), "should contain file1.rs");
        assert!(titles.contains(&"doc.md"), "should contain doc.md");
    }

    #[tokio::test]
    async fn test_artifact_list_empty_session() {
        let port = test_port();
        let session_id = helios_tools_artifact::types::SessionId::new();

        let summaries = artifact_list_inner(port, Some(session_id.to_string()), None, None)
            .await
            .expect("artifact_list_inner should succeed for empty session");

        assert!(summaries.is_empty(), "should return empty vec");
    }

    #[tokio::test]
    async fn test_content_size_limit_enforced() {
        let port = test_port();
        let session_id = helios_tools_artifact::types::SessionId::new();

        // Code kind has 500KB limit; create artifact with 501KB content
        let oversized = "x".repeat(500 * 1024 + 1);
        let (art_id, _) = port
            .create(session_id, ArtifactKind::Code, "big.rs".into(), oversized)
            .await
            .expect("create oversized artifact");

        let result = artifact_get_inner(port, art_id.to_string()).await;
        assert!(result.is_err(), "should reject oversized content");
        let err = result.unwrap_err();
        assert!(
            err.contains("exceeds size limit"),
            "error should mention size limit: {err}"
        );
    }

    #[tokio::test]
    async fn test_content_within_limit_succeeds() {
        let port = test_port();
        let session_id = helios_tools_artifact::types::SessionId::new();

        // Code kind has 500KB limit; create artifact with exactly 500KB content
        let content = "x".repeat(500 * 1024);
        let (art_id, _) = port
            .create(
                session_id,
                ArtifactKind::Code,
                "ok.rs".into(),
                content.clone(),
            )
            .await
            .expect("create artifact at limit");

        let resp = artifact_get_inner(port, art_id.to_string())
            .await
            .expect("should succeed at exactly the limit");
        assert_eq!(resp.content.len(), 500 * 1024);
    }

    #[test]
    fn test_content_limit_all_kinds() {
        assert_eq!(content_limit(ArtifactKind::Markdown), 200 * 1024);
        assert_eq!(content_limit(ArtifactKind::Code), 500 * 1024);
        assert_eq!(content_limit(ArtifactKind::Json), 500 * 1024);
        assert_eq!(content_limit(ArtifactKind::Svg), 500 * 1024);
        assert_eq!(content_limit(ArtifactKind::Python), 500 * 1024);
        assert_eq!(content_limit(ArtifactKind::Csv), 500 * 1024);
        assert_eq!(content_limit(ArtifactKind::Mermaid), 500 * 1024);
        assert_eq!(content_limit(ArtifactKind::Html), 1024 * 1024);
        assert_eq!(content_limit(ArtifactKind::React), 1024 * 1024);
    }

    #[tokio::test]
    async fn test_artifact_list_malformed_session_id_returns_error() {
        let port = test_port();
        let result = artifact_list_inner(port, Some("not-valid".to_string()), None, None).await;
        assert!(result.is_err(), "should fail for malformed session ID");
        assert!(
            result.unwrap_err().contains("Invalid session ID"),
            "error should mention invalid session ID"
        );
    }

    #[test]
    fn test_artifact_module_compiles() {
        // Compile-time check: all commands are annotated correctly.
    }

    // -----------------------------------------------------------------------
    // Phase 8 (Plan 08-01): artifact_update, artifact_versions,
    //   artifact_get_version, artifact_diff IPC commands
    // -----------------------------------------------------------------------

    #[tokio::test]
    async fn test_artifact_update_creates_new_version() {
        let port = test_port();
        let session_id = helios_tools_artifact::types::SessionId::new();
        let (art_id, _v1) = port
            .create(
                session_id,
                ArtifactKind::Code,
                "main.rs".into(),
                "fn main() {}".into(),
            )
            .await
            .expect("create should succeed");

        let resp = artifact_update_inner(
            port.clone(),
            art_id.to_string(),
            "fn main() { println!(\"hello\"); }".into(),
            "user".into(),
            Some("user edit".into()),
        )
        .await
        .expect("artifact_update_inner should succeed");

        assert!(
            resp.version_id.starts_with("ver_"),
            "version_id should start with ver_"
        );
        assert_eq!(resp.version_number, 2);
        assert_eq!(resp.created_by, "user");

        // Verify the latest content is updated
        let get_resp = artifact_get_inner(port, art_id.to_string())
            .await
            .expect("artifact_get_inner should succeed after update");
        assert_eq!(get_resp.content, "fn main() { println!(\"hello\"); }");
    }

    #[tokio::test]
    async fn test_artifact_update_nonexistent_returns_error() {
        let port = test_port();
        let fake_id = helios_tools_artifact::ArtifactId::new();
        let result = artifact_update_inner(
            port,
            fake_id.to_string(),
            "content".into(),
            "user".into(),
            None,
        )
        .await;
        assert!(result.is_err(), "should fail for nonexistent artifact");
        assert!(
            result.unwrap_err().contains("not found"),
            "error should mention 'not found'"
        );
    }

    #[tokio::test]
    async fn test_artifact_update_malformed_id_returns_error() {
        let port = test_port();
        let result =
            artifact_update_inner(port, "bad-id".into(), "content".into(), "user".into(), None)
                .await;
        assert!(result.is_err(), "should fail for malformed ID");
        assert!(
            result.unwrap_err().contains("Invalid artifact ID"),
            "error should mention invalid ID"
        );
    }

    #[tokio::test]
    async fn test_artifact_update_rejects_agent_claim() {
        // T-08-02 spoofing defense: IPC from frontend must NOT claim "agent"
        let port = test_port();
        let session_id = helios_tools_artifact::types::SessionId::new();
        let (art_id, _) = port
            .create(
                session_id,
                ArtifactKind::Code,
                "test.rs".into(),
                "v1".into(),
            )
            .await
            .expect("create");

        let result = artifact_update_inner(
            port,
            art_id.to_string(),
            "v2".into(),
            "agent".into(), // frontend should NOT be allowed to claim agent
            None,
        )
        .await;
        assert!(result.is_err(), "should reject 'agent' created_by from IPC");
        let err = result.unwrap_err();
        assert!(
            err.contains("created_by") || err.contains("Invalid"),
            "error should reference created_by: {err}"
        );
    }

    #[tokio::test]
    async fn test_artifact_versions_returns_history() {
        let port = test_port();
        let session_id = helios_tools_artifact::types::SessionId::new();
        let (art_id, _) = port
            .create(
                session_id,
                ArtifactKind::Code,
                "main.rs".into(),
                "v1".into(),
            )
            .await
            .expect("create");

        // Update twice -> 3 total versions
        port.update(art_id, "v2".into(), Some("second".into()))
            .await
            .expect("update 1");
        port.update(art_id, "v3".into(), Some("third".into()))
            .await
            .expect("update 2");

        let versions = artifact_versions_inner(port, art_id.to_string())
            .await
            .expect("artifact_versions_inner should succeed");

        assert_eq!(versions.len(), 3, "should have 3 versions");
        let nums: Vec<u32> = versions.iter().map(|v| v.version_number).collect();
        assert_eq!(nums, vec![1, 2, 3], "version numbers should be [1,2,3]");
        // Each version should have created_by and ISO-8601 created_at
        for v in &versions {
            assert!(!v.created_by.is_empty(), "created_by should be non-empty");
            assert!(!v.created_at.is_empty(), "created_at should be non-empty");
            // Verify ISO-8601 format (starts with a year like "2026-")
            assert!(
                v.created_at.contains('T') && v.created_at.contains('-'),
                "created_at should be ISO-8601 format, got: {}",
                v.created_at
            );
        }
    }

    #[tokio::test]
    async fn test_artifact_versions_nonexistent_returns_error() {
        let port = test_port();
        let fake_id = helios_tools_artifact::ArtifactId::new();
        let result = artifact_versions_inner(port, fake_id.to_string()).await;
        assert!(result.is_err(), "should fail for nonexistent artifact");
    }

    #[tokio::test]
    async fn test_artifact_get_version_returns_specific_content() {
        let port = test_port();
        let session_id = helios_tools_artifact::types::SessionId::new();
        let (art_id, v1_id) = port
            .create(
                session_id,
                ArtifactKind::Code,
                "main.rs".into(),
                "v1 content".into(),
            )
            .await
            .expect("create");

        port.update(art_id, "v2 content".into(), None)
            .await
            .expect("update");

        // Fetch v1's specific content
        let resp = artifact_get_version_inner(port, art_id.to_string(), v1_id.to_string())
            .await
            .expect("artifact_get_version_inner should succeed");

        assert_eq!(resp.content, "v1 content");
    }

    #[tokio::test]
    async fn test_artifact_get_version_wrong_version_returns_error() {
        let port = test_port();
        let session_id = helios_tools_artifact::types::SessionId::new();
        let (art_id, _) = port
            .create(
                session_id,
                ArtifactKind::Code,
                "test.rs".into(),
                "content".into(),
            )
            .await
            .expect("create");

        let fake_ver = helios_tools_artifact::VersionId::new();
        let result =
            artifact_get_version_inner(port, art_id.to_string(), fake_ver.to_string()).await;
        assert!(result.is_err(), "should fail for wrong version_id");
    }

    #[tokio::test]
    async fn test_artifact_diff_returns_hunks() {
        let port = test_port();
        let session_id = helios_tools_artifact::types::SessionId::new();
        let (art_id, v1_id) = port
            .create(
                session_id,
                ArtifactKind::Code,
                "file.rs".into(),
                "line1\nline2\n".into(),
            )
            .await
            .expect("create");

        let (v2_id, _) = port
            .update(art_id, "line1\nchanged\n".into(), None)
            .await
            .expect("update");

        let hunks = artifact_diff_inner(
            port,
            art_id.to_string(),
            v1_id.to_string(),
            v2_id.to_string(),
        )
        .await
        .expect("artifact_diff_inner should succeed");

        let has_delete = hunks
            .iter()
            .any(|h| h.op == "delete" && h.content.contains("line2"));
        let has_insert = hunks
            .iter()
            .any(|h| h.op == "insert" && h.content.contains("changed"));
        assert!(has_delete, "should have delete hunk for 'line2': {hunks:?}");
        assert!(
            has_insert,
            "should have insert hunk for 'changed': {hunks:?}"
        );
    }

    #[tokio::test]
    async fn test_artifact_diff_identical_returns_empty() {
        let port = test_port();
        let session_id = helios_tools_artifact::types::SessionId::new();
        let (art_id, v1_id) = port
            .create(
                session_id,
                ArtifactKind::Code,
                "same.rs".into(),
                "same\n".into(),
            )
            .await
            .expect("create");

        // Diff a version against itself
        let hunks = artifact_diff_inner(
            port,
            art_id.to_string(),
            v1_id.to_string(),
            v1_id.to_string(),
        )
        .await
        .expect("artifact_diff_inner should succeed");

        assert!(
            hunks.is_empty(),
            "identical content should produce empty diff: {hunks:?}"
        );
    }

    #[tokio::test]
    async fn test_artifact_diff_wrong_version_returns_error() {
        let port = test_port();
        let session_id = helios_tools_artifact::types::SessionId::new();
        let (art_id, v1_id) = port
            .create(
                session_id,
                ArtifactKind::Code,
                "file.rs".into(),
                "content".into(),
            )
            .await
            .expect("create");

        let fake_ver = helios_tools_artifact::VersionId::new();
        let result = artifact_diff_inner(
            port,
            art_id.to_string(),
            v1_id.to_string(),
            fake_ver.to_string(),
        )
        .await;
        assert!(result.is_err(), "should fail for nonexistent version");
    }

    // -----------------------------------------------------------------------
    // Phase 9 (Plan 09-09): cross-session artifact listing via list_all
    // -----------------------------------------------------------------------

    #[tokio::test]
    async fn test_artifact_list_cross_session_returns_all() {
        let port = test_port();
        let session_a = helios_tools_artifact::types::SessionId::new();
        let session_b = helios_tools_artifact::types::SessionId::new();

        port.create(
            session_a,
            ArtifactKind::Code,
            "file_a.rs".into(),
            "a".into(),
        )
        .await
        .expect("create a");
        port.create(
            session_b,
            ArtifactKind::Markdown,
            "doc_b.md".into(),
            "b".into(),
        )
        .await
        .expect("create b");

        // Cross-session: session_id=None, project_id=Some (v1: project_id ignored)
        let summaries = artifact_list_inner(port, None, Some("proj-1".into()), None)
            .await
            .expect("cross-session list should succeed");

        assert_eq!(
            summaries.len(),
            2,
            "should list artifacts from both sessions"
        );
        let titles: Vec<&str> = summaries.iter().map(|s| s.title.as_str()).collect();
        assert!(titles.contains(&"file_a.rs"));
        assert!(titles.contains(&"doc_b.md"));
    }

    #[tokio::test]
    async fn test_artifact_list_cross_session_with_query_filters() {
        let port = test_port();
        let session_a = helios_tools_artifact::types::SessionId::new();
        let session_b = helios_tools_artifact::types::SessionId::new();

        port.create(
            session_a,
            ArtifactKind::Code,
            "dashboard.rs".into(),
            "a".into(),
        )
        .await
        .expect("create dashboard");
        port.create(
            session_b,
            ArtifactKind::Markdown,
            "readme.md".into(),
            "b".into(),
        )
        .await
        .expect("create readme");
        port.create(
            session_b,
            ArtifactKind::Code,
            "Dashboard Component".into(),
            "c".into(),
        )
        .await
        .expect("create dashboard component");

        // Query "dashboard" should match 2 artifacts (case-insensitive)
        let summaries =
            artifact_list_inner(port, None, Some("proj-1".into()), Some("dashboard".into()))
                .await
                .expect("filtered list should succeed");

        assert_eq!(summaries.len(), 2, "should match both dashboard artifacts");
        for s in &summaries {
            assert!(
                s.title.to_lowercase().contains("dashboard"),
                "title should contain 'dashboard': {}",
                s.title
            );
        }
    }

    #[tokio::test]
    async fn test_artifact_list_cross_session_empty_query_returns_all() {
        let port = test_port();
        let session = helios_tools_artifact::types::SessionId::new();

        port.create(session, ArtifactKind::Code, "test.rs".into(), "x".into())
            .await
            .expect("create");

        // Empty query string returns all artifacts
        let summaries = artifact_list_inner(port, None, Some("proj-1".into()), Some(String::new()))
            .await
            .expect("empty query should succeed");

        assert_eq!(summaries.len(), 1);
    }

    #[tokio::test]
    async fn test_artifact_list_session_scoped_still_works() {
        // Backward compatibility: passing session_id still filters by session
        let port = test_port();
        let session_a = helios_tools_artifact::types::SessionId::new();
        let session_b = helios_tools_artifact::types::SessionId::new();

        port.create(session_a, ArtifactKind::Code, "in_a.rs".into(), "a".into())
            .await
            .expect("create in a");
        port.create(session_b, ArtifactKind::Code, "in_b.rs".into(), "b".into())
            .await
            .expect("create in b");

        let summaries = artifact_list_inner(port, Some(session_a.to_string()), None, None)
            .await
            .expect("session-scoped list should succeed");

        assert_eq!(summaries.len(), 1, "should only list session_a artifacts");
        assert_eq!(summaries[0].title, "in_a.rs");
    }
}
