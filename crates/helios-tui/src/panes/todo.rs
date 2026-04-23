//! Todo pane — per-step verify-result pass/fail badges (UI-SPEC §10).
//!
//! RED-gate stub.

#![allow(dead_code, missing_docs)]

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::widgets::{Block, Borders};

use helios_core::verify::VerifyReport;

#[derive(Debug, Clone)]
pub struct TodoRow {
    pub step_name: String,
    pub passed: u32,
    pub failed: u32,
    pub duration_ms: u32,
    pub failure_excerpt: Option<String>,
}

#[derive(Debug, Default, Clone)]
pub struct TodoState {
    pub rows: Vec<TodoRow>,
}

impl TodoState {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// STUB: does not record (RED test fails).
    pub fn record_verify_result(&mut self, _step_name: impl Into<String>, _report: &VerifyReport) {
        // stub
    }
}

pub struct TodoPane;

impl TodoPane {
    pub fn render(_state: &mut TodoState, area: Rect, frame: &mut Frame) {
        let block = Block::default().borders(Borders::ALL).title("TODO");
        frame.render_widget(block, area);
    }
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::layout::Position;

    use helios_core::id::{HlcStamp, PlanNodeId, VerifyReportId};

    use super::*;

    fn row_strings(term: &Terminal<TestBackend>) -> Vec<String> {
        let buf = term.backend().buffer();
        (0..buf.area.height)
            .map(|y| {
                (0..buf.area.width)
                    .map(|x| buf.cell(Position::new(x, y)).map_or("", |c| c.symbol()))
                    .collect::<String>()
            })
            .collect()
    }

    fn make_report(passed: u32, failed: u32, excerpt: Option<&str>) -> VerifyReport {
        VerifyReport {
            id: VerifyReportId::new(),
            step_id: PlanNodeId::new(),
            passed: failed == 0,
            passed_count: passed,
            failed_count: failed,
            skipped_count: 0,
            failure_excerpts: excerpt.map(|s| vec![s.to_string()]).unwrap_or_default(),
            duration_ms: 42,
            hlc: HlcStamp::from_parts(1, 0, 0),
            signals: vec![],
        }
    }

    /// UI-SPEC §11 #6: pass/fail badge rendering.
    #[test]
    fn todo_renders_pass_fail_badge() {
        let mut state = TodoState::new();
        state.record_verify_result("build", &make_report(5, 0, None));
        state.record_verify_result("test", &make_report(3, 2, Some("assertion failed: left == right")));

        let backend = TestBackend::new(60, 10);
        let mut term = Terminal::new(backend).expect("terminal");
        term.draw(|f| TodoPane::render(&mut state, f.area(), f))
            .expect("draw");

        let rows = row_strings(&term);
        let joined = rows.join("\n");
        assert!(
            joined.contains("✓") && joined.contains("5/5"),
            "pass badge [✓ 5/5] must render for all-passing step; got:\n{joined}"
        );
        assert!(
            joined.contains("✗") && joined.contains("2 failed"),
            "fail badge [✗ 2 failed] must render for failing step; got:\n{joined}"
        );
        assert!(
            joined.contains("build") && joined.contains("test"),
            "step names must appear; got:\n{joined}"
        );
    }
}
