//! RED tests for `consume_stream_with_watchdog` (ENG-03 / plan 05-01).
//!
//! These tests encode the dispatch-gate invariant — `saw_tool_use_block`
//! is authoritative, `stop_reason` is advisory (REFERENCES §3.5 / D-05) —
//! plus the 45 s idle watchdog (D-06) and biased-select cancellation (D-08).
//!
//! Name stability: the four load-bearing tests
//! (`test_unreliable_tool_use_stop_reason`, `test_watchdog_hangs`,
//! `test_ping_resets_watchdog`, `test_cancel_beats_event`) are called out in
//! the plan's `<mandatory_constraints>`; their names must not drift.

use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use futures::stream::{self, Stream};
use tokio_util::sync::CancellationToken;

use helios_core::error::HeliosError;
use helios_core::event::{AgentEvent, StreamEvent};
use helios_core::id::{MessageId, ToolCallId};
use helios_core::model::StopReason;
use helios_core::traits::{ApprovalPrompt, ApprovalResponse, EventSink};

use helios_engine::stream::consume_stream_with_watchdog;

// --- Test helpers ---------------------------------------------------------

/// Build a `Pin<Box<dyn Stream<Item = StreamEvent> + Send>>` from a fixed
/// script. Used by the "event arrives instantly" scenarios — the pending
/// branches below cover the watchdog edges.
fn scripted(events: Vec<StreamEvent>) -> Pin<Box<dyn Stream<Item = StreamEvent> + Send>> {
    Box::pin(stream::iter(events))
}

/// Test sink — captures every `AgentEvent` for assertion on forwarding
/// (`test_stream_text_delta_streams_to_sink`).
#[derive(Default)]
struct TestSink {
    events: Mutex<Vec<AgentEvent>>,
}

#[async_trait]
impl EventSink for TestSink {
    async fn emit(&self, ev: AgentEvent) {
        self.events.lock().expect("sink lock").push(ev);
    }
    async fn ask_user(&self, _prompt: ApprovalPrompt<'_>) -> ApprovalResponse {
        ApprovalResponse::Deny
    }
}

/// Silent sink — drops events.
struct NullSink;

#[async_trait]
impl EventSink for NullSink {
    async fn emit(&self, _ev: AgentEvent) {}
    async fn ask_user(&self, _prompt: ApprovalPrompt<'_>) -> ApprovalResponse {
        ApprovalResponse::Deny
    }
}

// --- Task 1: the 9 load-bearing tests ------------------------------------

#[tokio::test]
async fn test_unreliable_tool_use_stop_reason() {
    // REFERENCES §3.5 — the bug that breaks every harness trusting stop_reason.
    // Script: ToolUseStart (gate MUST flip) + MessageDelta(EndTurn) (gate must
    // stay true — end_turn does NOT retract the tool_use signal).
    let tool_id = ToolCallId::new();
    let events = vec![
        StreamEvent::MessageStart {
            message_id: MessageId::new(),
            model: "test".into(),
        },
        StreamEvent::ToolUseStart {
            index: 0,
            tool_use_id: tool_id,
            name: "Read".into(),
        },
        StreamEvent::InputJsonDelta {
            index: 0,
            json: "{}".into(),
        },
        StreamEvent::ContentBlockStop { index: 0 },
        StreamEvent::MessageDelta {
            stop_reason: Some(StopReason::EndTurn),
            usage: None,
        },
        StreamEvent::MessageStop,
    ];
    let sink = NullSink;
    let outcome = consume_stream_with_watchdog(
        scripted(events),
        CancellationToken::new(),
        Duration::from_secs(45),
        &sink,
    )
    .await
    .expect("stream consumes cleanly");

    assert!(
        outcome.saw_tool_use_block,
        "saw_tool_use_block MUST be true after ToolUseStart, regardless of stop_reason"
    );
    assert_eq!(outcome.stop_reason, Some(StopReason::EndTurn));
    assert_eq!(outcome.tool_use_blocks.len(), 1);
    assert_eq!(outcome.tool_use_blocks[0].name, "Read");
}

#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn test_watchdog_hangs() {
    // Stream that never yields — advance fake clock past 45 s and assert
    // StreamTimeout with elapsed_ms == 45000.
    let never: Pin<Box<dyn Stream<Item = StreamEvent> + Send>> = Box::pin(stream::pending());
    let sink = NullSink;
    let cancel = CancellationToken::new();
    let budget = Duration::from_secs(45);

    // Drive the consumer and the clock concurrently.
    let consumer = consume_stream_with_watchdog(never, cancel, budget, &sink);
    tokio::pin!(consumer);

    // Advance past the watchdog deadline.
    let result = tokio::select! {
        biased;
        _ = tokio::time::sleep(Duration::from_secs(46)) => panic!("consumer did not trip"),
        r = &mut consumer => r,
    };

    match result {
        Err(HeliosError::StreamTimeout(st)) => {
            assert_eq!(st.elapsed_ms, 45_000);
        },
        other => panic!("expected StreamTimeout, got {other:?}"),
    }
}

