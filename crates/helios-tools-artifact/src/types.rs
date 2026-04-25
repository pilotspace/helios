//! Domain types for the artifact tool subsystem.
//!
//! Defines strongly-typed IDs (`ArtifactId`, `VersionId`), the `ArtifactKind`
//! renderer enum, version/artifact structs with MVCC semantics, and the
//! `DiffHunk` output type for structured diff results.

use helios_core::id::HlcStamp;
use helios_core::id_type;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

// Re-export `SessionId` for downstream convenience.
pub use helios_core::id::SessionId;

// --- Strongly-typed IDs ---

id_type!(ArtifactId, "art", Uuid, Uuid::now_v7);
id_type!(VersionId, "ver", Uuid, Uuid::now_v7);

// --- Enums ---

/// The renderer kind for an artifact. Maps 1:1 to the client-side renderer
/// component that displays the artifact content.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactKind {
    /// Source code (syntax-highlighted).
    Code,
    /// Markdown document.
    Markdown,
    /// Raw HTML.
    Html,
    /// React / JSX component.
    React,
    /// SVG image.
    Svg,
    /// Mermaid diagram source.
    Mermaid,
    /// Python script.
    Python,
    /// JSON data.
    Json,
    /// CSV tabular data.
    Csv,
}

impl ArtifactKind {
    /// Return the canonical renderer name string for this kind.
    ///
    /// Used by tool results to tell the client which renderer to mount.
    #[must_use]
    pub fn renderer_name(self) -> &'static str {
        match self {
            Self::Code => "code",
            Self::Markdown => "markdown",
            Self::Html => "html",
            Self::React => "react",
            Self::Svg => "svg",
            Self::Mermaid => "mermaid",
            Self::Python => "python",
            Self::Json => "json",
            Self::Csv => "csv",
        }
    }
}

/// Who created a particular artifact version.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CreatedBy {
    /// Created by the AI agent.
    Agent,
    /// Created by the human user.
    User,
}

/// The diff operation type for a single hunk.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffOp {
    /// Lines were inserted (present in new, absent in old).
    Insert,
    /// Lines were deleted (present in old, absent in new).
    Delete,
    /// Lines are equal in both versions.
    Equal,
}

// --- Structs ---

/// A single version of an artifact. Versions are append-only (MVCC): once
/// created, a version is never mutated or deleted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactVersion {
    /// Unique identifier for this version.
    pub version_id: VersionId,
    /// Monotonic version counter within the parent artifact (1, 2, 3, ...).
    pub version_number: u32,
    /// The full content of the artifact at this version.
    pub content: String,
    /// The renderer kind.
    pub kind: ArtifactKind,
    /// Human-readable title.
    pub title: String,
    /// Who created this version.
    pub created_by: CreatedBy,
    /// Timestamp of creation (HLC for bi-temporal ordering).
    pub created_at: HlcStamp,
    /// Optional description of the change that produced this version.
    pub description: Option<String>,
}

/// A complete artifact with its full version history.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Artifact {
    /// Unique identifier for the artifact.
    pub id: ArtifactId,
    /// The session that owns this artifact.
    pub session_id: SessionId,
    /// The renderer kind (set at creation, carried on every version).
    pub kind: ArtifactKind,
    /// Human-readable title (may be updated via version metadata).
    pub title: String,
    /// All versions, in creation order (index 0 = first version).
    pub versions: Vec<ArtifactVersion>,
    /// Timestamp of initial creation.
    pub created_at: HlcStamp,
}

/// Lightweight summary for list results (avoids sending full content).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactSummary {
    /// Artifact identifier.
    pub id: ArtifactId,
    /// Human-readable title.
    pub title: String,
    /// Renderer kind.
    pub kind: ArtifactKind,
    /// Number of versions.
    pub version_count: u32,
    /// Most recent version's identifier.
    pub latest_version_id: VersionId,
    /// Timestamp of initial creation.
    pub created_at: HlcStamp,
    /// Timestamp of the most recent version.
    pub updated_at: HlcStamp,
}

