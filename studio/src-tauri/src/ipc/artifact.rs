//! Artifact IPC commands -- fetch and list artifacts for frontend renderers.
//!
//! This module provides:
//! - [`artifact_get`]: Fetch full artifact content by ID with ART-19 size limits
//! - [`artifact_list`]: List all artifact summaries for a session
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

use serde::Serialize;
use specta::Type;

use helios_tools_artifact::{ArtifactKind, ArtifactPort};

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
}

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

/// List artifact summaries for a session.
///
/// # Errors
///
/// Returns `Err(String)` if the `session_id` string cannot be parsed.
async fn artifact_list_inner(
    port: Arc<dyn ArtifactPort>,
    session_id: String,
) -> Result<Vec<ArtifactSummaryResponse>, String> {
    let parsed_sid = session_id
        .parse::<helios_tools_artifact::types::SessionId>()
        .map_err(|e| format!("Invalid session ID: {e}"))?;

    let summaries = port
        .list(parsed_sid, None)
        .await
        .map_err(|e| format!("Failed to list artifacts: {e}"))?;

    Ok(summaries
        .into_iter()
        .map(|s| ArtifactSummaryResponse {
            artifact_id: s.id.to_string(),
            title: s.title,
            kind: s.kind.renderer_name().to_string(),
            version_count: s.version_count,
            latest_version_id: s.latest_version_id.to_string(),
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

/// List all artifact summaries for a session.
///
/// Returns summaries sorted by creation time (most recent first).
///
/// # Errors
///
/// Returns `Err(String)` on invalid session ID or storage error.
#[tauri::command]
#[specta::specta]
pub async fn artifact_list(
    session_id: String,
    state: tauri::State<'_, crate::app_state::AppState>,
) -> Result<Vec<ArtifactSummaryResponse>, String> {
    let port = {
        let mgr = state.artifacts.read().await;
        mgr.arc_port()
    };
    artifact_list_inner(port, session_id).await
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
            .create(session_id, ArtifactKind::Code, "main.rs".into(), "fn main() {}".into())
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

        port.create(session_id, ArtifactKind::Code, "file1.rs".into(), "code1".into())
            .await
            .expect("create 1");
        port.create(session_id, ArtifactKind::Markdown, "doc.md".into(), "# Hello".into())
            .await
            .expect("create 2");

        let summaries = artifact_list_inner(port, session_id.to_string())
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

        let summaries = artifact_list_inner(port, session_id.to_string())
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
            .create(session_id, ArtifactKind::Code, "ok.rs".into(), content.clone())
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
        let result = artifact_list_inner(port, "not-valid".to_string()).await;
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
}
