//! Plan-tree pane — flat `List` with parent-depth indent + status glyph.
//!
//! Flat `Vec<PlanNode>` preserving insertion order; depth computed once at
//! upsert by walking the parent chain (capped at `DEPTH_CAP = 32` to
//! defend against accidental cycles — orphan nodes land at depth 0).
//!
//! Status updates via [`PlanTreeState::set_verify_status`]; the render
//! formats each row as `{"  " * depth}{glyph} {label}` (UI-SPEC §4.2 glyphs
//! — ⏳ / ✓ / ✗ / ⊘).

#![allow(dead_code, missing_docs)]

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Line;
use ratatui::widgets::{Block, Borders, List, ListItem};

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
    #[must_use]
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

    /// Insert or update a plan node. Depth is computed from the parent
    /// chain (capped at `DEPTH_CAP`). If the node already exists, its
    /// `parent` / `label` are replaced and depth is recomputed; `status`
    /// is preserved across upserts so verify-status edits survive plan
    /// revisions (D-22).
    pub fn upsert_step(
        &mut self,
        id: PlanNodeId,
        parent: Option<PlanNodeId>,
        label: impl Into<String>,
    ) {
        let depth = self.depth_for(parent);
        let label = label.into();
        if let Some(existing) = self.nodes.iter_mut().find(|n| n.id == id) {
            existing.parent = parent;
            existing.label = label;
            existing.depth = depth;
            return;
        }
        self.nodes.push(PlanNode {
            id,
            parent,
            label,
            status: VerifyStatus::Pending,
            depth,
        });
    }

    /// Flip the per-node verify status. No-op if the node is not present.
    pub fn set_verify_status(&mut self, id: PlanNodeId, status: VerifyStatus) {
        if let Some(node) = self.nodes.iter_mut().find(|n| n.id == id) {
            node.status = status;
        }
    }

    fn depth_for(&self, mut parent: Option<PlanNodeId>) -> usize {
        let mut depth = 0_usize;
        while let Some(pid) = parent {
            if depth >= Self::DEPTH_CAP {
                return Self::DEPTH_CAP;
            }
            match self.nodes.iter().find(|n| n.id == pid) {
                Some(p) => {
                    depth += 1;
                    parent = p.parent;
                },
                None => break,
            }
        }
        depth
    }
}

pub struct PlanTreePane;

impl PlanTreePane {
    /// Compute the `├─` / `└─` / `│` branch prefix for a node at `idx`
    /// within `nodes`. A node is a "last sibling" at its depth when no
    /// subsequent node shares its depth before the parent chain returns
    /// to a shallower level — the engine caps depth at 3 but the renderer
    /// does not enforce that (it just draws what it gets).
    fn branch_prefix(nodes: &[PlanNode], idx: usize) -> String {
        let me = &nodes[idx];
        if me.depth == 0 {
            return String::new();
        }
        // For each ancestor depth d in [1..=me.depth], emit either `│ ` or
        // two spaces depending on whether there is a later sibling at
        // depth d (meaning the vertical line should continue).
        let mut out = String::new();
        // Walk parent chain backward to collect (depth → has_later_sibling).
        for d in 1..=me.depth {
            let is_last_rung = d == me.depth;
            let has_later = Self::has_later_sibling_at_depth(nodes, idx, d);
            if is_last_rung {
                out.push_str(if has_later { "├─" } else { "└─" });
            } else if has_later {
                out.push_str("│ ");
            } else {
                out.push_str("  ");
            }
        }
        out
    }

    /// Does `nodes` contain a later entry at exactly `depth` before the
    /// render walk pops above `depth`?
    fn has_later_sibling_at_depth(nodes: &[PlanNode], from: usize, depth: usize) -> bool {
        for node in nodes.iter().skip(from + 1) {
            if node.depth < depth {
                return false;
            }
            if node.depth == depth {
                return true;
            }
        }
        false
    }

    pub fn render(state: &mut PlanTreeState, area: Rect, frame: &mut Frame) {
        let items: Vec<ListItem<'_>> = state
            .nodes
            .iter()
            .enumerate()
            .map(|(idx, n)| {
                let prefix = Self::branch_prefix(&state.nodes, idx);
                let line = format!("{prefix}{} {}", n.status.glyph(), n.label);
                ListItem::new(Line::from(line))
            })
            .collect();

        let block = Block::default().borders(Borders::ALL).title("PLAN");
        if items.is_empty() {
            // Empty-state hint (UI-SPEC §10).
            let empty = List::new(vec![ListItem::new(Line::from("(no plan yet)"))]).block(block);
            frame.render_widget(empty, area);
        } else {
            frame.render_widget(List::new(items).block(block), area);
        }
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

    /// Design Brief §Tree-Drawn Subagent Hierarchy: non-root nodes render
    /// with `├─` / `└─` branch glyphs and vertical continuation `│`.
    #[test]
    fn plan_tree_draws_branch_glyphs_for_subagents() {
        let mut state = PlanTreeState::new();
        let root = PlanNodeId::new();
        let mid = PlanNodeId::new();
        let last = PlanNodeId::new();
        state.upsert_step(root, None, "root");
        state.upsert_step(mid, Some(root), "mid");
        state.upsert_step(last, Some(root), "last");

        let backend = TestBackend::new(40, 10);
        let mut term = Terminal::new(backend).expect("terminal");
        term.draw(|f| PlanTreePane::render(&mut state, f.area(), f))
            .expect("draw");

        let rows = dump(&term);
        // The non-last child ("mid") carries the branch `├─`; the last
        // child ("last") carries `└─`.
        let mid_row = rows.iter().find(|r| r.contains("mid")).expect("mid row");
        let last_row = rows
            .iter()
            .find(|r| r.contains("last"))
            .expect("last row");
        assert!(mid_row.contains("├─"), "mid row must carry ├─: {mid_row:?}");
        assert!(last_row.contains("└─"), "last row must carry └─: {last_row:?}");
    }

    /// Plan-acceptance grep + UI-SPEC §11 #5 (ROADMAP success criterion #1):
    /// node glyph flips to ✓ after `VerifyStatus::Pass` is applied.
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
