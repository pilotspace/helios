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
//! [`MemoryPort`]: helios_core::traits::MemoryPort
//! [`ConversationId`]: helios_core::id::ConversationId

pub mod episodic_log;
