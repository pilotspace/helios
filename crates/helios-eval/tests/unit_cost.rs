//! Plan 07-00 Task 3 RED tests — exercise CostTracker + CostTrackerSink
//! surfaces. Compiles once Task 3's GREEN step replaces the stub body of
//! `src/cost.rs` with the real struct.

use std::sync::Arc;

use helios_core::event::{AgentEvent, AssistantMessage};
use helios_core::id::{MessageId, SessionId};
use helios_core::model::{ModelSpec, Provider, StopReason, TokenUsage};
use helios_core::traits::{ApprovalPrompt, ApprovalResponse, EventSink};
use helios_eval::{CostTracker, CostTrackerSink};

fn anth_opus() -> ModelSpec {
    ModelSpec::Single {
        provider: Provider::Anthropic,
        name: "claude-opus-4-7".into(),
        version: None,
    }
}

fn anth_haiku() -> ModelSpec {
    ModelSpec::Single {
        provider: Provider::Anthropic,
        name: "claude-haiku-4-5-20251001".into(),
        version: None,
    }
}

fn oai_unknown() -> ModelSpec {
    ModelSpec::Single {
        provider: Provider::OpenAI,
        name: "gpt-who-knows".into(),
        version: None,
    }
}

fn usage(prompt: u32, completion: u32) -> TokenUsage {
    TokenUsage {
        prompt_tokens: prompt,
        completion_tokens: completion,
        cache_read_tokens: 0,
        cache_creation_tokens: 0,
    }
}

#[test]
fn tracker_accumulates_per_model() {
    let t = CostTracker::new(anth_opus());
    let sid_a = SessionId::new();
    let sid_b = SessionId::new();

    t.record(sid_a, anth_opus(), &usage(100, 50));
    t.record(sid_a, anth_haiku(), &usage(200, 100));
    t.record(sid_b, anth_opus(), &usage(400, 200));

    let a = t.snapshot_for_session(sid_a);
    assert_eq!(a.prompt_tokens, 300, "sid_a prompt total");
    assert_eq!(a.completion_tokens, 150, "sid_a completion total");

    let b = t.snapshot_for_session(sid_b);
    assert_eq!(b.prompt_tokens, 400);

    let agg = t.snapshot_aggregate();
    assert_eq!(agg.prompt_tokens, 700, "aggregate prompt total");
    assert_eq!(agg.completion_tokens, 350, "aggregate completion total");
}

#[test]
fn usd_computes_from_pricing_table() {
    // Opus 4.7: 15.00 USD / M prompt, 75.00 USD / M completion.
    // 1M prompt + 500k completion → 15.0 + 37.5 = 52.5 USD.
    let t = CostTracker::new(anth_opus());
    let sid = SessionId::new();
    t.record(sid, anth_opus(), &usage(1_000_000, 500_000));
    let c = t.snapshot_for_session(sid);
    let usd = c.usd_total.expect("known model must yield Some USD");
    assert!(
        (usd - 52.5).abs() < 1e-6,
        "expected $52.50 for 1M+500k opus-4-7 tokens, got {usd}"
    );

    // Unknown model collapses usd_total to None.
    let t2 = CostTracker::new(oai_unknown());
    t2.record(sid, oai_unknown(), &usage(1000, 500));
    let c2 = t2.snapshot_for_session(sid);
    assert!(
        c2.usd_total.is_none(),
        "unknown pricing must yield None, got {:?}",
        c2.usd_total
    );
}

// --- Sink chain-of-responsibility test: forwards events verbatim and
// records usage. ---

#[derive(Default)]
struct RecordingSink {
    events: parking_lot::Mutex<Vec<AgentEvent>>,
}

#[async_trait::async_trait]
impl EventSink for RecordingSink {
    async fn emit(&self, ev: AgentEvent) {
        self.events.lock().push(ev);
    }
    async fn ask_user(&self, _prompt: ApprovalPrompt<'_>) -> ApprovalResponse {
        ApprovalResponse::Deny
    }
}

#[tokio::test]
async fn sink_records_and_forwards_token_events() {
    let tracker = Arc::new(CostTracker::new(anth_opus()));
    let inner = Arc::new(RecordingSink::default());
    let sid = SessionId::new();
    let sink = CostTrackerSink::new(tracker.clone(), inner.clone(), sid, anth_opus());

    sink.emit(AgentEvent::AssistantMessage(AssistantMessage {
        id: MessageId::new(),
        model: "claude-opus-4-7".into(),
        content: vec![],
        stop_reason: Some(StopReason::EndTurn),
        usage: Some(usage(100, 50)),
    }))
    .await;
    sink.emit(AgentEvent::SessionFinished {
        usage: usage(10, 5),
    })
    .await;

    let c = tracker.snapshot_for_session(sid);
    assert_eq!(
        c.prompt_tokens, 110,
        "sink must sum AssistantMessage + SessionFinished"
    );
    assert_eq!(c.completion_tokens, 55);

    // Forwards to inner.
    assert_eq!(
        inner.events.lock().len(),
        2,
        "sink must forward every event"
    );
}
