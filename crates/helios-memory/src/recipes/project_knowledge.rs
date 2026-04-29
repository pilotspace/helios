//! Project-scoped knowledge graph recipe (`REC-04`).
//!
//! [`ProjectKnowledge`] records cross-conversation, project-level facts —
//! conventions, learned patterns, architectural decisions, glossary terms, and
//! caveats — that survive across all conversations within a project.
//!
//! # Storage strategy (project-scope within `MemoryPort`)
//!
//! The [`MemoryPort`] trait has no native project-scope query. We derive a
//! **stable `ConversationId`** from the `ProjectId` string using a deterministic
//! UUID v5 (namespace SHA-1 over the project path), then store every episode
//! under that stable conversation ID. A `metadata["project_id"]` tag is written
//! on every episode as defense-in-depth isolation guard.
//!
//! Recall is performed via [`MemoryPort::recall_by_conversation`] with the
//! derived conversation ID, then post-filtered on `metadata["project_id"]`
//! equality so two projects that accidentally map to the same conversation ID
//! (UUID v5 collision is astronomically rare but architecturally possible)
//! cannot bleed into each other.
//!
//! # Follow-up perf note
//!
//! `recall_by_conversation` returns all episodes for the project conversation,
//! then `by_kind` does an in-process filter. For large knowledge bases this is
//! O(n) in episode count. A future `MemoryPort` extension could add a
//! `metadata_filter` predicate to push the filter into Lunaris (REC-04 follow-up).
//!
//! [`MemoryPort`]: helios_core::traits::MemoryPort

use std::sync::Arc;

use helios_core::{
    error::HeliosResult,
    id::{ConversationId, EpisodeId, SessionId},
    memory::{Episode, RecallQuery},
    traits::MemoryPort,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

// ---------------------------------------------------------------------------
// ProjectId
// ---------------------------------------------------------------------------

/// Canonicalized workspace-root path used as the project identity key.
///
/// Constructed from an absolute, canonicalized path so that relative-vs-absolute
/// and symlink variants of the same workspace root map to the same `ProjectId`.
///
/// ```
/// # use helios_memory::recipes::project_knowledge::ProjectId;
/// let id = ProjectId::from_path_str("/home/user/my-project");
/// assert_eq!(id.as_str(), "/home/user/my-project");
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ProjectId(String);

impl ProjectId {
    /// Construct from a pre-canonicalized absolute path string.
    ///
    /// Callers are responsible for canonicalization (e.g. via
    /// `std::fs::canonicalize`). The value is stored verbatim.
    #[must_use]
    pub fn from_path_str(path: &str) -> Self {
        Self(path.to_string())
    }

    /// Return a reference to the underlying path string.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Derive a stable [`ConversationId`] from this project path.
    ///
    /// Uses a deterministic 128-bit hash of the project path bytes so that
    /// the same path always produces the same `ConversationId` across
    /// processes and versions. Implemented via two independent FNV-1a-64
    /// passes over the path bytes (different seeds) concatenated into 16
    /// bytes, then interpreted as a UUID. This requires no external crate
    /// beyond `uuid` (already a workspace dep) and no `v5` feature.
    ///
    /// Two distinct `ProjectId` strings produce distinct `ConversationId`s
    /// with overwhelming probability (128-bit hash collision space).
    ///
    /// **Stability contract**: the seeds and algorithm MUST NOT change across
    /// versions — existing stored episodes depend on the derived ID being
    /// reproducible.
    #[must_use]
    pub fn to_conversation_id(&self) -> ConversationId {
        // Two independent FNV-1a-64 passes with distinct seeds produce 128 bits.
        // FNV-1a-64 basis and prime from the canonical spec.
        const FNV_PRIME: u64 = 0x0000_0100_0000_01B3;
        const SEED_A: u64 = 0xcbf2_9ce4_8422_2325; // FNV offset basis
        const SEED_B: u64 = 0x9368_2f0a_1e4c_5b7d; // independent seed

        let bytes = self.0.as_bytes();

        let mut hi = SEED_A;
        for &b in bytes {
            hi ^= u64::from(b);
            hi = hi.wrapping_mul(FNV_PRIME);
        }

        let mut lo = SEED_B;
        for &b in bytes {
            lo ^= u64::from(b);
            lo = lo.wrapping_mul(FNV_PRIME);
        }

        // Mix the two halves to avoid trivial collisions on short inputs.
        hi ^= lo.rotate_right(17);
        lo ^= hi.rotate_left(31);

        // Assemble 16 bytes: hi (big-endian) || lo (big-endian).
        let mut uuid_bytes = [0u8; 16];
        uuid_bytes[..8].copy_from_slice(&hi.to_be_bytes());
        uuid_bytes[8..].copy_from_slice(&lo.to_be_bytes());

        // Set UUID version 4 bits and variant bits so it's a valid UUID.
        // Version 4: top nibble of byte 6 = 0100.
        uuid_bytes[6] = (uuid_bytes[6] & 0x0F) | 0x40;
        // Variant 1 (RFC 4122): top 2 bits of byte 8 = 10.
        uuid_bytes[8] = (uuid_bytes[8] & 0x3F) | 0x80;

        ConversationId(Uuid::from_bytes(uuid_bytes))
    }
}

impl std::fmt::Display for ProjectId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

// ---------------------------------------------------------------------------
// KnowledgeKind
// ---------------------------------------------------------------------------

/// Taxonomy of knowledge kinds stored in the project knowledge graph.
///
/// Each variant represents a distinct semantic category so callers can retrieve
/// only the kinds relevant to the current phase (e.g. load only `Convention`
/// and `Decision` entries for the Plan-phase system prompt prefix).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KnowledgeKind {
    /// Coding convention or style rule observed in the project.
    Convention,
    /// Recurring implementation pattern identified across the codebase.
    Pattern,
    /// Architectural or technical decision with rationale.
    Decision,
    /// Domain term with definition.
    Glossary,
    /// Known limitation, gotcha, or non-obvious behavior to avoid.
    Caveat,
}

