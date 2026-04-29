//! SC1 join helper — enriches [`VersionRef`] slices with episode metadata.
//!
//! `enrich_versions` is a pure function: it takes a slice of gitoxide
//! `VersionRef` values and a slice of `Episode` rows (from the memory layer)
//! and joins them on the version OID encoded in episode metadata.
//!
//! # Matching key
//!
//! Episodes that describe a VCS commit are expected to carry a metadata entry:
//!
//! ```json
//! { "version_ref": "<40-hex-sha>@<unix-timestamp>" }
//! ```
//!
//! The helper builds this key from each `VersionRef` and looks it up in a
//! `HashMap` built from the episodes slice, making the join O(V + E).

use std::collections::HashMap;

use helios_core::memory::Episode;
use serde::{Deserialize, Serialize};

use crate::types::VersionRef;

/// A [`VersionRef`] enriched with matching episode metadata.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnrichedVersion {
    /// The underlying gitoxide version reference.
    pub version_ref: VersionRef,
    /// Human-readable description from the matching episode, if any.
    pub description: Option<String>,
    /// Number of lines added in this version (from episode metadata).
    pub lines_added: usize,
    /// Number of lines removed in this version (from episode metadata).
    pub lines_removed: usize,
}

/// Join `versions` with `episodes` on the `"version_ref"` metadata key.
///
/// Episodes that lack a `"version_ref"` metadata entry are ignored.
/// `VersionRef` values with no matching episode get `description: None` and
/// zero line counts.
///
/// # Complexity
///
/// O(V + E) — one pass to build the episode map, one pass over versions.
#[must_use]
pub fn enrich_versions(versions: &[VersionRef], episodes: &[Episode]) -> Vec<EnrichedVersion> {
    // Build a lookup map: version_key -> Episode.
    let ep_map: HashMap<String, &Episode> = episodes
        .iter()
        .filter_map(|ep| {
            ep.metadata
                .get("version_ref")
                .and_then(serde_json::Value::as_str)
                .map(|key| (key.to_owned(), ep))
        })
        .collect();

    versions
        .iter()
        .map(|vr| {
            let key = version_key(vr);
            let ep = ep_map.get(&key).copied();

            let description = ep.map(|e| e.content.clone());
            let lines_added = ep
                .and_then(|e| e.metadata.get("lines_added"))
                .and_then(serde_json::Value::as_u64)
                .map_or(0, |n| usize::try_from(n).unwrap_or(usize::MAX));
            let lines_removed = ep
                .and_then(|e| e.metadata.get("lines_removed"))
                .and_then(serde_json::Value::as_u64)
                .map_or(0, |n| usize::try_from(n).unwrap_or(usize::MAX));

            EnrichedVersion {
                version_ref: *vr,
                description,
                lines_added,
                lines_removed,
            }
        })
        .collect()
}

/// Build the canonical join key for a `VersionRef`.
///
/// Format: `<40-char lowercase hex SHA>@<unix timestamp>`.
#[must_use]
pub fn version_key(vr: &VersionRef) -> String {
    let hex: String = vr.oid.iter().fold(String::with_capacity(40), |mut s, b| {
        use std::fmt::Write as _;
        let _ = write!(s, "{b:02x}");
        s
    });
    format!("{hex}@{}", vr.timestamp)
}

#[cfg(test)]
mod tests {
    use helios_core::id::{EpisodeId, HlcStamp};

    use super::*;

    fn make_version(oid_byte: u8, timestamp: i64) -> VersionRef {
        let mut oid = [0u8; 20];
        oid[0] = oid_byte;
        VersionRef { oid, timestamp }
    }

    fn make_episode(version_key_str: Option<&str>, content: &str) -> Episode {
        let mut metadata = serde_json::Map::new();
        if let Some(key) = version_key_str {
            metadata.insert(
                "version_ref".to_owned(),
                serde_json::Value::String(key.to_owned()),
            );
        }
        Episode {
            id: EpisodeId::new(),
            source: "test".to_owned(),
            content: content.to_owned(),
            t_ref: None,
            hlc: HlcStamp::default(),
            conversation_id: None,
            metadata,
        }
    }

    // ── 1. test_enrich_versions_empty_inputs ──

    #[test]
    fn test_enrich_versions_empty_inputs() {
        let result = enrich_versions(&[], &[]);
        assert!(result.is_empty());
    }

    // ── 2. test_enrich_versions_empty_episodes ──

    #[test]
    fn test_enrich_versions_empty_episodes() {
        let versions = vec![make_version(0xAB, 1_000)];
        let result = enrich_versions(&versions, &[]);
        assert_eq!(result.len(), 1);
        assert!(result[0].description.is_none());
        assert_eq!(result[0].lines_added, 0);
        assert_eq!(result[0].lines_removed, 0);
    }

    // ── 3. test_enrich_versions_matches_by_version_ref ──

    #[test]
    fn test_enrich_versions_matches_by_version_ref() {
        let vr = make_version(0x01, 500);
        let key = version_key(&vr);
        let ep = make_episode(Some(&key), "initial scaffold");
        let result = enrich_versions(&[vr], &[ep]);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].description.as_deref(), Some("initial scaffold"));
    }

    // ── 4. test_enrich_versions_no_match_when_key_differs ──

    #[test]
    fn test_enrich_versions_no_match_when_key_differs() {
        let vr = make_version(0x01, 500);
        // Episode has a different version_ref key.
        let ep = make_episode(
            Some("deadbeef00000000000000000000000000000000@999"),
            "other",
        );
        let result = enrich_versions(&[vr], &[ep]);
        assert!(result[0].description.is_none());
    }

    // ── 5. test_enrich_versions_line_counts_extracted ──

    #[test]
    fn test_enrich_versions_line_counts_extracted() {
        let vr = make_version(0x02, 1234);
        let key = version_key(&vr);
        let mut ep = make_episode(Some(&key), "add feature");
        ep.metadata.insert(
            "lines_added".to_owned(),
            serde_json::Value::Number(42.into()),
        );
        ep.metadata.insert(
            "lines_removed".to_owned(),
            serde_json::Value::Number(7.into()),
        );
        let result = enrich_versions(&[vr], &[ep]);
        assert_eq!(result[0].lines_added, 42);
        assert_eq!(result[0].lines_removed, 7);
    }

    // ── 6. test_enrich_versions_episode_without_version_ref_ignored ──

    #[test]
    fn test_enrich_versions_episode_without_version_ref_ignored() {
        let vr = make_version(0x03, 999);
        // Episode has no version_ref key — should not match anything.
        let ep = make_episode(None, "orphan episode");
        let result = enrich_versions(&[vr], &[ep]);
        assert!(result[0].description.is_none());
    }

    // ── 7. test_enrich_versions_preserves_order ──

    #[test]
    fn test_enrich_versions_preserves_order() {
        let versions = vec![
            make_version(0x01, 1),
            make_version(0x02, 2),
            make_version(0x03, 3),
        ];
        let key1 = version_key(&versions[0]);
        let ep1 = make_episode(Some(&key1), "first");
        let result = enrich_versions(&versions, &[ep1]);
        assert_eq!(result.len(), 3);
        assert_eq!(result[0].description.as_deref(), Some("first"));
        assert!(result[1].description.is_none());
        assert!(result[2].description.is_none());
    }
}
