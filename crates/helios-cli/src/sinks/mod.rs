//! `AgentEvent` fan-out sinks.
//!
//! Wave 1 declares the four sink submodules so `lib.rs` + `sinks/mod.rs`
//! are locked after this plan. Wave 2 (plan 08-01) populates the sink
//! bodies + adds a `FanOutSink` helper type here (function-level only —
//! no new `pub mod` lines).

pub mod buffered;
pub mod ndjson;
pub mod pretty_text;
pub mod stream_json;

use std::sync::Arc;

use async_trait::async_trait;
use futures::future::join_all;
use helios_core::event::AgentEvent;
use helios_core::traits::{ApprovalPrompt, ApprovalResponse, EventSink};

/// Fan-out sink — dispatches every `emit` / `ask_user` to a vector of
/// child sinks concurrently.
///
/// Per RESEARCH §9: the engine takes ONE `EventSink`, but the CLI needs
/// to drive three (user-facing + `VerifyTrackerSink` + optional NDJSON
/// capture). `FanOutSink` composes them behind one `Arc<dyn EventSink>`
/// boundary.
///
/// `ask_user` semantics: deny-by-default. All built-in sinks
/// (`StreamJsonSink`, `BufferedJsonSink`, `PrettyTextSink`,
/// `VerifyTrackerSink`) return `false` from `ask_user`. The CLI layer
/// swaps in a dedicated interactive sink for TTY-mode prompts rather
/// than overloading fan-out semantics.
pub struct FanOutSink {
    children: Vec<Arc<dyn EventSink>>,
}

impl FanOutSink {
    /// Construct a fan-out over `children`. Order is preserved for
    /// debugging purposes but does not affect correctness.
    #[must_use]
    pub fn new(children: Vec<Arc<dyn EventSink>>) -> Self {
        Self { children }
    }

    /// Expose the underlying children count (tests).
    #[must_use]
    pub fn len(&self) -> usize {
        self.children.len()
    }

    /// `true` when no children are registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.children.is_empty()
    }
}

#[async_trait]
impl EventSink for FanOutSink {
    async fn emit(&self, ev: AgentEvent) {
        // Clone the event per child — `AgentEvent: Clone` is derived.
        // Total latency = max(children), not sum.
        let futs = self.children.iter().map(|c| {
            let ev = ev.clone();
            let c = Arc::clone(c);
            async move { c.emit(ev).await }
        });
        join_all(futs).await;
    }

    async fn ask_user(&self, _prompt: ApprovalPrompt<'_>) -> ApprovalResponse {
        // Deny-by-default. Interactive prompts are handled by a dedicated
        // sink outside the fan-out in the interactive runner.
        ApprovalResponse::Deny
    }
}

#[cfg(test)]
mod tests {
    use super::FanOutSink;
    use async_trait::async_trait;
    use helios_core::event::AgentEvent;
    use helios_core::traits::{ApprovalPrompt, ApprovalResponse, EventSink};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct CountingSink {
        count: Arc<AtomicUsize>,
    }

    #[async_trait]
    impl EventSink for CountingSink {
        async fn emit(&self, _ev: AgentEvent) {
            self.count.fetch_add(1, Ordering::SeqCst);
        }
        async fn ask_user(&self, _prompt: ApprovalPrompt<'_>) -> ApprovalResponse {
            ApprovalResponse::Deny
        }
    }

    #[tokio::test]
    async fn emit_routes_to_all_children() {
        let a = Arc::new(AtomicUsize::new(0));
        let b = Arc::new(AtomicUsize::new(0));
        let c = Arc::new(AtomicUsize::new(0));
        let fan = FanOutSink::new(vec![
            Arc::new(CountingSink {
                count: Arc::clone(&a),
            }),
            Arc::new(CountingSink {
                count: Arc::clone(&b),
            }),
            Arc::new(CountingSink {
                count: Arc::clone(&c),
            }),
        ]);
        fan.emit(AgentEvent::SessionCancelled).await;
        assert_eq!(a.load(Ordering::SeqCst), 1);
        assert_eq!(b.load(Ordering::SeqCst), 1);
        assert_eq!(c.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn empty_fanout_is_noop() {
        let fan = FanOutSink::new(vec![]);
        assert!(fan.is_empty());
        assert_eq!(fan.len(), 0);
        // emit on empty fan-out must not panic.
        fan.emit(AgentEvent::SessionCancelled).await;
    }
}