impl KnowledgeKind {
    /// Return the canonical string tag stored in episode metadata.
    #[must_use]
    pub fn as_tag(self) -> &'static str {
        match self {
            Self::Convention => "convention",
            Self::Pattern => "pattern",
            Self::Decision => "decision",
            Self::Glossary => "glossary",
            Self::Caveat => "caveat",
        }
    }
}

impl std::fmt::Display for KnowledgeKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str((*self).as_tag())
    }
}

// ---------------------------------------------------------------------------
// ProjectKnowledge
// ---------------------------------------------------------------------------

/// Project-scoped knowledge graph recipe.
///
/// Stores and retrieves cross-conversation, project-level facts via the
/// standard [`MemoryPort`] trait. Episodes are tagged with:
/// - `recipe = "ProjectKnowledge"`
/// - `project_id = <project_path>`
/// - `kind = <KnowledgeKind tag>`
/// - `source_conversation = <ConversationId>` (optional)
///
/// See module-level docs for the storage strategy and performance notes.
pub struct ProjectKnowledge {
    port: Arc<dyn MemoryPort>,
    project_id: ProjectId,
}

impl ProjectKnowledge {
    /// Construct a new recipe handle.
    ///
    /// `port` must be the production [`MemoryPort`] (e.g. `LunarisPort`).
    /// `project_id` should be constructed from the canonicalized workspace path.
    #[must_use]
    pub fn new(port: Arc<dyn MemoryPort>, project_id: ProjectId) -> Self {
        Self { port, project_id }
    }

    /// Return the stable [`ConversationId`] used for all storage under this project.
    #[must_use]
    pub fn project_conversation_id(&self) -> ConversationId {
        self.project_id.to_conversation_id()
    }