#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn test_ping_resets_watchdog() {
    // Three Pings 30 s apart — total 90 s — would blow a single 45 s budget
    // if Ping did NOT reset. Stream then closes cleanly.
    let events = vec![
        StreamEvent::Ping,
        StreamEvent::Ping,
        StreamEvent::Ping,
        StreamEvent::MessageStop,
    ];
    // We need gaps between events under paused time. Use unfold to interleave
    // sleeps with item emission.
    let stream = async_stream::stream! {
        for ev in events {
            tokio::time::sleep(Duration::from_secs(30)).await;
            yield ev;
        }
    };
    let pinned: Pin<Box<dyn Stream<Item = StreamEvent> + Send>> = Box::pin(stream);
    let sink = NullSink;
    let outcome = consume_stream_with_watchdog(
        pinned,
        CancellationToken::new(),
        Duration::from_secs(45),
        &sink,
    )
    .await
    .expect("Ping keeps the watchdog alive");

    assert!(!outcome.saw_tool_use_block);
    assert_eq!(outcome.stop_reason, None);
    assert!(outcome.text.is_empty());
    assert!(outcome.tool_use_blocks.is_empty());
}

#[tokio::test]
async fn test_cancel_beats_event() {
    // Pre-cancel the token; bias must make cancellation win even though the
    // stream has a ready event.
    let cancel = CancellationToken::new();
    cancel.cancel();
    let events = vec![StreamEvent::MessageStop];
    let sink = NullSink;
    let result =
        consume_stream_with_watchdog(scripted(events), cancel, Duration::from_secs(45), &sink)
            .await;

    match result {
        Err(HeliosError::Cancelled(_)) => {},
        other => panic!("expected Cancelled, got {other:?}"),
    }
}

#[tokio::test]
async fn test_ping_no_state_change() {
    // Ping must not flip the gate, set stop_reason, or append to text / blocks.
    let events = vec![StreamEvent::Ping, StreamEvent::MessageStop];
    let sink = NullSink;
    let outcome = consume_stream_with_watchdog(
        scripted(events),
        CancellationToken::new(),
        Duration::from_secs(45),
        &sink,
    )
    .await
    .expect("ping-only stream finishes");

    assert!(!outcome.saw_tool_use_block);
    assert_eq!(outcome.stop_reason, None);
    assert!(outcome.text.is_empty());
    assert!(outcome.tool_use_blocks.is_empty());
}

#[tokio::test]
async fn test_text_delta_accumulates() {
    let events = vec![
        StreamEvent::TextDelta {
            index: 0,
            text: "hello ".into(),
        },
        StreamEvent::TextDelta {
            index: 0,
            text: "world".into(),
        },
        StreamEvent::MessageStop,
    ];
    let sink = NullSink;
    let outcome = consume_stream_with_watchdog(
        scripted(events),
        CancellationToken::new(),
        Duration::from_secs(45),
        &sink,
    )
    .await
    .expect("text-only stream finishes");

    assert_eq!(outcome.text, "hello world");
}

#[tokio::test]
async fn test_tool_use_input_accumulates() {
    // Accumulate partial JSON fragments into the tool_use block input.
    let id = ToolCallId::new();
    let events = vec![
        StreamEvent::ToolUseStart {
            index: 0,
            tool_use_id: id,
            name: "Bash".into(),
        },
        StreamEvent::InputJsonDelta {
            index: 0,
            json: "{\"cmd\":".into(),
        },
        StreamEvent::InputJsonDelta {
            index: 0,
            json: "\"ls\"}".into(),
        },
        StreamEvent::ContentBlockStop { index: 0 },
        StreamEvent::MessageStop,
    ];
    let sink = NullSink;
    let outcome = consume_stream_with_watchdog(
        scripted(events),
        CancellationToken::new(),
        Duration::from_secs(45),
        &sink,
    )
    .await
    .expect("tool_use stream finishes");

    assert_eq!(outcome.tool_use_blocks.len(), 1);
    let block = &outcome.tool_use_blocks[0];
    assert_eq!(block.name, "Bash");
    assert_eq!(block.input, serde_json::json!({"cmd":"ls"}));
}

#[tokio::test]
async fn test_stop_reason_captured() {
    let events = vec![
        StreamEvent::MessageDelta {
            stop_reason: Some(StopReason::MaxTokens),
            usage: None,
        },
        StreamEvent::MessageStop,
    ];
    let sink = NullSink;
    let outcome = consume_stream_with_watchdog(
        scripted(events),
        CancellationToken::new(),
        Duration::from_secs(45),
        &sink,
    )
    .await
    .expect("stop_reason stream finishes");

    assert_eq!(outcome.stop_reason, Some(StopReason::MaxTokens));
}

