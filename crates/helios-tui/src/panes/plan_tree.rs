//! Plan-tree pane — flat `List` with parent-depth indent + status glyph.
//!
//! RED-gate stub. GREEN gate wires upsert_step / set_verify_status and
//! actually renders the node lines.

#![allow(dead_code, missing_docs)]

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::widgets::{Block, Borders};

use helios_core::id::PlanNodeId;

/// Per-node verify state (pane-local; view over `PlanStepStatus + VerifyReport`).
/// Glyphs per UI-SPEC §4.2: ⏳ pending, ✓ pass, ✗ fail, ⊘ skip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerifyStatus {
    Pending,
    Pass,
    Fail,
    Skip,
}

impl VerifyStatus {
    pub const fn glyph(self) -> char {
        match self {
            Self::Pending => '⏳',
            Self::Pass => '✓',
            Self::Fail => '✗',
            Self::Skip => '⊘',
        }
    }
}

#[derive(Debug, Clone)]
pub struct PlanNode {
    pub id: PlanNodeId,
    pub parent: Option<PlanNodeId>,
    pub label: String,
    pub status: VerifyStatus,
    pub depth: usize,
}

#[derive(Debug, Default, Clone)]
pub struct PlanTreeState {
    pub nodes: Vec<PlanNode>,
}

impl PlanTreeState {
    const DEPTH_CAP: usize = 32;

    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// STUB: does not insert (so RED test fails).
    pub fn upsert_step(
        &mut self,
        _id: PlanNodeId,
        _parent: Option<PlanNodeId>,
        _label: impl Into<String>,
    ) {
        // stub
    }

    /// STUB: does not set status (so RED test fails).
    pub fn set_verify_status(&mut self, _id: PlanNodeId, _status: VerifyStatus) {
        // stub
    }
}

pub struct PlanTreePane;

impl PlanTreePane {
    pub fn render(_state: &mut PlanTreeState, area: Rect, frame: &mut Frame) {
        // STUB border-only render.
        let block = Block::default().borders(Borders::ALL).title("PLAN");
        frame.render_widget(block, area);
    }
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::layout::Position;

    use super::*;

    fn dump(term: &Terminal<TestBackend>) -> Vec<String> {
        let buf = term.backend().buffer();
        (0..buf.area.height)
            .map(|y| {
                (0..buf.area.width)
                    .map(|x| buf.cell(Position::new(x, y)).map_or("", |c| c.symbol()))
                    .collect::<String>()
            })
            .collect()
    }

    /// UI-SPEC §11 #4: children indent 2 spaces per parent depth.
    #[test]
    fn plan_tree_indents_by_parent_depth() {
        let mut state = PlanTreeState::new();
        let root = PlanNodeId::new();
        let child = PlanNodeId::new();
        let grand = PlanNodeId::new();
        state.upsert_step(root, None, "root");
        state.upsert_step(child, Some(root), "child");
        state.upsert_step(grand, Some(child), "grand");

        let backend = TestBackend::new(40, 10);
        let mut term = Terminal::new(backend).expect("terminal");
        term.draw(|f| PlanTreePane::render(&mut state, f.area(), f))
            .expect("draw");

        let rows = dump(&term);
        let root_row = rows
            .iter()
            .find(|r| r.contains("root"))
            .expect("root label rendered");
        let child_row = rows
            .iter()
            .find(|r| r.contains("child"))
            .expect("child label rendered");
        let grand_row = rows
            .iter()
            .find(|r| r.contains("grand"))
            .expect("grand label rendered");

        let indent = |row: &str, needle: &str| row.find(needle).expect("needle");
        let root_indent = indent(root_row, "root");
        let child_indent = indent(child_row, "child");
        let grand_indent = indent(grand_row, "grand");

        assert!(
            child_indent >= root_indent + 2,
            "child (indent={child_indent}) must be ≥ 2 spaces right of root (indent={root_indent})"
        );
        assert!(
            grand_indent >= child_indent + 2,
            "grand (indent={grand_indent}) must be ≥ 2 spaces right of child (indent={child_indent})"
        );
    }

    /// Plan-acceptance grep + UI-SPEC §11 #5 (ROADMAP success criterion #1):
    /// node glyph flips to ✓ after VerifyStatus::Pass is applied.
    #[test]
    fn test_plan_tree_updates_on_verify_result() {
        let mut state = PlanTreeState::new();
        let id = PlanNodeId::new();
        state.upsert_step(id, None, "build");
        state.set_verify_status(id, VerifyStatus::Pass);

        let backend = TestBackend::new(40, 10);
        let mut term = Terminal::new(backend).expect("terminal");
        term.draw(|f| PlanTreePane::render(&mut state, f.area(), f))
            .expect("draw");

        let rows = dump(&term);
        let build_row = rows
            .iter()
            .find(|r| r.contains("build"))
            .expect("build label rendered");
        assert!(
            build_row.contains('✓'),
            "after set_verify_status(Pass), row must contain ✓; got {build_row:?}"
        );
        assert!(
            !build_row.contains('⏳'),
            "pending glyph must be gone after Pass; got {build_row:?}"
        );
    }
}