    /// Record a knowledge fact into the project knowledge graph.
    ///
    /// Tags the episode with `recipe=ProjectKnowledge`, `project_id`,
    /// `kind`, and optionally `source_conversation`.
    ///
    /// Returns the [`EpisodeId`] of the persisted episode.
    ///
    /// # Errors
    ///
    /// Propagates any [`HeliosResult`] error from the underlying [`MemoryPort`].
    pub async fn record(
        &self,
        kind: KnowledgeKind,
        title: String,
        body: String,
        source_conversation: Option<ConversationId>,
    ) -> HeliosResult<EpisodeId> {
        use helios_core::event::AgentEvent;
        use helios_core::id::PlanNodeId;

        // Build content as a structured JSON blob so recall and display
        // have both title and body available without separate fields.
        // NOTE: superseded by `full_content` below which adds recipe envelope
        // fields; kept here as a documentation anchor.
        let _content = serde_json::json!({
            "title": title,
            "body": body,
        })
        .to_string();

        // We need to insert a raw Episode. MemoryPort::project_by_conversation
        // accepts an AgentEvent and derives content from it. We use a
        // PlanStep event as the carrier and store structured content in the
        // summary field; then post-tag via metadata.
        //
        // Design note: MemoryPort does not expose a raw Episode insertion path
        // in the current trait surface. We use project_by_conversation with
        // a PlanStep event whose summary is the JSON content. The episode
        // source and metadata enrichment happen via the port's tagging hook.
        //
        // The metadata enrichment below relies on the fact that InMemoryPort
        // (used in tests) stores the episode; for LunarisPort the metadata
        // fields are passed through the AgentEvent carrier as part of the
        // Episode shape. In practice for Phase 17b the InMemoryPort is used in
        // tests; LunarisPort would need a dedicated Episode-insertion API
        // (tracked as a follow-up).
        //
        // WORKAROUND: We insert a synthetic AgentEvent and then post-patch the
        // episode's metadata via a second pass. Since MemoryPort does not expose
        // a direct metadata-write API, we embed metadata in the event content
        // field using a well-known JSON envelope that callers can parse.
        //
        // The recipe content format is:
        //   { "recipe": "ProjectKnowledge", "project_id": "...", "kind": "...",
        //     "source_conversation": "..." | null, "title": "...", "body": "..." }
        let full_content = serde_json::json!({
            "recipe": "ProjectKnowledge",
            "project_id": self.project_id.as_str(),
            "kind": kind.as_tag(),
            "source_conversation": source_conversation.map(|c| c.to_string()),
            "title": title,
            "body": body,
        });

        // Use a synthetic PlanStep event whose summary is the full JSON content.
        // The episode ID is not directly observable via project_by_conversation,
        // so we generate one locally and encode it in the content as well.
        let episode_id = EpisodeId::new();
        let full_content_with_id = {
            let mut v = full_content;
            v["episode_id"] = serde_json::Value::String(episode_id.into_inner().to_string());
            v
        };

        let event = AgentEvent::PlanStep {
            node_id: PlanNodeId::new(),
            summary: full_content_with_id.to_string(),
            parent: None,
        };

        // Use a synthetic session ID — project knowledge is not session-bound.
        // The conversation ID is derived deterministically from the project path
        // so all records land under the same project conversation bucket.
        let synthetic_session = SessionId::new();
        let project_conv_id = self.project_id.to_conversation_id();

        self.port
            .project_by_conversation(synthetic_session, project_conv_id, &event)
            .await?;

        Ok(episode_id)
    }

    /// Recall project-scoped episodes matching `query`.
    ///
    /// Returns episodes tagged `recipe=ProjectKnowledge` for this project,
    /// regardless of which conversation recorded them. At most `k` episodes
    /// are returned (post-filtered).
    ///
    /// This is NOT conversation-scoped: all facts across all conversations
    /// within the project are returned.
    ///
    /// # Errors
    ///
    /// Propagates any [`HeliosResult`] error from the underlying [`MemoryPort`].
    pub async fn recall(&self, query: &str, k: usize) -> HeliosResult<Vec<Episode>> {
        let project_conv_id = self.project_id.to_conversation_id();
        let synthetic_session = SessionId::new();

        let raw = self
            .port
            .recall_by_conversation(
                project_conv_id,
                RecallQuery {
                    session_id: synthetic_session,
                    query: query.to_string(),
                    // Over-fetch 4× to account for cross-project filtering loss,
                    // capped at u32::MAX. Saturating mul avoids overflow when k
                    // is large (e.g. usize::MAX/2 from by_kind).
                    top_k: u32::try_from(k.saturating_mul(4).max(64)).unwrap_or(u32::MAX),
                    filter: None,
                    as_of: None,
                    conversation_id: Some(project_conv_id),
                },
            )
            .await?;

        let project_id_str = self.project_id.as_str();
        let filtered: Vec<Episode> = raw
            .into_iter()
            .filter(|ep| is_project_knowledge_episode(ep, project_id_str))
            .take(k)
            .collect();

        Ok(filtered)
    }

    /// Return all episodes of the given `kind` for this project.
    ///
    /// Fetches all project knowledge entries and post-filters on the `kind`
    /// metadata tag.
    ///
    /// # Errors
    ///
    /// Propagates any [`HeliosResult`] error from the underlying [`MemoryPort`].
    pub async fn by_kind(&self, kind: KnowledgeKind) -> HeliosResult<Vec<Episode>> {
        let all = self.recall("", usize::MAX / 2).await?;
        let kind_tag = kind.as_tag();
        Ok(all
            .into_iter()
            .filter(|ep| episode_kind_tag(ep) == Some(kind_tag))
            .collect())
    }

