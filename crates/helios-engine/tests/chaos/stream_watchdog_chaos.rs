//! Stream-watchdog 10k fault-injection chaos harness — CONTEXT D-19 / D-20 / D-22.
//!
//! Gated behind `HELIOS_CHAOS=1`. Default `cargo test -p helios-engine`
//! skips cleanly with an eprintln reason.
//!
//! Four fault types per D-20 are rotated round-robin:
//! 1. `hang-at-event-N` — N valid events then infinite pending. Watchdog
//!    MUST fire with `HeliosError::StreamTimeout`.
//! 2. `partial-event-drop` — `ToolUseStart` arrives but `ContentBlockStop`
//!    is dropped; stream then ends. Partial block must be flushed on
//!    stream close, no timeout (normal completion path).
//! 3. `ping-dropped` — opens with a few pings, then silence. Watchdog MUST
//!    fire.
//! 4. `back-pressure-stall` — sleep longer than the per-iter idle budget
//!    between events. Watchdog MUST fire.
//!
//! Plus 100 clean-stream iterations that MUST NOT trip the watchdog
//! (D-20 zero-false-positive invariant — the BENCH-04 ship gate).
//!
//! Per-iter idle budget is 30 ms (D-22) — detection not precise elapsed is
//! the invariant we care about.

use std::pin::Pin;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use futures::stream::{self, Stream, StreamExt};
use tokio_util::sync::CancellationToken;

use helios_core::error::HeliosError;
use helios_core::event::{AgentEvent, StreamEvent};
use helios_core::id::{MessageId, ToolCallId};
use helios_core::traits::{ApprovalPrompt, ApprovalResponse, EventSink};
use helios_engine::stream::consume_stream_with_watchdog;

use super::{ChaosRunReport, write_report};

/// Per-iteration idle budget (D-22 — 30 ms). Chaos asserts detection, not
/// elapsed-time precision.
const PER_ITER_BUDGET: Duration = Duration::from_millis(30);

/// Null sink — drops every event. Forwarding is covered by the load-bearing
/// stream_watchdog tests; chaos cares only about the outcome.
struct NullSink;

#[async_trait]
impl EventSink for NullSink {
    async fn emit(&self, _ev: AgentEvent) {}
    async fn ask_user(&self, _prompt: ApprovalPrompt<'_>) -> ApprovalResponse {
        ApprovalResponse::Deny
    }
}

/// The four D-20 fault kinds, plus a Clean variant for the
/// false-positive sweep.
#[derive(Clone, Copy)]
enum Fault {
    HangAtEventN,
    PartialEventDrop,
    PingDropped,
    BackPressureStall,
    Clean,
}

impl Fault {
    fn label(self) -> &'static str {
        match self {
            Fault::HangAtEventN => "hang-at-event-N",
            Fault::PartialEventDrop => "partial-event-drop",
            Fault::PingDropped => "ping-dropped",
            Fault::BackPressureStall => "back-pressure-stall",
            Fault::Clean => "clean",
        }
    }
}

