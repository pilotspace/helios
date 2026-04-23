//! Integration tests for `TerminalBypassConsent` + `VerifyTrackerSink`.

use helios_cli::consent::TerminalBypassConsent;
use helios_cli::verify_tracker::VerifyTrackerSink;
use helios_core::event::AgentEvent;
use helios_core::id::{HlcStamp, PlanNodeId, VerifyReportId};
use helios_core::traits::EventSink;
use helios_core::verify::VerifyReport;
use helios_sandbox::consent::BypassConsent;
use helios_sandbox::unavailable::SandboxUnavailable;

fn verify_report(passed: bool) -> VerifyReport {
    VerifyReport {
        id: VerifyReportId::new(),
        step_id: PlanNodeId::new(),
        passed,
        passed_count: if passed { 3 } else { 0 },
        failed_count: if passed { 0 } else { 1 },
        skipped_count: 0,
        failure_excerpts: vec![],
        duration_ms: 7,
        hlc: HlcStamp::from_parts(1, 0, 0),
        signals: vec![],
    }
}

#[tokio::test]
async fn terminal_consent_denies_when_stdin_not_tty() {
    // Under `cargo test`, stdin is never a TTY — the impl returns `false`
    // immediately (CLI-04 headless-deny contract).
    let consent = TerminalBypassConsent;
    let reason = SandboxUnavailable::new("kvm-unavailable", "linux-x86_64", Some(false));
    assert!(!consent.ask(&reason).await);
}

#[test]
fn terminal_consent_is_send_sync_static() {
    fn assert_send_sync_static<T: Send + Sync + 'static>() {}
    assert_send_sync_static::<TerminalBypassConsent>();
}

#[tokio::test]
async fn tracker_records_fail_verdict() {
    let sink = VerifyTrackerSink::new();
    sink.emit(AgentEvent::VerifyResult(verify_report(false)))
        .await;
    assert!(sink.snapshot().last_verify_failed);
}

#[tokio::test]
async fn tracker_records_pass_verdict() {
    let sink = VerifyTrackerSink::new();
    sink.emit(AgentEvent::VerifyResult(verify_report(true)))
        .await;
    assert!(!sink.snapshot().last_verify_failed);
}

#[tokio::test]
async fn tracker_ignores_non_verify_events() {
    let sink = VerifyTrackerSink::new();
    // Seed with a failing verdict so we can observe that unrelated events
    // do not disturb it.
    sink.emit(AgentEvent::VerifyResult(verify_report(false)))
        .await;
    sink.emit(AgentEvent::UserPrompt {
        text: "hello".into(),
    })
    .await;
    sink.emit(AgentEvent::SessionCancelled).await;
    assert!(sink.snapshot().last_verify_failed);
}