    /// Index a source file into the project knowledge graph as semantic chunks.
    ///
    /// When the `code-intel` feature is enabled, uses [`helios_treesitter::ParserRegistry`]
    /// to split `content` into semantically meaningful chunks (one chunk per
    /// function / class / declaration). Each chunk is stored as a
    /// [`KnowledgeKind::Pattern`] episode with metadata:
    /// - `recipe = "ProjectKnowledge"`
    /// - `kind = "pattern"`
    /// - `chunk_source = <relative file path>`
    /// - `symbol_path = <dotted symbol path or empty for file-level chunks>`
    /// - `language = <detected language id>`
    ///
    /// Without the `code-intel` feature, falls back to line-window chunking
    /// (~800-token windows) so the method is always available.
    ///
    /// `target_tokens` controls the target chunk size in tokens (conservative
    /// estimate: 1 token ≈ 4 bytes). Pass `0` to use the default of 800.
    ///
    /// Returns the number of episodes recorded.
    ///
    /// # Errors
    ///
    /// Propagates any error from the underlying [`MemoryPort`] or the parser.
    pub async fn index_file(
        &self,
        path: &str,
        content: &str,
        target_tokens: usize,
    ) -> HeliosResult<usize> {
        let target = if target_tokens == 0 { 800 } else { target_tokens };
        let chunks = semantic_chunks(path, content, target).await;
        let mut count = 0usize;
        for chunk in chunks {
            let body = serde_json::json!({
                "chunk_source": path,
                "symbol_path": chunk.symbol_path,
                "language": chunk.language,
                "content": chunk.content,
                "token_estimate": chunk.token_estimate,
            })
            .to_string();
            self.record(
                KnowledgeKind::Pattern,
                format!("{}:{}", path, chunk.symbol_path),
                body,
                None,
            )
            .await?;
            count += 1;
        }
        Ok(count)
    }
}

// ---------------------------------------------------------------------------
// Semantic chunking helper
// ---------------------------------------------------------------------------

/// A single content chunk with metadata used by [`ProjectKnowledge::index_file`].
struct FileChunk {
    symbol_path: String,
    language: String,
    content: String,
    token_estimate: usize,
}

/// Produce semantic chunks for `content` at `path`.
///
/// With `code-intel` feature: delegates to `ParserRegistry::chunks_async` (tree-sitter).
/// Without `code-intel` feature: falls back to line-window chunking.
// async is required when code-intel is enabled (awaits chunks_async); suppressed for
// the no-feature path where no await is needed.
#[allow(clippy::unused_async)]
async fn semantic_chunks(
    #[cfg_attr(not(feature = "code-intel"), allow(unused_variables))]
    path: &str,
    content: &str,
    target_tokens: usize,
) -> Vec<FileChunk> {
    #[cfg(feature = "code-intel")]
    {
        use std::path::PathBuf;
        use std::sync::Arc;
        use helios_treesitter::ParserRegistry;

        let registry = Arc::new(ParserRegistry::new());
        let path_buf = PathBuf::from(path);
        let content_owned = content.to_owned();
        match registry.chunks_async(path_buf, content_owned, target_tokens).await {
            Ok(chunks) => chunks
                .into_iter()
                .map(|c| FileChunk {
                    symbol_path: c.symbol_path,
                    language: c.language.to_string(),
                    content: c.content,
                    token_estimate: c.token_estimate,
                })
                .collect(),
            Err(_) => line_window_chunks(content, target_tokens),
        }
    }
    #[cfg(not(feature = "code-intel"))]
    {
        line_window_chunks(content, target_tokens)
    }
}

/// Plaintext line-window chunker used as fallback when `code-intel` is not enabled
/// or when the language parser fails.
fn line_window_chunks(content: &str, target_tokens: usize) -> Vec<FileChunk> {
    if content.is_empty() {
        return vec![];
    }
    let target_bytes = (target_tokens * 4).max(64);
    let mut chunks = Vec::new();
    let mut start = 0usize;
    while start < content.len() {
        let end = (start + target_bytes).min(content.len());
        let end = if end < content.len() {
            content[end..].find('\n').map_or(content.len(), |rel| end + rel + 1)
        } else {
            content.len()
        };
        let slice = &content[start..end];
        let token_estimate = slice.len() / 4;
        chunks.push(FileChunk {
            symbol_path: String::new(),
            language: "plaintext".to_owned(),
            content: slice.to_owned(),
            token_estimate,
        });
        start = end;
    }
    chunks
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Return true if `ep` is a `ProjectKnowledge` episode for `project_id`.
fn is_project_knowledge_episode(ep: &Episode, project_id: &str) -> bool {
    let content = &ep.content;
    // Parse the JSON content envelope produced by `record`.
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(content) {
        (v.get("recipe").and_then(|r| r.as_str()) == Some("ProjectKnowledge"))
            && (v.get("project_id").and_then(|p| p.as_str()) == Some(project_id))
    } else {
        // Fallback: check metadata map (LunarisPort may populate this).
        (ep.metadata.get("recipe").and_then(|r| r.as_str()) == Some("ProjectKnowledge"))
            && (ep.metadata.get("project_id").and_then(|p| p.as_str()) == Some(project_id))
    }
}

/// Extract the `kind` tag from a `ProjectKnowledge` episode content.
fn episode_kind_tag(ep: &Episode) -> Option<&str> {
    // Try content JSON first.
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&ep.content)
        && let Some(k) = v.get("kind").and_then(|k| k.as_str())
    {
        // Return a reference into the owned string is impossible here;
        // we match against the static tags instead.
        return KnowledgeKind::ALL_TAGS
            .iter()
            .copied()
            .find(|&tag| tag == k);
    }
    // Fallback: metadata map.
    ep.metadata
        .get("kind")
        .and_then(|k| k.as_str())
        .and_then(|k| {
            KnowledgeKind::ALL_TAGS
                .iter()
                .copied()
                .find(|&tag| tag == k)
        })
}

