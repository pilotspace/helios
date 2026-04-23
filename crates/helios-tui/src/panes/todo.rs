//! Todo pane — per-step verify-result pass/fail badges (UI-SPEC §10).
//!
//! Each row renders as:
//!   `[✓ passed/total] step_name (dur ms)` when all tests passed, or
//!   `[✗ N failed] step_name (dur ms)` with a dimmed 2nd line of the
//!   first 80 chars of `failure_excerpts[0]` when any test failed.

#![allow(dead_code, missing_docs)]

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem};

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

    /// Capture a verify result for a named step. Replaces any prior row
    /// with the same step name so successive verifies of the same step
    /// don't produce duplicates.
    pub fn record_verify_result(&mut self, step_name: impl Into<String>, report: &VerifyReport) {
        let step_name = step_name.into();
        let excerpt = report.failure_excerpts.first().cloned();
        let row = TodoRow {
            step_name: step_name.clone(),
            passed: report.passed_count,
            failed: report.failed_count,
            duration_ms: report.duration_ms,
            failure_excerpt: excerpt,
        };
        if let Some(existing) = self.rows.iter_mut().find(|r| r.step_name == step_name) {
            *existing = row;
        } else {
            self.rows.push(row);
        }
    }
}

pub struct TodoPane;

impl TodoPane {
    pub fn render(state: &mut TodoState, area: Rect, frame: &mut Frame) {
        let block = Block::default().borders(Borders::ALL).title("TODO");
        if state.rows.is_empty() {
            let empty =
                List::new(vec![ListItem::new(Line::from("(no verify results yet)"))]).block(block);
            frame.render_widget(empty, area);
            return;
        }

        let mut items: Vec<ListItem<'_>> = Vec::with_capacity(state.rows.len());
        for row in &state.rows {
            let total = row.passed + row.failed;
            let badge = if row.failed == 0 {
                format!("[✓ {}/{}]", row.passed, total)
            } else {
                format!("[✗ {} failed]", row.failed)
            };
            let header = Line::from(format!(
                "{} {} ({}ms)",
                badge, row.step_name, row.duration_ms
            ));
            if row.failed > 0
                && let Some(excerpt) = &row.failure_excerpt
            {
                let trimmed: String = excerpt.chars().take(80).collect();
                items.push(ListItem::new(vec![
                    header,
                    Line::from(Span::raw(format!("  {trimmed}"))),
                ]));
                continue;
            }
            items.push(ListItem::new(header));
        }
        frame.render_widget(List::new(items).block(block), area);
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
        state.record_verify_result(
            "test",
            &make_report(3, 2, Some("assertion failed: left == right")),
        );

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
