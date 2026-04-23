//! App event types + `QuitLatch` double-tap detector.
//!
//! [`AppEvent`] is the unified event kind that feeds [`crate::app::App`]'s
//! handler methods — produced by merging crossterm's [`EventStream`], the
//! engine's `AgentEvent` mpsc, a 33 ms tick interval (D-08), and a shutdown
//! signal.
//!
//! [`QuitLatch`] enforces the Ctrl+C double-tap-to-quit semantic per
//! REQUIREMENTS TUI-03 — second tap within 500 ms returns
//! [`QuitDecision::Quit`]; anything outside the window only re-arms.
//!
//! [`EventStream`]: ratatui::crossterm::event::EventStream

use std::time::{Duration, Instant};

use helios_core::event::AgentEvent;
use ratatui::crossterm::event::{KeyEvent, MouseEvent};

use crate::modal::ApprovalRequest;

/// Unified app event merged from crossterm + engine + tick + shutdown.
#[derive(Debug)]
pub enum AppEvent {
    /// Raw key press (pre-filtered to `KeyEventKind::Press`).
    Key(KeyEvent),
    /// Bracketed paste payload.
    Paste(String),
    /// Terminal resize (cols, rows).
    Resize(u16, u16),
    /// Mouse event — accepted but ignored in alpha (D-17).
    Mouse(MouseEvent),
    /// 33 ms tick for spinners + transcript coalescing (D-08, D-26).
    Tick,
    /// Engine-originated event routed through the App state machine.
    Agent(AgentEvent),
    /// Graceful shutdown signal.
    Shutdown,
}

/// UI command producer contract (plan 09-04): the `TuiSink` pushes
/// [`UiCmd::ApprovalRequest`]s into a dedicated channel so the App's
/// `tokio::select!` loop can surface the modal without racing the engine
/// event stream. Extended additively by future waves (cycle-mode ack,
/// compact-confirm, etc.).
#[derive(Debug)]
pub enum UiCmd {
    /// Engine requested user approval for a tool call. The App transitions
    /// to [`crate::app::AppState::AwaitingApproval`] and fulfils the
    /// oneshot on user response.
    ApprovalRequest(ApprovalRequest),
}

/// Ctrl+C double-tap quit detector (REQUIREMENTS TUI-03 — 500 ms window).
#[derive(Debug, Default)]
pub struct QuitLatch {
    last_tap: Option<Instant>,
}

/// Outcome of a `QuitLatch::tap`.
#[derive(Debug, PartialEq, Eq)]
pub enum QuitDecision {
    /// Single tap recorded — waiting for a partner.
    Armed,
    /// Partner arrived within the window — quit.
    Quit,
}

const QUIT_WINDOW: Duration = Duration::from_millis(500);

impl QuitLatch {
    /// Record a Ctrl+C tap at `now`. Returns [`QuitDecision::Quit`] iff the
    /// previous tap landed within [`QUIT_WINDOW`]; otherwise arms the latch.
    pub fn tap(&mut self, now: Instant) -> QuitDecision {
        let quit = self
            .last_tap
            .is_some_and(|prev| now.duration_since(prev) <= QUIT_WINDOW);
        if quit {
            self.last_tap = None;
            QuitDecision::Quit
        } else {
            self.last_tap = Some(now);
            QuitDecision::Armed
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// UI-SPEC §11 #13 MUST-PASS.
    #[test]
    fn quit_latch_500ms_window() {
        let t0 = Instant::now();
        let mut l = QuitLatch::default();
        assert_eq!(l.tap(t0), QuitDecision::Armed);
        assert_eq!(l.tap(t0 + Duration::from_millis(499)), QuitDecision::Quit);
        // Re-armed after quit fires.
        let t1 = Instant::now();
        assert_eq!(l.tap(t1), QuitDecision::Armed);
        assert_eq!(
            l.tap(t1 + Duration::from_millis(501)),
            QuitDecision::Armed,
            "beyond window → only re-armed"
        );
    }
}