/// Build a faulty stream for the given kind.
///
/// `FaultyMockProvider`-like helper — per advisor note we skip a full
/// `Model` trait impl; each fault is a specific `Pin<Box<dyn Stream>>`
/// shape built from `async_stream::stream!` + `tokio::time::sleep`.
fn faulty_stream(
    fault: Fault,
    iter: u32,
) -> Pin<Box<dyn Stream<Item = StreamEvent> + Send>> {
    match fault {
        Fault::HangAtEventN => {
            // Emit N (here N=1) valid event, then hang forever. The watchdog
            // MUST trip within PER_ITER_BUDGET.
            let prefix: Vec<StreamEvent> = vec![StreamEvent::MessageStart {
                message_id: MessageId::new(),
                model: "chaos".into(),
            }];
            let s = stream::iter(prefix).chain(stream::pending());
            Box::pin(s)
        },
        Fault::PartialEventDrop => {
            // ToolUseStart + partial InputJsonDelta, then MessageStop (skip
            // ContentBlockStop). Stream closes → the consumer flushes the
            // partial block from its tail. With `{}` as the accumulated
            // buf, parsing succeeds. No timeout expected.
            let id = ToolCallId::new();
            let evs = vec![
                StreamEvent::ToolUseStart {
                    index: 0,
                    tool_use_id: id,
                    name: "Read".into(),
                },
                StreamEvent::InputJsonDelta {
                    index: 0,
                    json: "{}".into(),
                },
                // INTENTIONALLY drop ContentBlockStop — D-20 partial-drop.
                StreamEvent::MessageStop,
            ];
            Box::pin(stream::iter(evs))
        },
        Fault::PingDropped => {
            // Two pings, then the SSE source "drops" pings and silence.
            // With a 30 ms budget and a 60 ms trailing sleep, the watchdog
            // MUST trip.
            let s = async_stream::stream! {
                yield StreamEvent::Ping;
                tokio::time::sleep(Duration::from_millis(5)).await;
                yield StreamEvent::Ping;
                // Simulate the SSE source dropping subsequent pings — no
                // more events ever arrive; the stream stays open.
                tokio::time::sleep(Duration::from_secs(3600)).await;
                yield StreamEvent::MessageStop;
            };
            Box::pin(s)
        },
        Fault::BackPressureStall => {
            // A valid delta, then a sleep >> idle budget. The watchdog
            // MUST trip before the next event arrives.
            let text = format!("iter-{iter}");
            let s = async_stream::stream! {
                yield StreamEvent::TextDelta { index: 0, text };
                tokio::time::sleep(Duration::from_millis(500)).await;
                yield StreamEvent::MessageStop;
            };
            Box::pin(s)
        },
        Fault::Clean => {
            // Clean 3-event stream — ready-ish events, no stalls.
            let evs = vec![
                StreamEvent::MessageStart {
                    message_id: MessageId::new(),
                    model: "chaos".into(),
                },
                StreamEvent::TextDelta {
                    index: 0,
                    text: "ok".into(),
                },
                StreamEvent::MessageStop,
            ];
            Box::pin(stream::iter(evs))
        },
    }
}

/// Drive one fault-injected iteration. Returns `Ok(())` if the observed
/// outcome matches expectation, `Err(reason)` otherwise.
async fn run_one(fault: Fault, iter: u32) -> Result<(), String> {
    let stream = faulty_stream(fault, iter);
    let sink = NullSink;
    let cancel = CancellationToken::new();

    let result =
        consume_stream_with_watchdog(stream, cancel, PER_ITER_BUDGET, &sink).await;

    match (fault, &result) {
        // Watchdog-trip-expected faults.
        (Fault::HangAtEventN, Err(HeliosError::StreamTimeout(_)))
        | (Fault::PingDropped, Err(HeliosError::StreamTimeout(_)))
        | (Fault::BackPressureStall, Err(HeliosError::StreamTimeout(_))) => Ok(()),
        // Normal-close-expected faults.
        (Fault::PartialEventDrop, Ok(_)) => Ok(()),
        // Clean stream — no error of any kind.
        (Fault::Clean, Ok(_)) => Ok(()),
        // Anything else is a chaos failure.
        (f, r) => Err(format!(
            "fault={} unexpected outcome: {:?}",
            f.label(),
            r.as_ref().map(|_| "Ok"),
        )),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stream_watchdog_chaos_10k() {
    if std::env::var("HELIOS_CHAOS").ok().as_deref() != Some("1") {
        eprintln!("skipping stream_watchdog_chaos_10k: HELIOS_CHAOS!=1");
        return;
    }

    const ITERS: u32 = 10_000;
    const CLEAN_ITERS: u32 = 100;
    let faults = [
        Fault::HangAtEventN,
        Fault::PartialEventDrop,
        Fault::PingDropped,
        Fault::BackPressureStall,
    ];

    let mut failures: Vec<(u32, String)> = Vec::new();
    let start = Instant::now();

    for i in 0..ITERS {
        let fault = faults[(i as usize) % faults.len()];
        if let Err(reason) = run_one(fault, i).await {
            failures.push((i, reason));
        }
    }

    // Zero-false-positive sweep — 100 clean streams must never trip
    // the watchdog.
    for i in 0..CLEAN_ITERS {
        if let Err(reason) = run_one(Fault::Clean, i).await {
            failures.push((ITERS + i, format!("false-positive: {reason}")));
        }
    }

    let total_runs = ITERS + CLEAN_ITERS;
    let accuracy_percent =
        (total_runs - failures.len() as u32) as f64 / total_runs as f64 * 100.0;

    let report = ChaosRunReport {
        suite: "stream_watchdog".into(),
        run_count: total_runs,
        failures: failures.clone(),
        accuracy_percent,
        platform: std::env::consts::OS.into(),
        duration_s: start.elapsed().as_secs_f64(),
        skipped: false,
    };
    let _ = write_report(&report);

    assert_eq!(
        failures.len(),
        0,
        "watchdog chaos had {} failures; first={:?}",
        failures.len(),
        failures.first(),
    );
}