/// A structured diff hunk representing a contiguous region of change.
///
/// # Content semantics
///
/// - `DiffOp::Insert`: `content` contains the **new** lines (absent from old).
/// - `DiffOp::Delete`: `content` contains the **old** lines (absent from new).
/// - `DiffOp::Equal`: `content` contains the lines common to both versions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffHunk {
    /// The operation type for this hunk.
    pub op: DiffOp,
    /// Starting line number in the old content (0-indexed).
    pub old_start: u32,
    /// Number of lines affected in the old content.
    pub old_count: u32,
    /// Starting line number in the new content (0-indexed).
    pub new_start: u32,
    /// Number of lines affected in the new content.
    pub new_count: u32,
    /// The text content of this hunk (joined lines).
    pub content: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    #[test]
    fn test_artifact_id_roundtrip() {
        let id = ArtifactId::new();
        let rendered = id.to_string();
        assert!(rendered.starts_with("art_"), "missing prefix: {rendered}");
        let parsed = ArtifactId::from_str(&rendered).expect("round-trip parse");
        assert_eq!(id, parsed);
    }

    #[test]
    fn test_version_id_roundtrip() {
        let id = VersionId::new();
        let rendered = id.to_string();
        assert!(rendered.starts_with("ver_"), "missing prefix: {rendered}");
        let parsed = VersionId::from_str(&rendered).expect("round-trip parse");
        assert_eq!(id, parsed);
    }

    #[test]
    fn test_artifact_kind_all_variants_serde() {
        let variants = [
            (ArtifactKind::Code, "\"code\""),
            (ArtifactKind::Markdown, "\"markdown\""),
            (ArtifactKind::Html, "\"html\""),
            (ArtifactKind::React, "\"react\""),
            (ArtifactKind::Svg, "\"svg\""),
            (ArtifactKind::Mermaid, "\"mermaid\""),
            (ArtifactKind::Python, "\"python\""),
            (ArtifactKind::Json, "\"json\""),
            (ArtifactKind::Csv, "\"csv\""),
        ];
        for (kind, expected_json) in variants {
            let serialized = serde_json::to_string(&kind).expect("serialize");
            assert_eq!(serialized, expected_json, "mismatch for {kind:?}");
            let deserialized: ArtifactKind =
                serde_json::from_str(&serialized).expect("deserialize");
            assert_eq!(deserialized, kind, "roundtrip failed for {kind:?}");
        }
    }

    #[test]
    fn test_artifact_kind_renderer_name() {
        assert_eq!(ArtifactKind::Code.renderer_name(), "code");
        assert_eq!(ArtifactKind::Markdown.renderer_name(), "markdown");
        assert_eq!(ArtifactKind::Html.renderer_name(), "html");
        assert_eq!(ArtifactKind::React.renderer_name(), "react");
        assert_eq!(ArtifactKind::Svg.renderer_name(), "svg");
        assert_eq!(ArtifactKind::Mermaid.renderer_name(), "mermaid");
        assert_eq!(ArtifactKind::Python.renderer_name(), "python");
        assert_eq!(ArtifactKind::Json.renderer_name(), "json");
        assert_eq!(ArtifactKind::Csv.renderer_name(), "csv");
    }

    #[test]
    fn test_diff_hunk_serde_roundtrip() {
        let hunks = vec![
            DiffHunk {
                op: DiffOp::Insert,
                old_start: 0,
                old_count: 0,
                new_start: 0,
                new_count: 1,
                content: "new line\n".to_owned(),
            },
            DiffHunk {
                op: DiffOp::Delete,
                old_start: 5,
                old_count: 2,
                new_start: 5,
                new_count: 0,
                content: "old line1\nold line2\n".to_owned(),
            },
            DiffHunk {
                op: DiffOp::Equal,
                old_start: 0,
                old_count: 1,
                new_start: 0,
                new_count: 1,
                content: "same\n".to_owned(),
            },
        ];
        for hunk in &hunks {
            let json = serde_json::to_string(hunk).expect("serialize DiffHunk");
            let parsed: DiffHunk = serde_json::from_str(&json).expect("deserialize DiffHunk");
            assert_eq!(&parsed, hunk, "roundtrip failed for {hunk:?}");
        }
    }

    #[test]
    fn test_created_by_serde() {
        for variant in [CreatedBy::Agent, CreatedBy::User] {
            let json = serde_json::to_string(&variant).expect("serialize CreatedBy");
            let parsed: CreatedBy = serde_json::from_str(&json).expect("deserialize CreatedBy");
            assert_eq!(parsed, variant, "roundtrip failed for {variant:?}");
        }
    }
}
