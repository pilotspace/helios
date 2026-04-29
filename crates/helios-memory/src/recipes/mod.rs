//! Memory recipes — higher-level patterns built on top of [`MemoryPort`].
//!
//! Each recipe is a thin stateless coordinator that encodes domain semantics
//! into `Episode.metadata` and uses `MemoryPort` as the storage layer.
//!
//! # Implemented recipes
//!
//! - [`episodic_log`] — append-only phase-transition log with RRF hybrid
//!   recall, scoped by [`ConversationId`] (REC-01, Phase 17b T2).
//!
//! - [`conversation_digest`] — compaction-ready digest over conversation
//!   ranges (REC-02, Phase 17b T3).
//!
//! - [`artifact_history`] — artifact (file) version index across a project
//!   (REC-03, Phase 17b T4).
//!
//! - [`project_knowledge`] — cross-conversation project-scoped knowledge
//!   graph: conventions, patterns, decisions, glossary, caveats
//!   (REC-04, Phase 17b T5).
//!
//! [`MemoryPort`]: helios_core::traits::MemoryPort
//! [`ConversationId`]: helios_core::id::ConversationId

pub mod artifact_history;
pub mod compact_command;
pub mod conversation_digest;
pub mod cross_session_recall;
pub mod episodic_log;
pub mod error_patterns;
pub mod project_knowledge;
pub mod semantic_facts;
pub mod skill_memory;
pub mod tool_outcomes;
pub mod user_preferences;