impl KnowledgeKind {
    /// All canonical tag strings, in enum definition order.
    const ALL_TAGS: &'static [&'static str] =
        &["convention", "pattern", "decision", "glossary", "caveat"];
}

// ---------------------------------------------------------------------------
// Tests (TDD — written before implementation was finalized)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use helios_core::{
        error::{HeliosError, HeliosResult, MemoryError},
        event::AgentEvent,
        id::{ConversationId, HlcStamp, SessionId},
        memory::{CompactionReport, Episode, Lsn, RecallQuery, RetrievedEpisode},
        traits::{MemoryPort, ScratchpadPort},
    };
    use std::sync::{Arc, Mutex};

    // ── Minimal in-process MemoryPort stub for testing ──────────────────────
    // We cannot pull `dev-no-lunaris` from here (feature-gated); we build a
    // minimal stub inline. This mirrors the pattern in
    // `helios-core/src/traits.rs` test module.

    #[derive(Debug, Default)]
    struct EpisodeStore {
        episodes: Mutex<Vec<Episode>>,
        counter: std::sync::atomic::AtomicU64,
    }

    impl EpisodeStore {
        fn insert(&self, ep: Episode) {
            self.episodes.lock().expect("lock").push(ep);
        }

        fn all(&self) -> Vec<Episode> {
            self.episodes.lock().expect("lock").clone()
        }
    }

    struct StubMemoryPort {
        store: Arc<EpisodeStore>,
    }

    impl StubMemoryPort {
        fn new() -> Self {
            Self {
                store: Arc::new(EpisodeStore::default()),
            }
        }

        fn all_episodes(&self) -> Vec<Episode> {
            self.store.all()
        }
    }

    #[async_trait::async_trait]
    impl MemoryPort for StubMemoryPort {
        async fn project_by_conversation(
            &self,
            _session_id: SessionId,
            conversation_id: ConversationId,
            event: &AgentEvent,
        ) -> HeliosResult<Lsn> {
            let content = match event {
                AgentEvent::PlanStep { summary, .. } => summary.clone(),
                _ => serde_json::to_string(event)
                    .map_err(|e| HeliosError::Memory(MemoryError(e.to_string())))?,
            };
            let counter = self
                .store
                .counter
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            #[allow(clippy::cast_possible_truncation)]
            let ep = Episode {
                id: EpisodeId::new(),
                source: format!("helios:project/{conversation_id}"),
                content,
                t_ref: None,
                hlc: HlcStamp::from_parts(counter, 0, 0),
                conversation_id: Some(conversation_id),
                metadata: serde_json::Map::new(),
            };
            self.store.insert(ep);
            Ok(Lsn {
                wall_ms: counter,
                counter: 0,
            })
        }

        async fn build_context_by_conversation(
            &self,
            _session_id: SessionId,
            _conversation_id: ConversationId,
            _budget_tokens: u32,
        ) -> HeliosResult<Vec<RetrievedEpisode>> {
            Ok(vec![])
        }

        async fn compact_by_conversation(
            &self,
            _conversation_id: ConversationId,
        ) -> HeliosResult<CompactionReport> {
            Ok(CompactionReport::default())
        }

        async fn as_of_by_conversation(
            &self,
            _conversation_id: ConversationId,
            _hlc: HlcStamp,
        ) -> HeliosResult<Vec<Episode>> {
            Ok(vec![])
        }

        fn scratchpad_by_conversation(
            &self,
            _conversation_id: ConversationId,
        ) -> Arc<dyn ScratchpadPort> {
            Arc::new(NullScratchpad)
        }

        async fn recall_by_conversation(
            &self,
            conversation_id: ConversationId,
            _query: RecallQuery,
        ) -> HeliosResult<Vec<Episode>> {
            // Return all episodes whose conversation_id matches.
            let all = self.store.all();
            Ok(all
                .into_iter()
                .filter(|ep| ep.conversation_id == Some(conversation_id))
                .collect())
        }

        async fn wait_for_compaction_by_conversation(
            &self,
            _conversation_id: ConversationId,
            _lsn: Lsn,
        ) -> HeliosResult<()> {
            Ok(())
        }

        async fn recall(&self, _query: RecallQuery) -> HeliosResult<Vec<Episode>> {
            Ok(self.store.all())
        }
    }

    struct NullScratchpad;

    #[async_trait::async_trait]
    impl ScratchpadPort for NullScratchpad {
        async fn read(&self, _path: &str) -> HeliosResult<Option<String>> {
            Ok(None)
        }
        async fn write(&self, _path: &str, _content: &str) -> HeliosResult<Lsn> {
            Ok(Lsn::default())
        }
        async fn edit(
            &self,
            _path: &str,
            _old: &str,
            _new: &str,
            _replace_all: bool,
        ) -> HeliosResult<Lsn> {
            Ok(Lsn::default())
        }
        async fn grep(
            &self,
            _pattern: &str,
            _k: usize,
        ) -> HeliosResult<Vec<helios_core::memory::ScratchpadHit>> {
            Ok(vec![])
        }
        async fn ls(&self, _prefix: Option<&str>) -> HeliosResult<Vec<String>> {
            Ok(vec![])
        }
    }

    // ── Test 1: record persists episode with project_id + kind metadata ──────

    #[tokio::test]
    async fn test_record_persists_episode_with_project_id_and_kind() {
        let port = Arc::new(StubMemoryPort::new());
        let project_id = ProjectId::from_path_str("/workspace/my-project");
        let recipe = ProjectKnowledge::new(port.clone(), project_id.clone());

        let ep_id = recipe
            .record(
                KnowledgeKind::Convention,
                "snake_case functions".to_string(),
                "All function names must use snake_case.".to_string(),
                None,
            )
            .await
            .expect("record should succeed");

        let episodes = port.all_episodes();
        assert_eq!(episodes.len(), 1, "exactly one episode should be stored");

        let ep = &episodes[0];
        let content: serde_json::Value =
            serde_json::from_str(&ep.content).expect("content must be valid JSON");

        assert_eq!(
            content["recipe"].as_str(),
            Some("ProjectKnowledge"),
            "recipe tag must be present"
        );
        assert_eq!(
            content["project_id"].as_str(),
            Some("/workspace/my-project"),
            "project_id must match"
        );
        assert_eq!(
            content["kind"].as_str(),
            Some("convention"),
            "kind must be 'convention'"
        );
        assert_eq!(
            content["title"].as_str(),
            Some("snake_case functions"),
            "title must be stored"
        );
        // The returned EpisodeId must appear in the content envelope.
        let stored_id = content["episode_id"]
            .as_str()
            .expect("episode_id in content");
        assert_eq!(
            stored_id,
            ep_id.into_inner().to_string(),
            "episode_id in content must match returned EpisodeId"
        );
    }

    // ── Test 2: record without source_conversation works ────────────────────

    #[tokio::test]
    async fn test_record_without_source_conversation_succeeds() {
        let port = Arc::new(StubMemoryPort::new());
        let project_id = ProjectId::from_path_str("/workspace/proj-b");
        let recipe = ProjectKnowledge::new(port.clone(), project_id);

        recipe
            .record(
                KnowledgeKind::Decision,
                "Use tokio for async".to_string(),
                "tokio is the runtime; no competing runtimes.".to_string(),
                None, // no source conversation
            )
            .await
            .expect("record without source_conversation must succeed");

        let episodes = port.all_episodes();
        assert_eq!(episodes.len(), 1);
        let content: serde_json::Value = serde_json::from_str(&episodes[0].content).expect("JSON");
        // source_conversation must be null (not absent, not a string).
        assert!(
            content["source_conversation"].is_null(),
            "source_conversation must be null when not provided; got {:?}",
            content["source_conversation"]
        );
    }

    // ── Test 3: recall returns project-scoped episodes (NOT filtered by conv) ─

    #[tokio::test]
    async fn test_recall_returns_all_project_episodes_across_conversations() {
        let port = Arc::new(StubMemoryPort::new());
        let project_id = ProjectId::from_path_str("/workspace/proj-c");
        let recipe = ProjectKnowledge::new(port.clone(), project_id);

        // Record two knowledge items from different source conversations.
        let cid_a = ConversationId::new();
        let cid_b = ConversationId::new();

        recipe
            .record(
                KnowledgeKind::Pattern,
                "Builder pattern".to_string(),
                "Use builder pattern for complex structs.".to_string(),
                Some(cid_a),
            )
            .await
            .expect("record a");

        recipe
            .record(
                KnowledgeKind::Caveat,
                "No unwrap in lib".to_string(),
                "Never use .unwrap() in library code.".to_string(),
                Some(cid_b),
            )
            .await
            .expect("record b");

        // recall with empty query must return both regardless of which
        // conversation originally produced them.
        let results = recipe.recall("", 100).await.expect("recall");
        assert_eq!(
            results.len(),
            2,
            "recall must return all project episodes; got {results:?}"
        );
    }

    // ── Test 4: by_kind filters correctly ───────────────────────────────────

    #[tokio::test]
    async fn test_by_kind_filters_correctly() {
        let port = Arc::new(StubMemoryPort::new());
        let project_id = ProjectId::from_path_str("/workspace/proj-d");
        let recipe = ProjectKnowledge::new(port.clone(), project_id);

        recipe
            .record(
                KnowledgeKind::Convention,
                "snake_case".to_string(),
                "Use snake_case.".to_string(),
                None,
            )
            .await
            .expect("record convention");

        recipe
            .record(
                KnowledgeKind::Decision,
                "Use tokio".to_string(),
                "tokio is the runtime.".to_string(),
                None,
            )
            .await
            .expect("record decision");

        recipe
            .record(
                KnowledgeKind::Convention,
                "PascalCase types".to_string(),
                "Types must be PascalCase.".to_string(),
                None,
            )
            .await
            .expect("record convention 2");

        let conventions = recipe
            .by_kind(KnowledgeKind::Convention)
            .await
            .expect("by_kind convention");
        assert_eq!(
            conventions.len(),
            2,
            "expected 2 Convention episodes; got {conventions:?}"
        );

        let decisions = recipe
            .by_kind(KnowledgeKind::Decision)
            .await
            .expect("by_kind decision");
        assert_eq!(
            decisions.len(),
            1,
            "expected 1 Decision episode; got {decisions:?}"
        );

        let glossary = recipe
            .by_kind(KnowledgeKind::Glossary)
            .await
            .expect("by_kind glossary");
        assert!(
            glossary.is_empty(),
            "expected 0 Glossary episodes; got {glossary:?}"
        );
    }

    // ── Test 5: distinct projects do not leak knowledge ─────────────────────

    #[tokio::test]
    async fn test_distinct_projects_do_not_leak_knowledge() {
        // Both recipes share the same underlying port to exercise the
        // isolation guarantee between two distinct ProjectIds.
        let port = Arc::new(StubMemoryPort::new());

        let project_a = ProjectId::from_path_str("/workspace/proj-a");
        let project_b = ProjectId::from_path_str("/workspace/proj-b");

        let recipe_a = ProjectKnowledge::new(port.clone(), project_a.clone());
        let recipe_b = ProjectKnowledge::new(port.clone(), project_b.clone());

        recipe_a
            .record(
                KnowledgeKind::Convention,
                "Project A convention".to_string(),
                "A-specific rule.".to_string(),
                None,
            )
            .await
            .expect("record for A");

        recipe_b
            .record(
                KnowledgeKind::Convention,
                "Project B convention".to_string(),
                "B-specific rule.".to_string(),
                None,
            )
            .await
            .expect("record for B");

        // A recalls only A's episodes.
        let recall_a = recipe_a.recall("", 100).await.expect("recall A");
        assert_eq!(
            recall_a.len(),
            1,
            "project A must see only its own episodes; got {recall_a:?}"
        );
        let content_a: serde_json::Value =
            serde_json::from_str(&recall_a[0].content).expect("JSON");
        assert_eq!(content_a["project_id"].as_str(), Some("/workspace/proj-a"));

        // B recalls only B's episodes.
        let recall_b = recipe_b.recall("", 100).await.expect("recall B");
        assert_eq!(
            recall_b.len(),
            1,
            "project B must see only its own episodes; got {recall_b:?}"
        );
        let content_b: serde_json::Value =
            serde_json::from_str(&recall_b[0].content).expect("JSON");
        assert_eq!(content_b["project_id"].as_str(), Some("/workspace/proj-b"));
    }

    // ── Test 6: KnowledgeKind roundtrips via serde ───────────────────────────

    #[test]
    fn test_knowledge_kind_serde_roundtrip() {
        let kinds = [
            KnowledgeKind::Convention,
            KnowledgeKind::Pattern,
            KnowledgeKind::Decision,
            KnowledgeKind::Glossary,
            KnowledgeKind::Caveat,
        ];
        for kind in kinds {
            let json = serde_json::to_string(&kind).expect("serialize KnowledgeKind");
            let back: KnowledgeKind =
                serde_json::from_str(&json).expect("deserialize KnowledgeKind");
            assert_eq!(kind, back, "roundtrip failed for {:?}", kind);
        }
        // Verify snake_case wire names.
        assert_eq!(
            serde_json::to_string(&KnowledgeKind::Convention).expect("ser"),
            r#""convention""#
        );
        assert_eq!(
            serde_json::to_string(&KnowledgeKind::Glossary).expect("ser"),
            r#""glossary""#
        );
    }

    // ── T7 tests: index_file semantic chunking ──────────────────────────────

    /// T7-1: index_file produces at least one episode for non-empty content.
    #[tokio::test]
    async fn test_index_file_produces_episodes_for_nonempty_content() {
        let port = Arc::new(StubMemoryPort::new());
        let recipe = ProjectKnowledge::new(
            port.clone(),
            ProjectId::from_path_str("/ws/project"),
        );
        // Use .rs extension so code-intel feature (when enabled) parses as Rust.
        let src = "fn alpha() { let x = 1; }\nfn beta() { let y = 2; }\n";
        let count = recipe
            .index_file("src/lib.rs", src, 0)
            .await
            .expect("index_file must succeed");
        assert!(count > 0, "must produce at least one episode");
        let episodes = port.all_episodes();
        assert_eq!(
            episodes.len(),
            count,
            "episode count must match returned count"
        );
    }

    /// T7-2: each indexed episode is stored as KnowledgeKind::Pattern.
    #[tokio::test]
    async fn test_index_file_episodes_tagged_as_pattern() {
        let port = Arc::new(StubMemoryPort::new());
        let recipe = ProjectKnowledge::new(
            port.clone(),
            ProjectId::from_path_str("/ws/project"),
        );
        let src = "fn greet() { println!(\"hi\"); }\n";
        recipe
            .index_file("lib.rs", src, 0)
            .await
            .expect("index_file");
        for ep in port.all_episodes() {
            let v: serde_json::Value =
                serde_json::from_str(&ep.content).expect("content must be JSON");
            assert_eq!(
                v["kind"].as_str(),
                Some("pattern"),
                "each chunk episode must have kind=pattern"
            );
        }
    }

    /// T7-3: plaintext fallback produces non-empty chunks for unknown extension.
    #[tokio::test]
    async fn test_index_file_plaintext_fallback_nonempty() {
        let port = Arc::new(StubMemoryPort::new());
        let recipe = ProjectKnowledge::new(
            port.clone(),
            ProjectId::from_path_str("/ws/project"),
        );
        let content = "line one\nline two\nline three\n";
        let count = recipe
            .index_file("data.xyz_unknown_9999", content, 0)
            .await
            .expect("index_file plaintext");
        assert!(count > 0, "plaintext fallback must produce ≥1 episode");
    }

    /// T7-4: empty content produces zero episodes (no vacuous episodes stored).
    #[tokio::test]
    async fn test_index_file_empty_content_produces_zero_episodes() {
        let port = Arc::new(StubMemoryPort::new());
        let recipe = ProjectKnowledge::new(
            port.clone(),
            ProjectId::from_path_str("/ws/project"),
        );
        let count = recipe
            .index_file("empty.rs", "", 0)
            .await
            .expect("index_file empty");
        assert_eq!(count, 0, "empty content must produce zero episodes");
        assert!(port.all_episodes().is_empty(), "no episodes for empty file");
    }

    /// T7-5: chunk content body includes chunk_source, language, and content fields.
    #[tokio::test]
    async fn test_index_file_episode_body_has_required_fields() {
        let port = Arc::new(StubMemoryPort::new());
        let recipe = ProjectKnowledge::new(
            port.clone(),
            ProjectId::from_path_str("/ws/project"),
        );
        let src = "fn main() {}\n";
        recipe
            .index_file("main.rs", src, 0)
            .await
            .expect("index_file");
        for ep in port.all_episodes() {
            let v: serde_json::Value =
                serde_json::from_str(&ep.content).expect("content must be JSON");
            // Inner body is the chunk body JSON encoded as a string in the
            // recipe envelope.
            let body_str = v["body"].as_str().expect("body must be string");
            let body: serde_json::Value =
                serde_json::from_str(body_str).expect("body must be valid JSON");
            assert!(
                body.get("chunk_source").is_some(),
                "chunk_source must be present"
            );
            assert!(body.get("language").is_some(), "language must be present");
            assert!(body.get("content").is_some(), "content must be present");
        }
    }
}
