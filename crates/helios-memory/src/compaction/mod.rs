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
//!
//! # Dynamic dispatch
//!
//! `Arc<dyn CompactionPolicy>` is the idiomatic way to hold a policy at the
//! engine layer.  [`ConversationCompactor`] implements this trait.

pub mod conversation;
pub mod extended;
pub mod long_act;
pub mod subagent;

pub use conversation::{CompactionResult, ConversationCompactor, ConversationState, Decision};
pub use extended::ExtendedCompactor;
pub use long_act::LongActCompactor;
pub use subagent::SubagentCompactor;

use helios_core::error::HeliosResult;

/// Compaction policy trait — inspect state and optionally fold episodes into a
/// digest.
///
/// Implementors must be `Send + Sync + 'static` so they can be held in an
/// `Arc<dyn CompactionPolicy>` and passed across async task boundaries.
///
/// # Protocol
///
/// ```ignore
/// let decision = policy.should_compact(&state);
/// if decision.should_run() {
///     let result = policy.apply(&state).await?;
///     // engine handles CompactionResult (audit, routing, etc.)
/// }
/// ```
#[async_trait::async_trait]
pub trait CompactionPolicy: Send + Sync + 'static {
    /// Inspect `state` and return a [`Decision`] indicating whether compaction
    /// should run and, if so, why.
    fn should_compact(&self, state: &ConversationState) -> Decision;

    /// Execute the compaction and return a [`CompactionResult`].
    ///
    /// Callers should gate on [`CompactionPolicy::should_compact`] returning
    /// [`Decision::should_run()`] before calling this method, but
    /// implementations must not panic when called unconditionally.
    ///
    /// # Errors
    ///
    /// Returns [`helios_core::error::HeliosError::Memory`] if the underlying
    /// port read or write fails.
    async fn apply(&self, state: &ConversationState) -> HeliosResult<CompactionResult>;
}
