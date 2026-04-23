//! `VerifyTrackerSink` — observes [`AgentEvent::VerifyResult`] to let the
//! CLI disambiguate exit code 4 (`MaxTurns` with no verify context) from
//! exit code 5 (`MaxTurns` with the most-recent verdict = Fail).
//!
//! The tracker only remembers the **last** verdict plus an advisory
//! "exhausted" flag. The sink is added alongside the user-facing sinks
//! inside `FanOutSink` (wired in 08-01) so it never mutates whatever the
//! user sees on stdout.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use helios_core::event::AgentEvent;
use helios_core::traits::{ApprovalPrompt, ApprovalResponse, EventSink};

use crate::exit::VerifyTrackerSnapshot;

/// CLI-side sink that remembers the most recent [`AgentEvent::VerifyResult`]
/// verdict (pass / fail) and exposes it as a [`VerifyTrackerSnapshot`].
///
/// Cloning the sink is cheap — internal state is `Arc<AtomicBool>` so
/// multiple references share the same cell.
#[derive(Clone, Debug, Default)]
pub struct VerifyTrackerSink {
    last_failed: Arc<AtomicBool>,
    exhausted: Arc<AtomicBool>,
}

impl VerifyTrackerSink {
    /// Build a fresh sink with both flags cleared.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Snapshot the current flag state for the exit-code mapper.
    #[must_use]
    pub fn snapshot(&self) -> VerifyTrackerSnapshot {
        VerifyTrackerSnapshot {
            last_verify_failed: self.last_failed.load(Ordering::Relaxed),
            verify_exhausted: self.exhausted.load(Ordering::Relaxed),
        }
    }

    /// Mark the verify budget as exhausted (advisory — read by the exit
    /// mapper when `MaxTurns` fires). Exposed so later waves can call this
    /// from the engine-driving runner when they detect "last N verifies
    /// failed" without threading a new error variant through `helios-core`.
    pub fn mark_exhausted(&self) {
        self.exhausted.store(true, Ordering::Relaxed);
    }
}

#[async_trait]
impl EventSink for VerifyTrackerSink {
    async fn emit(&self, ev: AgentEvent) {
        if let AgentEvent::VerifyResult(report) = ev {
            self.last_failed.store(!report.passed, Ordering::Relaxed);
        }
    }

    /// Non-interactive sink: deny every approval prompt. Matches the
    /// `StreamJsonSink` / `BufferedJsonSink` posture per `EventSink` docs.
    async fn ask_user(&self, _prompt: ApprovalPrompt<'_>) -> ApprovalResponse {
        ApprovalResponse::Deny
    }
}

#[cfg(test)]
mod tests {
    use super::VerifyTrackerSink;
    use helios_core::event::AgentEvent;
    use helios_core::id::{HlcStamp, PlanNodeId, VerifyReportId};
    use helios_core::traits::EventSink;
    use helios_core::verify::VerifyReport;

    fn report(passed: bool) -> VerifyReport {
        VerifyReport {
            id: VerifyReportId::new(),
            step_id: PlanNodeId::new(),
            passed,
            passed_count: if passed { 4 } else { 0 },
            failed_count: if passed { 0 } else { 2 },
            skipped_count: 0,
            failure_excerpts: vec![],
            duration_ms: 10,
            hlc: HlcStamp::from_parts(1, 0, 0),
            signals: vec![],
        }
    }

    #[tokio::test]
    async fn records_failing_verdict() {
        let sink = VerifyTrackerSink::new();
        sink.emit(AgentEvent::VerifyResult(report(false))).await;
        assert!(sink.snapshot().last_verify_failed);
        assert!(!sink.snapshot().verify_exhausted);
    }

    #[tokio::test]
    async fn records_passing_verdict() {
        let sink = VerifyTrackerSink::new();
        sink.emit(AgentEvent::VerifyResult(report(true))).await;
        assert!(!sink.snapshot().last_verify_failed);
    }

    #[tokio::test]
    async fn passing_after_failing_clears_flag() {
        let sink = VerifyTrackerSink::new();
        sink.emit(AgentEvent::VerifyResult(report(false))).await;
        assert!(sink.snapshot().last_verify_failed);
        sink.emit(AgentEvent::VerifyResult(report(true))).await;
        assert!(!sink.snapshot().last_verify_failed);
    }

    #[tokio::test]
    async fn ignores_non_verify_events() {
        let sink = VerifyTrackerSink::new();
        // Seed with a failing verdict so we can observe whether the
        // ignored event disturbs it.
        sink.emit(AgentEvent::VerifyResult(report(false))).await;
        sink.emit(AgentEvent::UserPrompt { text: "hi".into() })
            .await;
        sink.emit(AgentEvent::SessionCancelled).await;
        assert!(sink.snapshot().last_verify_failed);
    }

    #[test]
    fn mark_exhausted_flips_flag() {
        let sink = VerifyTrackerSink::new();
        assert!(!sink.snapshot().verify_exhausted);
        sink.mark_exhausted();
        assert!(sink.snapshot().verify_exhausted);
    }

    #[test]
    fn trait_object_safe() {
        let _: Box<dyn EventSink> = Box::new(VerifyTrackerSink::new());
    }
}
