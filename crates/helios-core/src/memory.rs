//! Memory-port data shapes. Mirror `lunaris_core::{Episode, Lsn, Hlc}`
//! closely enough that Phase 2's `LunarisPort` adapter converts without
//! drift. The `MemoryPort` trait itself lands in Plan 01-04.

use serde::{Deserialize, Serialize};

use crate::id::{ConversationId, EpisodeId, HlcStamp, SessionId};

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
    /// Conversation thread this episode belongs to. `None` for legacy
    /// episodes ingested before the `ConversationId` migration.
    #[serde(default)]
    pub conversation_id: Option<ConversationId>,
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

/// File-shaped hit returned by
/// [`crate::traits::ScratchpadPort::grep`].
///
/// `score` is a 0..=1 confidence value (the `LunarisPort` adapter populates it
/// from the cross-encoder rerank; the `InMemoryPort` adapter populates a
/// degraded `1.0`). `line` is `Option<u32>` because the `InMemoryPort` adapter
/// performs substring matching without line tracking — the `LunarisPort`
/// adapter populates it from `lunaris::Hit`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScratchpadHit {
    /// Scratchpad path (relative to session cwd).
    pub path: String,
    /// Match score in 0..=1.
    pub score: f32,
    /// Line number (1-based) when available; `None` in degraded adapters.
    #[serde(default)]
    pub line: Option<u32>,
    /// Context excerpt around the match.
    pub excerpt: String,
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
    /// Scope recall to a specific conversation thread. `None` means
    /// session-scoped only (backward-compatible default).
    #[serde(default)]
    pub conversation_id: Option<ConversationId>,
}

/// Report produced by a consolidation / compaction run.
///
/// # Reactive-compaction correctness (W3 scope)
///
/// `preserved_segment_head` pins the HLC boundary at the first episode
/// written AFTER the reactive-compaction cut line was drawn. The engine
/// consumes it to guarantee that the Plan-phase output (and any other
/// post-cut episodes) remains visible in the rebuilt context — the
/// consolidator must NOT fold episodes newer than this stamp.
///
/// Older wire JSON that predates the W3 retrofit decodes with
/// `preserved_segment_head = None` via `#[serde(default)]`; a missing
/// value means the report does not carry an ordering guarantee (e.g.
/// cold-start bootstrap compaction with no active session).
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
    /// HLC stamp of the earliest preserved episode (W3 reactive-compaction
    /// ordering guarantee). `None` when the report does not carry a cut
    /// line (back-compat wire shape pre-W3).
    #[serde(default)]
    pub preserved_segment_head: Option<HlcStamp>,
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
    use super::{CompactionReport, Episode, Lsn, RecallQuery, ScratchpadHit};
    use crate::id::{EpisodeId, HlcStamp, SessionId};

    #[test]
    fn scratchpad_hit_serde_roundtrip_with_line_some() {
        let hit = ScratchpadHit {
            path: "src/main.rs".into(),
            score: 0.87,
            line: Some(42),
            excerpt: "fn main() {".into(),
        };
        let j = serde_json::to_string(&hit).expect("serialize ScratchpadHit");
        let back: ScratchpadHit = serde_json::from_str(&j).expect("deserialize ScratchpadHit");
        assert_eq!(hit, back);
    }

    #[test]
    fn scratchpad_hit_serde_roundtrip_with_line_none() {
        let hit = ScratchpadHit {
            path: "notes.md".into(),
            score: 1.0,
            line: None,
            excerpt: "TODO".into(),
        };
        let j = serde_json::to_string(&hit).expect("serialize ScratchpadHit");
        let back: ScratchpadHit = serde_json::from_str(&j).expect("deserialize ScratchpadHit");
        assert_eq!(hit, back);
    }

    #[test]
    fn scratchpad_hit_partial_eq() {
        let a = ScratchpadHit {
            path: "f".into(),
            score: 0.5,
            line: Some(1),
            excerpt: "x".into(),
        };
        let b = a.clone();
        assert_eq!(a, b);
        let c = ScratchpadHit {
            score: 0.6,
            ..a.clone()
        };
        assert_ne!(a, c);
    }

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
            conversation_id: None,
        };
        let j = serde_json::to_string(&q).expect("serialize RecallQuery");
        let back: RecallQuery = serde_json::from_str(&j).expect("deserialize RecallQuery");
        assert_eq!(q, back);
    }

    // ── ConversationId integration tests (Task 2 — Phase 17a) ──

    #[test]
    fn test_episode_conversation_id_serde_default() {
        // Deserialize Episode JSON without conversation_id — must succeed
        // with conversation_id defaulting to None.
        let id = EpisodeId::new();
        let j = format!(
            r#"{{"id":"{}","source":"test","content":"hi","t_ref":null,"hlc":{{"wall_ms":1,"counter":0,"node_id":0}}}}"#,
            id.into_inner()
        );
        let e: Episode =
            serde_json::from_str(&j).expect("deserialize Episode without conversation_id");
        assert_eq!(
            e.conversation_id, None,
            "missing field must default to None"
        );
    }

    #[test]
    fn test_recall_query_conversation_id_filter() {
        use crate::id::ConversationId;
        let cid = ConversationId::new();
        let q = RecallQuery {
            session_id: SessionId::new(),
            query: "test query".into(),
            top_k: 10,
            filter: None,
            as_of: None,
            conversation_id: Some(cid),
        };
        let j = serde_json::to_string(&q).expect("serialize RecallQuery with conversation_id");
        let back: RecallQuery = serde_json::from_str(&j).expect("deserialize RecallQuery");
        assert_eq!(back.conversation_id, Some(cid));

        // Also verify omitting conversation_id defaults to None.
        let sid = SessionId::new();
        let q_json = format!(
            r#"{{"session_id":"{}","query":"x","top_k":5,"filter":null,"as_of":null}}"#,
            sid.into_inner()
        );
        let parsed: RecallQuery =
            serde_json::from_str(&q_json).expect("deserialize without conversation_id");
        assert_eq!(parsed.conversation_id, None);
    }

    #[test]
    fn test_compaction_report_default_is_zero() {
        let r = CompactionReport::default();
        assert_eq!(r.before_episode_count, 0);
        assert_eq!(r.after_episode_count, 0);
        assert_eq!(r.consolidated_fact_count, 0);
        assert_eq!(r.tokens_saved, 0);
        assert_eq!(
            r.preserved_segment_head, None,
            "default preserves no cut line"
        );
    }

    #[test]
    fn test_compaction_report_preserved_segment_head_roundtrip() {
        let head = HlcStamp::from_parts(777, 3, 0);
        let r = CompactionReport {
            before_episode_count: 10,
            after_episode_count: 4,
            consolidated_fact_count: 6,
            tokens_saved: 2048,
            preserved_segment_head: Some(head),
        };
        let j = serde_json::to_string(&r).expect("serialize");
        assert!(
            j.contains("preserved_segment_head"),
            "wire shape must carry cut line: {j}"
        );
        let back: CompactionReport = serde_json::from_str(&j).expect("deserialize");
        assert_eq!(r, back);
    }

    #[test]
    fn test_compaction_report_preserved_segment_head_defaults_none_for_old_wire() {
        // Back-compat: pre-W3 wire JSON (no `preserved_segment_head`).
        let old_wire = r#"{"before_episode_count":5,"after_episode_count":2,"consolidated_fact_count":3,"tokens_saved":128}"#;
        let r: CompactionReport = serde_json::from_str(old_wire).expect("deserialize old wire");
        assert_eq!(r.preserved_segment_head, None);
        assert_eq!(r.before_episode_count, 5);
    }
}
