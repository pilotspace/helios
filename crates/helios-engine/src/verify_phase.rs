//! Verify-phase driver (ENG-05 / CONTEXT D-22).
//!
//! Runs the [`Verifier`] after every Act step, persists the produced
//! [`VerifyReport`] as an [`AgentEvent::VerifyResult`] through the
//! [`MemoryPort`], and returns the [`VerifyOutcome`] for the Reflect phase
//! to branch on.

use helios_core::error::HeliosResult;
use helios_core::event::AgentEvent;
use helios_core::id::{ConversationId, SessionId};
use helios_core::plan::PlanStep;
use helios_core::traits::{MemoryPort, Verifier};
use helios_core::verify::{VerifyArtifacts, VerifyOutcome};

/// Run the verifier against the Act step's artifacts and project the report
/// through the memory port.
///
/// # Errors
///
/// - Any error surfaced by [`Verifier::verify`].
/// - Any error surfaced by [`MemoryPort::project_by_conversation`].
pub async fn verify_phase<V, Mem>(
    verifier: &V,
    memory: &Mem,
    session_id: SessionId,
    conversation_id: ConversationId,
    step: &PlanStep,
    artifacts: &VerifyArtifacts,
) -> HeliosResult<VerifyOutcome>
where
    V: Verifier,
    Mem: MemoryPort,
{
    let outcome = verifier.verify(step, artifacts).await?;
    // Project the report (when present) so downstream consumers see the
    // Verify outcome on the AgentEvent stream. `Error` variant carries no
    // `VerifyReport`, so nothing to project.
    if let Some(report) = match &outcome {
        VerifyOutcome::Pass(r) | VerifyOutcome::Fail(r) => Some(r.clone()),
        VerifyOutcome::Error { .. } => None,
    } {
        memory
            .project_by_conversation(
                session_id,
                conversation_id,
                &AgentEvent::VerifyResult(report),
            )
            .await?;
    }
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::verify_phase;
    use crate::testing::{MockVerifier, NoopMemory};
    use helios_core::id::{ConversationId, HlcStamp, PlanNodeId, SessionId, VerifyReportId};
    use helios_core::plan::{PlanStep, PlanStepStatus};
    use helios_core::verify::{VerifyArtifacts, VerifyOutcome, VerifyReport};

    fn sample_step() -> PlanStep {
        PlanStep {
            id: PlanNodeId::new(),
            parent: None,
            summary: "t".into(),
            detail: None,
            status: PlanStepStatus::InProgress,
        }
    }

    #[tokio::test]
    async fn verify_phase_returns_pass_and_projects() {
        let v = MockVerifier::always_pass();
        let mem = NoopMemory;
        let out = verify_phase(
            &v,
            &mem,
            SessionId::new(),
            ConversationId::new_single_session(),
            &sample_step(),
            &VerifyArtifacts::default(),
        )
        .await
        .expect("verify ok");
        assert!(matches!(out, VerifyOutcome::Pass(_)));
    }

    #[tokio::test]
    async fn verify_phase_error_variant_skips_projection() {
        let v = MockVerifier::scripted(vec![VerifyOutcome::Error {
            reason: "nope".into(),
        }]);
        let mem = NoopMemory;
        let out = verify_phase(
            &v,
            &mem,
            SessionId::new(),
            ConversationId::new_single_session(),
            &sample_step(),
            &VerifyArtifacts::default(),
        )
        .await
        .expect("verify ok");
        assert!(matches!(out, VerifyOutcome::Error { .. }));
    }

    #[tokio::test]
    async fn verify_phase_fail_path_also_projects() {
        let fail = VerifyOutcome::Fail(VerifyReport {
            id: VerifyReportId::new(),
            step_id: PlanNodeId::new(),
            passed: false,
            passed_count: 0,
            failed_count: 1,
            skipped_count: 0,
            failure_excerpts: vec!["boom".into()],
            duration_ms: 1,
            hlc: HlcStamp::from_parts(0, 0, 0),
            signals: vec![],
        });
        let v = MockVerifier::scripted(vec![fail]);
        let mem = NoopMemory;
        let out = verify_phase(
            &v,
            &mem,
            SessionId::new(),
            ConversationId::new_single_session(),
            &sample_step(),
            &VerifyArtifacts::default(),
        )
        .await
        .expect("verify ok");
        assert!(matches!(out, VerifyOutcome::Fail(_)));
    }
}
