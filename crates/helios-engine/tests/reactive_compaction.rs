//! W3 reactive-compaction regression tests.
//!
//! Verifies the `Streaming → Compacting → Streaming` edge + event ordering
//! + `preserved_segment_head` round-trip through `AgentEvent::Consolidated`.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use helios_core::error::HeliosResult;
use helios_core::event::{AgentEvent, StreamEvent};
use helios_core::id::{HlcStamp, SessionId};
use helios_core::memory::{CompactionReport, Episode, Lsn, RecallQuery, RetrievedEpisode};
use helios_core::model::{ModelSpec, Provider, StopReason};
use helios_core::session::Session;
use helios_core::traits::{
    ApprovalPrompt, ApprovalResponse, EventSink, MemoryPort, ScratchpadPort,
};
use helios_engine::AgentContext;
use helios_engine::run::run;
use helios_engine::testing::{
    MockDispatcher, MockDispatcherConfig, MockModel, MockSandbox, MockVerifier, NoopHookEngine,
    NoopPolicy, NoopScratchpad,
};
use std::path::PathBuf;
use tokio_util::sync::CancellationToken;

fn model_spec() -> ModelSpec {
    ModelSpec::Single {
        provider: Provider::Mock,
        name: "mock".into(),
        version: None,
    }
}

/// Memory port that returns a canned `CompactionReport` with a pinned
/// `preserved_segment_head` so the test can assert the HLC round-trips
/// through `AgentEvent::Consolidated`.
struct PinnedMemory {
    pinned_head: HlcStamp,
}

#[allow(deprecated)]
#[async_trait]
impl MemoryPort for PinnedMemory {
    async fn project_by_conversation(
        &self,
        _sid: SessionId,
        _cid: helios_core::id::ConversationId,
        _event: &AgentEvent,
    ) -> HeliosResult<Lsn> {
        Ok(Lsn::default())
    }
    async fn build_context_by_conversation(
        &self,
        _sid: SessionId,
        _cid: helios_core::id::ConversationId,
        _budget: u32,
    ) -> HeliosResult<Vec<RetrievedEpisode>> {
        Ok(Vec::new())
    }
    async fn compact_by_conversation(
        &self,
        _cid: helios_core::id::ConversationId,
    ) -> HeliosResult<CompactionReport> {
        Ok(CompactionReport {
            before_episode_count: 12,
            after_episode_count: 4,
            consolidated_fact_count: 8,
            tokens_saved: 3_200,
            preserved_segment_head: Some(self.pinned_head),
        })
    }
    async fn as_of_by_conversation(
        &self,
        _cid: helios_core::id::ConversationId,
        _hlc: HlcStamp,
    ) -> HeliosResult<Vec<Episode>> {
        Ok(Vec::new())
    }
    fn scratchpad_by_conversation(
        &self,
        _cid: helios_core::id::ConversationId,
    ) -> Arc<dyn ScratchpadPort> {
        Arc::new(NoopScratchpad)
    }
    async fn recall_by_conversation(
        &self,
        _cid: helios_core::id::ConversationId,
        _q: RecallQuery,
    ) -> HeliosResult<Vec<Episode>> {
        Ok(Vec::new())
    }
    async fn wait_for_compaction_by_conversation(
        &self,
        _cid: helios_core::id::ConversationId,
        _lsn: Lsn,
    ) -> HeliosResult<()> {
        // Weak fallback: single probe. This exercises the default bridge path.
        Ok(())
    }
    fn bridge_conversation_id(
        &self,
        _sid: SessionId,
    ) -> helios_core::id::ConversationId {
        helios_core::id::ConversationId::new_single_session()
    }
    async fn recall(&self, _q: RecallQuery) -> HeliosResult<Vec<Episode>> {
        Ok(Vec::new())
    }
    // Uses the deprecated default `wait_for_compaction` bridge —
    // that's the weak-fallback path we want to exercise.
}

/// Event sink that records every emitted event for ordering assertions.
#[derive(Default)]
struct RecordingSink {
    events: Mutex<Vec<AgentEvent>>,
}

#[async_trait]
impl EventSink for RecordingSink {
    async fn emit(&self, ev: AgentEvent) {
        self.events
            .lock()
            .expect("sink events mutex poisoned")
            .push(ev);
    }
    async fn ask_user(&self, _prompt: ApprovalPrompt<'_>) -> ApprovalResponse {
        ApprovalResponse::Deny
    }
}

fn max_tokens_then_end_turn_script() -> impl Fn() -> Vec<StreamEvent> + Send + Sync + 'static {
    // Two distinct turns' worth of stream scripts — MockModel invokes the
    // closure once per `stream` call. Use a counter to hand out different
    // scripts.
    let counter = Arc::new(std::sync::atomic::AtomicU32::new(0));
    move || {
        let c = counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if c == 0 {
            // First stream: provider hits MaxTokens with NO tool_use.
            vec![
                StreamEvent::MessageDelta {
                    stop_reason: Some(StopReason::MaxTokens),
                    usage: None,
                },
                StreamEvent::MessageStop,
            ]
        } else {
            // Resumed stream after compaction: clean EndTurn.
            vec![
                StreamEvent::MessageDelta {
                    stop_reason: Some(StopReason::EndTurn),
                    usage: None,
                },
                StreamEvent::MessageStop,
            ]
        }
    }
}

