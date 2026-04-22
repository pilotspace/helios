//! Memory-port data shapes. Mirror `lunaris_core::{Episode, Lsn, Hlc}`
//! closely enough that Phase 2's `LunarisPort` adapter converts without
//! drift. The `MemoryPort` trait itself lands in Plan 01-04.

use serde::{Deserialize, Serialize};

use crate::id::{EpisodeId, HlcStamp, SessionId};

/// Episode — the atomic memory unit. Mirrors `lunaris::Episode` shape.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Episode {
    /// `Ulid`-backed identifier (matches `lunaris::Episode.id: Ulid`).
    pub id: EpisodeId,
    /// Logical source, e.g. `"helios:session/<sid>/user"`.
    pub source: String,
    /// Free-form content (natural language, JSON-serialized event, etc.).
    pub content: String,
    /// Reference timestamp in wall-clock UTC (optional).
    pub t_ref: Option<chrono::DateTime<chrono::Utc>>,
    /// Hybrid Logical Clock stamp at insertion.
    pub hlc: HlcStamp,
    /// Free-form metadata (tags, trace IDs, confidence scores, etc.).
    #[serde(default)]
    pub metadata: serde_json::Map<String, serde_json::Value>,
}

/// Retrieval result paired with its relevance score.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RetrievedEpisode {
    /// Retrieved episode.
    pub episode: Episode,
    /// Relevance score (0.0..1.0; semantics set by the retriever).
    pub score: f32,
    /// Whether a cross-encoder reranker was applied.
    pub rerank_applied: bool,
}

/// Retrieval query. Fed into `MemoryPort::recall` in Plan 04.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RecallQuery {
    /// Scope recall to this session (mandatory).
    pub session_id: SessionId,
    /// Natural-language query string.
    pub query: String,
    /// Top-k recall budget.
    pub top_k: u32,
    /// Optional post-filter predicate (e.g. `source LIKE 'helios:fs/%'`).
    pub filter: Option<String>,
    /// If set, the retriever performs an as-of read at this HLC.
    pub as_of: Option<HlcStamp>,
}

/// Report produced by a consolidation / compaction run.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct CompactionReport {
    /// Number of episodes before the run.
    pub before_episode_count: u32,
    /// Number of episodes after the run.
    pub after_episode_count: u32,
    /// Number of consolidated facts produced.
    pub consolidated_fact_count: u32,
    /// Estimated token budget saved.
    pub tokens_saved: u32,
}

/// Log Sequence Number. Mirrors `lunaris_core::Lsn { wall_ms: u64, counter:
/// u32 }` shape.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default,
)]
pub struct Lsn {
    /// Wall-clock millis at append.
    pub wall_ms: u64,
    /// Tie-breaking counter when wall did not advance.
    pub counter: u32,
}

#[cfg(test)]
mod tests {
    use super::{CompactionReport, Episode, Lsn, RecallQuery};
    use crate::id::{EpisodeId, HlcStamp, SessionId};

    #[test]
    fn test_episode_serde_metadata_default_empty() {
        // Build an Episode JSON without the metadata field; serde(default)
        // must materialize it as an empty map.
        let id = EpisodeId::new();
        let j = format!(
            r#"{{"id":"{}","source":"test","content":"hi","t_ref":null,"hlc":{{"wall_ms":1,"counter":0,"node_id":0}}}}"#,
            id.into_inner()
        );
        let e: Episode = serde_json::from_str(&j).expect("deserialize Episode");
        assert!(e.metadata.is_empty());
    }

    #[test]
    fn test_lsn_ordering_is_lexicographic() {
        let a = Lsn {
            wall_ms: 10,
            counter: 0,
        };
        let b = Lsn {
            wall_ms: 10,
            counter: 1,
        };
        let c = Lsn {
            wall_ms: 11,
            counter: 0,
        };
        assert!(a < b);
        assert!(b < c);
        assert_eq!(
            Lsn::default(),
            Lsn {
                wall_ms: 0,
                counter: 0
            }
        );
    }

    #[test]
    fn test_recall_query_roundtrip() {
        let q = RecallQuery {
            session_id: SessionId::new(),
            query: "what did I decide about auth?".into(),
            top_k: 32,
            filter: Some("source LIKE 'helios:%'".into()),
            as_of: Some(HlcStamp::from_parts(100, 5, 0)),
        };
        let j = serde_json::to_string(&q).expect("serialize RecallQuery");
        let back: RecallQuery = serde_json::from_str(&j).expect("deserialize RecallQuery");
        assert_eq!(q, back);
    }

    #[test]
    fn test_compaction_report_default_is_zero() {
        let r = CompactionReport::default();
        assert_eq!(r.before_episode_count, 0);
        assert_eq!(r.after_episode_count, 0);
        assert_eq!(r.consolidated_fact_count, 0);
        assert_eq!(r.tokens_saved, 0);
    }
}
