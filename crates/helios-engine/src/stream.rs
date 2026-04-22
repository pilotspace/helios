//! `consume_stream_with_watchdog` — the ENG-03 invariant port.
//!
//! Consumes a `Stream<Item = StreamEvent>` under three simultaneous guards:
//!
//! 1. **Cancellation** — `CancellationToken::cancelled()` is the top branch
//!    of a biased `tokio::select!`, so a pre-cancelled token short-circuits
//!    even when the stream has a ready event (D-08).
//! 2. **Idle watchdog** — every iteration wraps `stream.next()` in
//!    `tokio::time::timeout(deadline - now, ...)`. EVERY event — including
//!    `StreamEvent::Ping` — resets `last_tick` (D-06). The default budget is
//!    [`crate::watchdog::DEFAULT_IDLE_BUDGET`] = 45 s.
//! 3. **Dispatch gate** — a `ToolUseStart` arm flips
//!    [`StreamOutcome::saw_tool_use_block`]. The outer loop (plan 05-06)
//!    dispatches iff this flag is true, REGARDLESS of the `stop_reason`
//!    reported by the provider. REFERENCES §3.5 / D-05 documents the
//!    primary-source `claude-code/query.ts:554-556` rationale: Anthropic's
//!    SSE sometimes reports `stop_reason: "end_turn"` on the same stream
//!    that emitted a `tool_use` block — trusting `stop_reason` drops the
//!    tool call silently.
//!
//! See `crates/helios-engine/tests/stream_watchdog.rs` for the behavioral
//! contract; `test_unreliable_tool_use_stop_reason` encodes the invariant
//! verbatim.

use std::pin::Pin;
use std::time::Duration;

use futures::{Stream, StreamExt};
use tokio::time::{Instant, timeout};
use tokio_util::sync::CancellationToken;

use helios_core::error::{Cancelled, HeliosError, HeliosResult, ModelError, StreamTimeout};
use helios_core::event::{AgentEvent, StreamEvent};
use helios_core::id::ToolCallId;
use helios_core::traits::EventSink;

use crate::watchdog::{StreamOutcome, ToolUseBlock};

/// In-flight tool-use block under assembly — grows as `InputJsonDelta`
/// fragments arrive and is parsed into a [`ToolUseBlock`] on matching
/// `ContentBlockStop`.
struct PartialTool {
    id: ToolCallId,
    name: String,
    /// Concatenated `InputJsonDelta.json` fragments.
    buf: String,
}

impl PartialTool {
    /// Parse the accumulated buffer into a [`ToolUseBlock`]. An empty buffer
    /// materializes as `{}` — some providers emit `tool_use` blocks whose
    /// entire input was already present on `ToolUseStart` and no
    /// `InputJsonDelta` follows.
    fn into_block(self) -> HeliosResult<ToolUseBlock> {
        let input = if self.buf.is_empty() {
            serde_json::json!({})
        } else {
            serde_json::from_str(&self.buf)
                .map_err(|e| HeliosError::from(ModelError(format!("tool_use input parse: {e}"))))?
        };
        Ok(ToolUseBlock {
            id: self.id,
            name: self.name,
            input,
        })
    }
}

/// Consume a model-response `Stream` to completion with an idle watchdog
/// and a cooperative cancellation guard.
///
/// See the module docs for the three guarantees this function upholds.
///
/// # Errors
///
/// - [`HeliosError::Cancelled`] when `cancel.cancelled()` fires — takes
///   precedence over any simultaneously-ready stream event (biased select).
/// - [`HeliosError::StreamTimeout`] with `elapsed_ms = idle_budget.as_millis()`
///   when no event arrives within `idle_budget` of the last tick.
/// - [`HeliosError::Model`] when the stream yields `StreamEvent::Error`,
///   or when a `tool_use` block's accumulated input JSON is malformed.
///
/// # Cancellation
///
/// The consumer does not take ownership of `cancel`; callers keep their
/// handle and may fire it from elsewhere. The consumer only reads
/// `cancelled()`.
///
/// # Locking
///
/// No locks are held across any `.await` — satisfies
/// `#![deny(clippy::await_holding_lock)]`.
pub async fn consume_stream_with_watchdog<S>(
    mut stream: Pin<Box<S>>,
    cancel: CancellationToken,
    idle_budget: Duration,
    sink: &dyn EventSink,
) -> HeliosResult<StreamOutcome>
where
    S: Stream<Item = StreamEvent> + Send + ?Sized + 'static,
{
    let mut out = StreamOutcome::default();
    let mut last_tick = Instant::now();
    let mut current_tool: Option<PartialTool> = None;

    loop {
        // Remaining budget; `saturating_duration_since` maps sub-zero slippage
        // to `Duration::ZERO`, which makes `timeout` resolve immediately with
        // `Err(Elapsed)` — the watchdog-trip path we want.
        let remaining = (last_tick + idle_budget).saturating_duration_since(Instant::now());

        tokio::select! {
            // Biased: cancellation MUST win even when the stream has a ready
            // event. A pre-armed token short-circuits on first poll (D-08).
            biased;
            () = cancel.cancelled() => {
                return Err(HeliosError::from(Cancelled));
            }
            ev = timeout(remaining, stream.next()) => {
                match ev {
                    Err(_elapsed) => {
                        // Idle watchdog tripped — report the configured budget
                        // so downstream telemetry has a stable value
                        // (wall-clock drift on paused-time tests would make
                        // the actual elapsed noisy).
                        return Err(HeliosError::from(StreamTimeout {
                            elapsed_ms: u64::try_from(idle_budget.as_millis()).unwrap_or(u64::MAX),
                        }));
                    }
                    Ok(None) => break, // stream exhausted normally
                    Ok(Some(event)) => {
                        // EVERY variant — including Ping — resets the
                        // watchdog. Ping is just another Some(event) here.
                        last_tick = Instant::now();
                        handle_event(event, &mut out, &mut current_tool, sink).await?;
                    }
                }
            }
        }
    }

    // Flush any tool_use block whose ContentBlockStop we never saw (stream
    // ended mid-block). The matching test surface does not exercise this
    // path, but the invariant — "tool_use_blocks is complete for every
    // ToolUseStart observed" — is what D-05 relies on when the outer loop
    // dispatches.
    if let Some(p) = current_tool.take() {
        out.tool_use_blocks.push(p.into_block()?);
    }
    Ok(out)
}

