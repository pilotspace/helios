//! Status pane — single-row summary of session metadata (UI-SPEC §10).
//!
//! RED-gate stub.

#![allow(dead_code, missing_docs)]

use std::time::Instant;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::widgets::Paragraph;

#[derive(Debug, Clone)]
pub struct StatusState {
    pub session_id_short: String,
    pub planner_model: String,
    pub executor_model: String,
    pub mode: String,
    pub tokens_in: u64,
    pub tokens_out: u64,
    pub cost_usd: f64,
    pub wall_clock_secs: u64,
    pub toast: Option<(String, Instant)>,
}

impl Default for StatusState {
    fn default() -> Self {
        Self {
            session_id_short: "xxxxx".into(),
            planner_model: "opus".into(),
            executor_model: "haiku".into(),
            mode: "default".into(),
            tokens_in: 0,
            tokens_out: 0,
            cost_usd: 0.0,
            wall_clock_secs: 0,
            toast: None,
        }
    }
}

pub struct StatusPane;

impl StatusPane {
    pub fn render(_state: &StatusState, area: Rect, frame: &mut Frame) {
        // STUB: blank paragraph.
        frame.render_widget(Paragraph::new(""), area);
    }
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::layout::Position;

    use super::*;

    fn row0(term: &Terminal<TestBackend>) -> String {
        let buf = term.backend().buffer();
        (0..buf.area.width)
            .map(|x| buf.cell(Position::new(x, 0)).map_or("", |c| c.symbol()))
            .collect::<String>()
    }

    /// UI-SPEC §11 #7: status truncates from the RIGHT; session id preserved.
    #[test]
    fn status_bar_truncates_right_first() {
        let state = StatusState {
            session_id_short: "abc12".into(),
            planner_model: "opus-4.7".into(),
            executor_model: "haiku-4.5".into(),
            mode: "plan".into(),
            tokens_in: 12_400,
            tokens_out: 3_200,
            cost_usd: 1.23,
            wall_clock_secs: 125,
            toast: None,
        };

        // Narrow width: must truncate trailing fields but keep session id.
        let backend = TestBackend::new(24, 1);
        let mut term = Terminal::new(backend).expect("terminal");
        term.draw(|f| StatusPane::render(&state, f.area(), f))
            .expect("draw");
        let narrow = row0(&term);
        assert!(
            narrow.contains("abc12"),
            "session id prefix must survive truncation; got: {narrow:?}"
        );
        assert!(
            !narrow.contains("02:05"),
            "wall-clock should be dropped first in narrow mode; got: {narrow:?}"
        );

        // Wide width: all fields present.
        let backend = TestBackend::new(120, 1);
        let mut term = Terminal::new(backend).expect("terminal");
        term.draw(|f| StatusPane::render(&state, f.area(), f))
            .expect("draw");
        let wide = row0(&term);
        assert!(wide.contains("abc12"), "session id in wide: {wide:?}");
        assert!(wide.contains("02:05"), "wall clock MM:SS in wide: {wide:?}");
        assert!(wide.contains("plan"), "mode in wide: {wide:?}");
    }
}