#[tokio::test]
async fn test_reactive_compaction_preserves_plan_phase_output() {
    // Pinned HLC round-trips through the report → CompactionResumed event
    // pair — the load-bearing ordering invariant for W3.
    let pinned_head = HlcStamp::from_parts(999_999, 7, 1);
    let sink = Arc::new(RecordingSink::default());
    let model = Arc::new(MockModel::from_script(max_tokens_then_end_turn_script()));
    let ctx = AgentContext::new(
        model,
        Arc::new(MockDispatcher::new(MockDispatcherConfig::default())),
        Arc::new(NoopPolicy),
        Arc::new(NoopHookEngine),
        Arc::new(PinnedMemory { pinned_head }),
        Arc::new(MockVerifier::always_pass()),
        sink.clone(),
        Arc::new(MockSandbox::noop()),
        CancellationToken::new(),
    );

    let sess = Session::new_solo(SessionId::new(), model_spec(), PathBuf::from("/tmp"));
    let outcome = run(sess, "hi".into(), &ctx).await.expect("run ok");
    let _ = outcome; // session finished; we care about the event trail below.

    let evs = sink.events.lock().expect("events").clone();
    // Locate the reactive-compaction triplet.
    let mut saw_started = false;
    let mut saw_consolidated_with_head = false;
    let mut saw_resumed = false;
    let mut order = Vec::new();
    for ev in &evs {
        match ev {
            AgentEvent::CompactionStarted { trigger } => {
                assert_eq!(trigger, "max_tokens");
                saw_started = true;
                order.push("started");
            },
            AgentEvent::Consolidated(report) => {
                assert_eq!(
                    report.preserved_segment_head,
                    Some(pinned_head),
                    "preserved_segment_head must round-trip through AgentEvent::Consolidated"
                );
                assert_eq!(report.consolidated_fact_count, 8);
                saw_consolidated_with_head = true;
                order.push("consolidated");
            },
            AgentEvent::CompactionResumed { .. } => {
                saw_resumed = true;
                order.push("resumed");
            },
            _ => {},
        }
    }
    assert!(saw_started, "CompactionStarted not emitted: {evs:?}");
    assert!(
        saw_consolidated_with_head,
        "Consolidated with preserved_segment_head not emitted: {evs:?}"
    );
    assert!(saw_resumed, "CompactionResumed not emitted: {evs:?}");
    assert_eq!(
        order,
        vec!["started", "consolidated", "resumed"],
        "events must arrive in Started → Consolidated → Resumed order"
    );
}

#[tokio::test]
async fn test_reactive_compaction_retry_cap_is_one_per_turn() {
    // Two MaxTokens in a row: after the single in-turn retry fires, if the
    // resumed stream ALSO reports MaxTokens the engine must fall through to
    // the outer MaxTokens branch (Compacting → finish_compact → Planning,
    // next turn) rather than recurse.
    let counter = Arc::new(std::sync::atomic::AtomicU32::new(0));
    let script = move || {
        let c = counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if c < 2 {
            vec![
                StreamEvent::MessageDelta {
                    stop_reason: Some(StopReason::MaxTokens),
                    usage: None,
                },
                StreamEvent::MessageStop,
            ]
        } else {
            vec![
                StreamEvent::MessageDelta {
                    stop_reason: Some(StopReason::EndTurn),
                    usage: None,
                },
                StreamEvent::MessageStop,
            ]
        }
    };
    let sink = Arc::new(RecordingSink::default());
    let model = Arc::new(MockModel::from_script(script));
    let mut ctx = AgentContext::new(
        model,
        Arc::new(MockDispatcher::new(MockDispatcherConfig::default())),
        Arc::new(NoopPolicy),
        Arc::new(NoopHookEngine),
        Arc::new(PinnedMemory {
            pinned_head: HlcStamp::from_parts(1, 0, 0),
        }),
        Arc::new(MockVerifier::always_pass()),
        sink.clone(),
        Arc::new(MockSandbox::noop()),
        CancellationToken::new(),
    );
    ctx.max_turns = 6;

    let sess = Session::new_solo(SessionId::new(), model_spec(), PathBuf::from("/tmp"));
    // Must terminate (not hang in a recursive in-turn retry loop).
    let _ = run(sess, "hi".into(), &ctx).await.expect("run ok");

    let evs = sink.events.lock().expect("events").clone();
    let started_count = evs
        .iter()
        .filter(|e| matches!(e, AgentEvent::CompactionStarted { .. }))
        .count();
    // Exactly one in-turn compaction per MaxTokens turn; two MaxTokens turns
    // yields two compactions, not an unbounded in-turn retry explosion.
    assert!(
        (1..=2).contains(&started_count),
        "retry cap violated — CompactionStarted fired {started_count} times, \
         expected 1 (single turn ran) or 2 (second turn re-compacted): {evs:?}"
    );
}
