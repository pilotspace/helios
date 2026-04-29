//! `EvalRunner::replay` — read-only bi-temporal historical diff via
//! [`MemoryPort::as_of`] (EVAL-04).
//!
//! The replay surface is deliberately read-only: it does NOT re-invoke the
//! engine loop. It reads historical episodes at a user-supplied HLC and
//! emits a [`ReplayReport`] summarizing what the agent's view of the session
//! looked like at that moment.
//!
//! Exact re-execution from a scorecard (EVAL-06) is a separate code path:
//! [`from_scorecard`] extracts `(seed, ModelSpec)` so the caller can build a
//! fresh runner and re-run the suite.

use std::path::Path;
use std::sync::Arc;

use helios_core::id::{ConversationId, HlcStamp, SessionId};
use helios_core::memory::Episode;
use helios_core::model::ModelSpec;
use helios_core::traits::{
    Dispatcher, EventSink, HookEngine, MemoryPort, Model, Policy, Sandbox, Verifier,
};
use serde::{Deserialize, Serialize};

use crate::{EvalError, EvalResult, EvalRunner, Scorecard};

/// Summary of a replay read. Serializable so the binary can emit it as
/// JSON; `Debug + PartialEq` for unit-test assertions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReplayReport {
    /// Session that was replayed.
    pub sid: SessionId,
    /// HLC used as the `as_of` bound.
    pub as_of_hlc: HlcStamp,
    /// Count of episodes visible at or before `as_of_hlc`.
    pub episode_count: usize,
    /// Task id whose row in the scorecard matched `sid`, if any.
    pub task_id: Option<String>,
    /// Free-form summary string — `"<count> episodes at or before <hlc>"`.
    pub diff_summary: String,
}

impl ReplayReport {
    /// Build a report from a historical-episodes vector + the scorecard row
    /// providing the task-id context.
    #[must_use]
    pub fn from_episodes(
        episodes: &[Episode],
        scorecard: &Scorecard,
        sid: SessionId,
        as_of: HlcStamp,
    ) -> Self {
        let task_id = scorecard
            .per_task
            .iter()
            .find(|t| t.sid == sid)
            .map(|t| t.task_id.clone());
        let diff_summary = format!("{} episodes at or before {as_of}", episodes.len());
        Self {
            sid,
            as_of_hlc: as_of,
            episode_count: episodes.len(),
            task_id,
            diff_summary,
        }
    }
}

impl<M, D, P, H, Mem, V, E, Sb> EvalRunner<M, D, P, H, Mem, V, E, Sb>
where
    M: Model,
    D: Dispatcher,
    P: Policy,
    H: HookEngine,
    Mem: MemoryPort,
    V: Verifier,
    E: EventSink,
    Sb: Sandbox,
{
    /// Read-only historical diff via [`MemoryPort::as_of_by_conversation`] (EVAL-04).
    ///
    /// Reads the scorecard from `scorecard_path`, finds the row whose `sid`
    /// matches `sid`, calls `memory.as_of_by_conversation(cid, hlc)` where `hlc` is
    /// either the caller-supplied `as_of` or — when `None` — the row's `end_hlc`,
    /// and emits a [`ReplayReport`].
    ///
    /// # Errors
    ///
    /// - [`EvalError::Io`] — scorecard file cannot be read.
    /// - [`EvalError::DatasetParse`] — scorecard file is not valid JSON.
    /// - [`EvalError::SessionNotInScorecard`] — the supplied `sid` does not
    ///   appear in `scorecard.per_task`.
    /// - [`EvalError::Engine`] — underlying memory port failure.
    pub async fn replay(
        &self,
        scorecard_path: &Path,
        sid: SessionId,
        as_of: Option<HlcStamp>,
    ) -> EvalResult<ReplayReport> {
        let bytes = std::fs::read(scorecard_path).map_err(EvalError::from)?;
        let scorecard: Scorecard = serde_json::from_slice(&bytes).map_err(EvalError::from)?;
        let task = scorecard
            .per_task
            .iter()
            .find(|t| t.sid == sid)
            .ok_or(EvalError::SessionNotInScorecard(sid))?;
        let hlc = as_of.unwrap_or(task.end_hlc);
        // Use a single-session ConversationId derived from the SessionId for
        // replay reads — this is a read-only historical query.
        let cid = ConversationId::new_single_session();
        let episodes = self
            .memory_arc()
            .as_of_by_conversation(cid, hlc)
            .await
            .map_err(EvalError::from)?;
        Ok(ReplayReport::from_episodes(&episodes, &scorecard, sid, hlc))
    }
}

/// Reconstruct `(rng_seed, ModelSpec)` from a scorecard JSON file on disk.
///
/// Used by the exact re-execution path (EVAL-06): the caller reads these
/// back and builds a fresh [`EvalRunner`] with the same seed + model,
/// producing a deterministic re-run provided the other fingerprinted
/// dependencies (Lunaris SHA, Helios git SHA) match.
///
/// # Errors
///
/// - [`EvalError::Io`] — scorecard file cannot be read.
/// - [`EvalError::DatasetParse`] — scorecard file is not valid JSON.
pub fn from_scorecard(path: &Path) -> EvalResult<(u64, ModelSpec)> {
    let bytes = std::fs::read(path).map_err(EvalError::from)?;
    let scorecard: Scorecard = serde_json::from_slice(&bytes).map_err(EvalError::from)?;
    Ok((
        scorecard.reproducibility.rng_seed,
        scorecard.reproducibility.model,
    ))
}

