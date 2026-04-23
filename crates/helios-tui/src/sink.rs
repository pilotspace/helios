//! `TuiSink` — bridges engine [`AgentEvent`]s into App-rendered state and
//! routes [`ApprovalPrompt`]s through a `oneshot` + [`UiCmd`] channel pair.
//!
//! [`UiCmd`]: crate::event::UiCmd
//!
//! ## Channel topology (plan 09-04 D-38)
//!
//! ```text
//!   engine task                          App loop task
//!     │                                      │
//!     │ sink.emit(ev)  ─▶ event_tx  ━━━▶ event_rx ─▶ on_agent_event
//!     │                                      │
//!     │ sink.ask_user(prompt)                │
//!     │   ├─ (oneshot::channel)              │
//!     │   ├─ ui_cmd_tx.send(ApprovalRequest) ━━━▶ ui_cmd_rx ─▶ AwaitingApproval
//!     │   └─ await oneshot_rx  ◀━━━━━━━━━━━━━━━━━━ state.tx.send(response)
//!     ▼                                      ▼
//! ```
//!
//! Both channels are unbounded because the engine task produces events at
//! model-latency rates (≪ 1 kHz) while the App consumes at 33 ms ticks —
//! back-pressure would manifest as buffer-bloat, not dropped events, at
//! these rates. Sink-side `.send(...)` ignoring a closed receiver is
//! deliberate: App shutdown closes the rx, and the `TuiSink` falls back to
//! `ApprovalResponse::Deny` in that case (safe-default per D-20).

use async_trait::async_trait;
use helios_core::event::AgentEvent;
use helios_core::traits::{ApprovalPrompt, ApprovalResponse, EventSink};
use tokio::sync::{mpsc, oneshot};

use crate::event::UiCmd;
use crate::modal::ApprovalRequest;

/// `EventSink` adapter that bridges the engine into a ratatui App via two
/// unbounded mpsc channels.
///
/// Constructed once per `run_interactive` session and wrapped in an
/// `Arc<dyn EventSink>` at the `AgentContext` boundary. `Clone` is derived
/// so the sink can be freely shared with spawned subagent contexts that
/// happen to route through the same TUI (future).
#[derive(Debug, Clone)]
pub struct TuiSink {
    event_tx: mpsc::UnboundedSender<AgentEvent>,
    ui_cmd_tx: mpsc::UnboundedSender<UiCmd>,
}

impl TuiSink {
    /// Build a sink over the given engine-event + UI-command senders. The
    /// caller (typically [`crate::run_interactive`]) owns the paired
    /// receivers and feeds them into the App `tokio::select!` loop.
    #[must_use]
    pub fn new(
        event_tx: mpsc::UnboundedSender<AgentEvent>,
        ui_cmd_tx: mpsc::UnboundedSender<UiCmd>,
    ) -> Self {
        Self {
            event_tx,
            ui_cmd_tx,
        }
    }
}

/// Render a prompt's summary text for display in the approval modal.
fn summarize(prompt: &ApprovalPrompt<'_>) -> String {
    match prompt {
        ApprovalPrompt::ToolUse { call } => {
            // Input may be arbitrary JSON — keep the summary compact so
            // the modal's 60-char width stays honest. The modal block
            // truncates anyway, but summarizing here avoids wasting a line.
            let input_str = serde_json::to_string(&call.input).unwrap_or_else(|_| "{}".into());
            let trimmed: String = input_str.chars().take(80).collect();
            format!("{}: {}", call.name, trimmed)
        },
        ApprovalPrompt::Question { prompt, .. } => (*prompt).to_string(),
    }
}

#[async_trait]
impl EventSink for TuiSink {
    async fn emit(&self, ev: AgentEvent) {
        // Fire-and-forget: receiver gone → App is shutting down, drop the
        // event on the floor. Matches the "failing sink must not break the
        // loop" contract on helios_core::traits::EventSink.
        let _ = self.event_tx.send(ev);
    }

    async fn ask_user(&self, prompt: ApprovalPrompt<'_>) -> ApprovalResponse {
        let summary = summarize(&prompt);
        let (tx, rx) = oneshot::channel();
        if self
            .ui_cmd_tx
            .send(UiCmd::ApprovalRequest(ApprovalRequest { summary, tx }))
            .is_err()
        {
            // App loop gone → safe-default deny. Matches D-20 posture.
            return ApprovalResponse::Deny;
        }
        rx.await.unwrap_or(ApprovalResponse::Deny)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use helios_core::id::ToolCallId;
    use helios_core::tool::ToolCall;

    fn mk_call() -> ToolCall {
        ToolCall {
            id: ToolCallId::new(),
            name: "Read".into(),
            input: serde_json::json!({"path": "/tmp/foo"}),
        }
    }

    #[tokio::test]
    async fn tui_sink_emit_forwards_to_channel() {
        let (etx, mut erx) = mpsc::unbounded_channel();
        let (utx, _urx) = mpsc::unbounded_channel();
        let sink = TuiSink::new(etx, utx);
        sink.emit(AgentEvent::SessionCancelled).await;
        match erx.try_recv() {
            Ok(AgentEvent::SessionCancelled) => {},
            other => panic!("expected SessionCancelled, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn tui_sink_ask_user_forwards_response_approve() {
        let (etx, _erx) = mpsc::unbounded_channel();
        let (utx, mut urx) = mpsc::unbounded_channel();
        let sink = TuiSink::new(etx, utx);
        let call = mk_call();

        // Drive ask_user in a spawn so we can pump the ui_cmd side from
        // the test thread.
        let handle =
            tokio::spawn(
                async move { sink.ask_user(ApprovalPrompt::ToolUse { call: &call }).await },
            );

        // Grab the request, fulfil with Approve.
        let UiCmd::ApprovalRequest(req) = urx.recv().await.expect("request sent");
        assert!(req.summary.contains("Read"), "summary: {}", req.summary);
        req.tx
            .send(ApprovalResponse::Approve)
            .expect("send approval");

        assert_eq!(handle.await.expect("join"), ApprovalResponse::Approve);
    }

    #[tokio::test]
    async fn tui_sink_ask_user_defaults_deny_when_rx_closed() {
        let (etx, _erx) = mpsc::unbounded_channel();
        let (utx, urx) = mpsc::unbounded_channel();
        // Drop the receiver immediately — simulates App-loop shutdown.
        drop(urx);
        let sink = TuiSink::new(etx, utx);
        let call = mk_call();
        let resp = sink.ask_user(ApprovalPrompt::ToolUse { call: &call }).await;
        assert_eq!(resp, ApprovalResponse::Deny);
    }

    #[tokio::test]
    async fn tui_sink_ask_user_defaults_deny_when_tx_dropped() {
        let (etx, _erx) = mpsc::unbounded_channel();
        let (utx, mut urx) = mpsc::unbounded_channel();
        let sink = TuiSink::new(etx, utx);
        let call = mk_call();

        let handle =
            tokio::spawn(
                async move { sink.ask_user(ApprovalPrompt::ToolUse { call: &call }).await },
            );

        // Receive request but drop the tx without sending — triggers the
        // `rx.await.unwrap_or(Deny)` fallback.
        let UiCmd::ApprovalRequest(req) = urx.recv().await.expect("request sent");
        drop(req.tx);

        assert_eq!(handle.await.expect("join"), ApprovalResponse::Deny);
    }
}
