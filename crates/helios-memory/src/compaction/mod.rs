//! Compaction policies — decide when to compact a conversation and how.
//!
//! Each policy implements [`CompactionPolicy`] which drives a two-step
//! protocol:
//!
//! 1. [`CompactionPolicy::should_compact`] — inspect [`ConversationState`] and
//!    return a [`Decision`].
//! 2. [`CompactionPolicy::apply`] — execute the compaction (writes a digest
//!    episode, returns a [`CompactionResult`] recording what was folded).
//!
//! # Policies
//!
//! - [`conversation`] — token-budget + turn-count trigger with pinned-set
//!   semantics (REC-06, Phase 17b T3).

pub mod conversation;

pub use conversation::ConversationCompactor;