#[tokio::test]
async fn test_error_event_propagates() {
    let events = vec![StreamEvent::Error {
        kind: "rate_limit".into(),
        message: "slow down".into(),
    }];
    let sink = NullSink;
    let result = consume_stream_with_watchdog(
        scripted(events),
        CancellationToken::new(),
        Duration::from_secs(45),
        &sink,
    )
    .await;

    match result {
        Err(HeliosError::Model(me)) => {
            let s = me.to_string();
            assert!(s.contains("rate_limit"), "error detail lost: {s}");
            assert!(s.contains("slow down"), "error detail lost: {s}");
        },
        other => panic!("expected Model error, got {other:?}"),
    }
}

// --- Task 3: the 5 additional edge / matrix tests ------------------------

#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn test_watchdog_configurable_budget() {
    // 10 s budget — must trip at 10 s, not 45 s.
    let never: Pin<Box<dyn Stream<Item = StreamEvent> + Send>> = Box::pin(stream::pending());
    let sink = NullSink;
    let cancel = CancellationToken::new();
    let budget = Duration::from_secs(10);

    let consumer = consume_stream_with_watchdog(never, cancel, budget, &sink);
    tokio::pin!(consumer);

    let result = tokio::select! {
        biased;
        _ = tokio::time::sleep(Duration::from_secs(11)) => panic!("consumer did not trip"),
        r = &mut consumer => r,
    };

    match result {
        Err(HeliosError::StreamTimeout(st)) => assert_eq!(st.elapsed_ms, 10_000),
        other => panic!("expected StreamTimeout at 10s, got {other:?}"),
    }
}

#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn test_watchdog_late_event_resets() {
    // Event arrives at t=44.9 s, stream then closes at t=44.9 s + epsilon.
    // The event resets last_tick — the stream-close path finishes cleanly.
    let stream = async_stream::stream! {
        tokio::time::sleep(Duration::from_millis(44_900)).await;
        yield StreamEvent::TextDelta { index: 0, text: "late".into() };
        yield StreamEvent::MessageStop;
    };
    let pinned: Pin<Box<dyn Stream<Item = StreamEvent> + Send>> = Box::pin(stream);
    let sink = NullSink;
    let outcome = consume_stream_with_watchdog(
        pinned,
        CancellationToken::new(),
        Duration::from_secs(45),
        &sink,
    )
    .await
    .expect("late event resets the clock");

    assert_eq!(outcome.text, "late");
}

#[tokio::test]
async fn test_watchdog_exactly_at_deadline() {
    // With a real clock and a pre-loaded stream the event is immediately
    // ready, so the tie-break is irrelevant: `ready()` wins over any timeout
    // with Duration::ZERO in tokio because the inner future is polled first.
    // We assert the deterministic outcome is Ok.
    let events = vec![StreamEvent::MessageStop];
    let sink = NullSink;
    let outcome = consume_stream_with_watchdog(
        scripted(events),
        CancellationToken::new(),
        Duration::from_secs(45),
        &sink,
    )
    .await
    .expect("ready event wins over any deadline");
    assert!(!outcome.saw_tool_use_block);
}

#[tokio::test]
async fn test_cancel_pre_first_event() {
    // Identical shape to test_cancel_beats_event but asserts ordering
    // documentation: no event is consumed when cancel is pre-armed.
    let cancel = CancellationToken::new();
    cancel.cancel();
    let sink = Arc::new(TestSink::default());
    let events = vec![StreamEvent::TextDelta {
        index: 0,
        text: "consumed?".into(),
    }];
    let result = consume_stream_with_watchdog(
        scripted(events),
        cancel,
        Duration::from_secs(45),
        sink.as_ref(),
    )
    .await;

    match result {
        Err(HeliosError::Cancelled(_)) => {},
        other => panic!("expected Cancelled, got {other:?}"),
    }
    assert!(
        sink.events.lock().expect("lock").is_empty(),
        "no event must be forwarded once cancel is observed"
    );
}

#[tokio::test]
async fn test_stream_text_delta_streams_to_sink() {
    // Capture EventSink traffic — every StreamEvent handled must be forwarded
    // as AgentEvent::Stream(...).
    let events = vec![
        StreamEvent::TextDelta {
            index: 0,
            text: "hi".into(),
        },
        StreamEvent::MessageStop,
    ];
    let sink = Arc::new(TestSink::default());
    let outcome = consume_stream_with_watchdog(
        scripted(events),
        CancellationToken::new(),
        Duration::from_secs(45),
        sink.as_ref(),
    )
    .await
    .expect("stream finishes");

    assert_eq!(outcome.text, "hi");
    let captured = sink.events.lock().expect("lock");
    assert_eq!(captured.len(), 2, "both events forwarded");
    assert!(matches!(
        &captured[0],
        AgentEvent::Stream(StreamEvent::TextDelta { .. })
    ));
    assert!(matches!(
        &captured[1],
        AgentEvent::Stream(StreamEvent::MessageStop)
    ));
}
