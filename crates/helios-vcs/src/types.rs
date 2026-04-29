//! Domain types for artifact versioning.
//!
//! [`VersionRef`] is the unit of identity for a committed artifact version.
//! [`DiffPlan`] and [`DiffHunk`] model line-level diffs between two versions.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// A reference to a specific artifact version backed by a commit object id.
///
/// Per ADR-0002 this leaks through the [`crate::ArtifactStore`] API. Switching
/// backends later requires a one-way migration.
///
/// Display format: 40-character lowercase hex of the oid, followed by `@` and
/// the Unix-seconds timestamp. Example: `deadbeef...@1714400000`.
///
/// `FromStr` reverses the Display format.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct VersionRef {
    /// The raw 20-byte SHA-1 object id from gitoxide.
    pub oid: [u8; 20],
    /// Wall-clock timestamp of the commit (Unix seconds).
    pub timestamp: i64,
}

impl fmt::Display for VersionRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in &self.oid {
            write!(f, "{byte:02x}")?;
        }
        write!(f, "@{}", self.timestamp)
    }
}

/// Error returned when parsing a [`VersionRef`] from a string fails.
#[derive(Debug, thiserror::Error)]
pub enum ParseVersionRefError {
    /// Missing the `@` separator between oid hex and timestamp.
    #[error("missing '@' separator in VersionRef string")]
    MissingSeparator,
    /// The oid hex portion is not exactly 40 characters.
    #[error("oid hex must be exactly 40 characters, got {0}")]
    BadOidLength(usize),
    /// A hex character could not be decoded.
    #[error("invalid hex in oid: {0}")]
    InvalidHex(String),
    /// The timestamp portion could not be parsed as i64.
    #[error("invalid timestamp: {0}")]
    InvalidTimestamp(String),
}

impl FromStr for VersionRef {
    type Err = ParseVersionRefError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (hex_part, ts_part) = s
            .rsplit_once('@')
            .ok_or(ParseVersionRefError::MissingSeparator)?;

        if hex_part.len() != 40 {
            return Err(ParseVersionRefError::BadOidLength(hex_part.len()));
        }

        let mut oid = [0u8; 20];
        for (i, chunk) in hex_part.as_bytes().chunks(2).enumerate() {
            let hi = hex_val(chunk[0])
                .ok_or_else(|| ParseVersionRefError::InvalidHex(format!("{}", chunk[0] as char)))?;
            let lo = hex_val(chunk[1])
                .ok_or_else(|| ParseVersionRefError::InvalidHex(format!("{}", chunk[1] as char)))?;
            oid[i] = (hi << 4) | lo;
        }

        let timestamp = ts_part
            .parse::<i64>()
            .map_err(|e| ParseVersionRefError::InvalidTimestamp(e.to_string()))?;

        Ok(Self { oid, timestamp })
    }
}

/// Decode a single ASCII hex character to its 4-bit value.
fn hex_val(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

/// Line-level diff between two artifact versions.
///
/// Alpha ships line-based diff only. AST-aware mode wraps this in Phase 15.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffPlan {
    /// The source version.
    pub from: VersionRef,
    /// The target version.
    pub to: VersionRef,
    /// Contiguous regions of changed lines.
    pub hunks: Vec<DiffHunk>,
    /// Total lines added across all hunks.
    pub lines_added: usize,
    /// Total lines removed across all hunks.
    pub lines_removed: usize,
}

/// A contiguous region of changed lines.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffHunk {
    /// Start line in the old version (0-indexed).
    pub old_start: usize,
    /// Number of lines in the old version covered by this hunk.
    pub old_lines: usize,
    /// Start line in the new version (0-indexed).
    pub new_start: usize,
    /// Number of lines in the new version covered by this hunk.
    pub new_lines: usize,
    /// The textual content of the hunk in unified-diff format.
    pub content: String,
    /// AST block tag populated by `fill_ast_tags` when the `ast-diff` feature
    /// is enabled.
    ///
    /// `None` — not yet tagged (default after `compute_diff`).
    /// `Some("mixed")` — hunk spans multiple AST declarations.
    /// `Some("<node_kind> <symbol_path>")` — hunk falls inside a single AST
    /// declaration; value is `"<tree-sitter node kind> <symbol_path>"` e.g.
    /// `"fn_item alpha"` or `"function_declaration greet"`.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub ast_block_tag: Option<String>,
    /// When `ast_block_tag` is `"mixed"`, lists all AST symbols the hunk
    /// touches; otherwise empty.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub containing_symbols: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    #[test]
    fn test_version_ref_display_roundtrip() {
        let v = VersionRef {
            oid: [
                0xde, 0xad, 0xbe, 0xef, 0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, 0xfe, 0xdc,
                0xba, 0x98, 0x76, 0x54, 0x32, 0x10,
            ],
            timestamp: 1_714_400_000,
        };
        let rendered = v.to_string();
        assert_eq!(
            rendered,
            "deadbeef0123456789abcdeffedcba9876543210@1714400000"
        );
        let parsed = VersionRef::from_str(&rendered).expect("round-trip parse");
        assert_eq!(v, parsed);
    }

    #[test]
    fn test_version_ref_serde_roundtrip() {
        let v = VersionRef {
            oid: [1; 20],
            timestamp: 42,
        };
        let json = serde_json::to_string(&v).expect("serialize");
        let back: VersionRef = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(v, back);
    }

    #[test]
    fn test_version_ref_eq_by_oid() {
        let a = VersionRef {
            oid: [0xaa; 20],
            timestamp: 100,
        };
        let b = VersionRef {
            oid: [0xaa; 20],
            timestamp: 100,
        };
        let c = VersionRef {
            oid: [0xbb; 20],
            timestamp: 100,
        };
        assert_eq!(a, b, "same oid+timestamp should be equal");
        assert_ne!(a, c, "different oid should be not equal");
    }

    #[test]
    fn test_version_ref_default_is_zero_oid() {
        let d = VersionRef::default();
        assert_eq!(d.oid, [0u8; 20]);
        assert_eq!(d.timestamp, 0);
    }

    #[test]
    fn test_diff_plan_empty_hunks() {
        let from = VersionRef::default();
        let to = VersionRef {
            oid: [1; 20],
            timestamp: 1,
        };
        let plan = DiffPlan {
            from,
            to,
            hunks: vec![],
            lines_added: 0,
            lines_removed: 0,
        };
        assert!(plan.hunks.is_empty());
        assert_eq!(plan.lines_added, 0);
        assert_eq!(plan.lines_removed, 0);
    }

    #[test]
    fn test_diff_hunk_serde() {
        let hunk = DiffHunk {
            old_start: 10,
            old_lines: 3,
            new_start: 10,
            new_lines: 5,
            content: "-old line\n+new line\n+added line\n".into(),
            ast_block_tag: None,
            containing_symbols: vec![],
        };
        let json = serde_json::to_string(&hunk).expect("serialize hunk");
        let back: DiffHunk = serde_json::from_str(&json).expect("deserialize hunk");
        assert_eq!(hunk.old_start, back.old_start);
        assert_eq!(hunk.old_lines, back.old_lines);
        assert_eq!(hunk.new_start, back.new_start);
        assert_eq!(hunk.new_lines, back.new_lines);
        assert_eq!(hunk.content, back.content);
    }
}