// Type-parameter pin so the free-standing helper below stays linked to the
// crate's trait surface even under dead-code analysis.
#[allow(dead_code)]
fn _pin_memory_port<Mem: MemoryPort>() -> Option<Arc<Mem>> {
    None
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;

    use helios_core::event::AgentEvent;
    use helios_core::id::{HlcStamp, PlanNodeId, SessionId};
    use helios_core::model::{ModelSpec, Provider};
    use helios_core::traits::MemoryPort;
    use helios_engine::testing::{
        MockDispatcher, MockDispatcherConfig, MockModel, MockSandbox, MockVerifier, NoopHookEngine,
        NoopPolicy, NullSinkLocal,
    };
    use helios_memory::InMemoryPort;
    use tokio_util::sync::CancellationToken;

    use super::{ReplayReport, from_scorecard};
    use crate::runner::EvalRunner;
    use crate::scorecard::{AggregateScore, CostBreakdown, Scorecard};
    use crate::{Contamination, Reproducibility, TaskScore};

    fn mock_spec() -> ModelSpec {
        ModelSpec::Single {
            provider: Provider::Mock,
            name: "mock".into(),
            version: None,
        }
    }

    fn plan_event() -> AgentEvent {
        AgentEvent::PlanStep {
            node_id: PlanNodeId::new(),
            summary: "replay-test event".into(),
            parent: None,
        }
    }

    fn fixture_scorecard(sid: SessionId, end_hlc: HlcStamp) -> Scorecard {
        Scorecard {
            suite: "mock".into(),
            reproducibility: Reproducibility::new_for_test(1729, mock_spec()),
            aggregate: AggregateScore {
                total: 1,
                passed: 1,
                pass_rate: 1.0,
                cost: CostBreakdown::zero(),
            },
            per_task: vec![TaskScore {
                task_id: "replay__1".into(),
                sid,
                start_hlc: HlcStamp::ZERO,
                end_hlc,
                passed: true,
                cost: CostBreakdown::zero(),
                contamination: Contamination::low("synthetic"),
                tb2_image_digest: None,
            }],
        }
    }

    #[tokio::test]
    async fn roundtrip_via_as_of() {
        let port = Arc::new(InMemoryPort::new());
        let sid = SessionId::new();

        // Ingest 5 episodes at monotonic HLCs (counter advances per project).
        let cid = helios_core::id::ConversationId::new_single_session();
        for _ in 0..5 {
            port.project_by_conversation(sid, cid, &plan_event())
                .await
                .expect("project");
        }
        // Recall to discover the stamps — sorted descending so all[2] is the
        // 3rd-most-recent (index-from-end of 3).
        let all = port
            .recall(helios_core::memory::RecallQuery {
                session_id: sid,
                query: String::new(),
                top_k: 10,
                filter: None,
                as_of: None,
                conversation_id: None,
            })
            .await
            .expect("recall");
        assert_eq!(all.len(), 5);
        // `all[2]` — middle episode; as_of at its HLC returns 3 episodes
        // (the middle and the two older ones).
        let middle_hlc = all[2].hlc;

        // Write a scorecard with the `sid` bound to a task id.
        let scorecard = fixture_scorecard(sid, middle_hlc);
        let dir = tempfile::tempdir().expect("tmp");
        let path = dir.path().join("scorecard.json");
        std::fs::write(&path, scorecard.to_json().expect("json")).expect("write");

        let runner = EvalRunner::new(
            Arc::new(MockModel::end_turn_immediately()),
            Arc::new(MockDispatcher::new(MockDispatcherConfig::default())),
            Arc::new(NoopPolicy),
            Arc::new(NoopHookEngine),
            port.clone(),
            Arc::new(MockVerifier::always_pass()),
            Arc::new(NullSinkLocal),
            Arc::new(MockSandbox::noop()),
            CancellationToken::new(),
            Some(1729),
            mock_spec(),
            PathBuf::from(dir.path()),
        );

        let report = runner
            .replay(&path, sid, Some(middle_hlc))
            .await
            .expect("replay");
        assert_eq!(report.episode_count, 3, "expected 3 episodes ≤ middle hlc");
        assert_eq!(report.task_id.as_deref(), Some("replay__1"));
        assert_eq!(report.as_of_hlc, middle_hlc);
    }

    #[test]
    fn from_scorecard_rebuilds_runner_inputs() {
        let sid = SessionId::new();
        let scorecard = fixture_scorecard(sid, HlcStamp::from_parts(42, 0, 0));
        let dir = tempfile::tempdir().expect("tmp");
        let path = dir.path().join("scorecard.json");
        std::fs::write(&path, scorecard.to_json().expect("json")).expect("write");

        let (seed, model) = from_scorecard(&path).expect("from_scorecard");
        assert_eq!(seed, 1729);
        assert_eq!(model, mock_spec());
    }

    #[test]
    fn replay_report_serde_roundtrip() {
        let sid = SessionId::new();
        let r = ReplayReport {
            sid,
            as_of_hlc: HlcStamp::from_parts(10, 0, 0),
            episode_count: 3,
            task_id: Some("t1".into()),
            diff_summary: "3 episodes at or before hlc(10,0,0)".into(),
        };
        let j = serde_json::to_string(&r).expect("ser");
        let back: ReplayReport = serde_json::from_str(&j).expect("de");
        assert_eq!(r, back);
    }
}
