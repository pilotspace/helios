//! App event types + `QuitLatch` double-tap detector.
//!
//! **RED STUB** — filled in by the Task 1 GREEN commit.

#![allow(dead_code, missing_docs)]

use std::time::{Duration, Instant};

use helios_core::event::AgentEvent;
use ratatui::crossterm::event::{KeyEvent, MouseEvent};

/// Unified app event merged from crossterm + engine + tick + shutdown.
#[derive(Debug)]
pub enum AppEvent {
    Key(KeyEvent),
    Paste(String),
    Resize(u16, u16),
    Mouse(MouseEvent),
    Tick,
    Agent(AgentEvent),
    Shutdown,
}

/// Ctrl+C double-tap quit detector (REQUIREMENTS TUI-03 — 500 ms window).
#[derive(Debug, Default)]
pub struct QuitLatch {
    last_tap: Option<Instant>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum QuitDecision {
    Armed,
    Quit,
}

const QUIT_WINDOW: Duration = Duration::from_millis(500);

impl QuitLatch {
    /// STUB: always returns Armed — strengthened in GREEN.
    pub fn tap(&mut self, _now: Instant) -> QuitDecision {
        QuitDecision::Armed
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