/// Per-event dispatcher. Factored out of [`consume_stream_with_watchdog`]
/// so the outer `select!` stays small and the hot branches are obvious.
///
/// Returns `Err(HeliosError::Model(..))` on `StreamEvent::Error` or
/// malformed `tool_use` JSON; all other events return `Ok(())`.
async fn handle_event(
    event: StreamEvent,
    out: &mut StreamOutcome,
    current: &mut Option<PartialTool>,
    sink: &dyn EventSink,
) -> HeliosResult<()> {
    // Match by reference so we can forward the event to the sink afterwards
    // without clone-dance for variants that don't need cloning.
    match &event {
        StreamEvent::ToolUseStart {
            tool_use_id, name, ..
        } => {
            // D-05 dispatch gate. Set once; never cleared by later events.
            // REFERENCES §3.5: do NOT gate on stop_reason.
            out.saw_tool_use_block = true;
            *current = Some(PartialTool {
                id: *tool_use_id,
                name: name.clone(),
                buf: String::new(),
            });
        },
        StreamEvent::InputJsonDelta { json, .. } => {
            if let Some(p) = current.as_mut() {
                p.buf.push_str(json);
            }
        },
        StreamEvent::ContentBlockStop { .. } => {
            if let Some(p) = current.take() {
                out.tool_use_blocks.push(p.into_block()?);
            }
        },
        StreamEvent::TextDelta { text, .. } => {
            out.text.push_str(text);
        },
        StreamEvent::MessageDelta {
            stop_reason: Some(sr),
            ..
        } => {
            out.stop_reason = Some(*sr);
        },
        StreamEvent::Error { kind, message } => {
            return Err(HeliosError::from(ModelError(format!("{kind}: {message}"))));
        },
        // Ping is a reset-only event (D-06) — last_tick already updated in
        // the caller. No accumulator mutation here.
        StreamEvent::Ping
        | StreamEvent::MessageStart { .. }
        | StreamEvent::ContentBlockStart { .. }
        | StreamEvent::ThinkingDelta { .. }
        | StreamEvent::ReasoningDelta { .. }
        | StreamEvent::MessageDelta {
            stop_reason: None, ..
        }
        | StreamEvent::MessageStop => {
            // Reset-only / informational events — forwarded to sink below.
        },
    }

    // Forward to sink. `EventSink::emit` returns `()` (infallible by
    // contract — implementations swallow transient errors).
    sink.emit(AgentEvent::Stream(event)).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    // Integration-level behavior lives in tests/stream_watchdog.rs. This
    // inline module exists for future micro-tests that want direct access
    // to the private `PartialTool` helper without going through the public
    // surface.
    use super::PartialTool;
    use helios_core::id::ToolCallId;

    #[test]
    fn partial_tool_empty_buffer_yields_empty_json_object() {
        let p = PartialTool {
            id: ToolCallId::new(),
            name: "Read".into(),
            buf: String::new(),
        };
        let block = p.into_block().expect("empty buffer ok");
        assert_eq!(block.input, serde_json::json!({}));
    }

    #[test]
    fn partial_tool_valid_json_parses() {
        let p = PartialTool {
            id: ToolCallId::new(),
            name: "Bash".into(),
            buf: "{\"cmd\":\"ls\"}".into(),
        };
        let block = p.into_block().expect("valid json parses");
        assert_eq!(block.input, serde_json::json!({"cmd":"ls"}));
    }

    #[test]
    fn partial_tool_malformed_json_errors() {
        let p = PartialTool {
            id: ToolCallId::new(),
            name: "Bash".into(),
            buf: "{not json".into(),
        };
        let err = p.into_block().expect_err("malformed json must error");
        let s = err.to_string();
        assert!(s.contains("tool_use input parse"), "lost context: {s}");
    }
}
