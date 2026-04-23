//! Frame-level layout + draw helpers.
//!
//! Layout is recomputed every frame inside `terminal.draw(|f| …)` — there is
//! NO cached Rect and NO `OnceCell<Rect>` (D-07, TRACE §9 pitfall #3). The
//! `compute_layout` function takes the current frame area and the desired
//! input-pane row count and returns fresh `Rect` values.
//!
//! `draw` wiring across all five panes lands with plan 09-03 (needs the
//! full app state). This plan provides only the layout helper + a
//! `PaneRects` struct so 09-03 can import it without a signature change.

use ratatui::layout::{Constraint, Direction, Layout, Rect};

/// Per-frame pane rectangles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaneRects {
    /// Top row, single line.
    pub status: Rect,
    /// Left middle block (Fill(2)).
    pub transcript: Rect,
    /// Right-top block (Fill(3) of the right column).
    pub plan_tree: Rect,
    /// Right-bottom block (Fill(2) of the right column).
    pub todo: Rect,
    /// Bottom input pane (3–8 rows, clamped).
    pub input: Rect,
}

/// Split `area` into the five-pane layout (UI-SPEC §2).
///
/// * Vertical: 1 row status + flex middle + `input_rows` for input.
/// * Middle split horizontally: transcript (Fill 2) | right column (Fill 1).
/// * Right column split vertically: plan (Fill 3) / todo (Fill 2).
///
/// `input_rows` is clamped to `3..=8` per UI-SPEC §10 INPUT pane.
///
/// Call this inside the `terminal.draw(|f| …)` closure — never cache the
/// result (D-07).
#[must_use]
pub fn compute_layout(area: Rect, input_rows: u16) -> PaneRects {
    let input_rows = input_rows.clamp(3, 8);
    let outer = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Min(0),
            Constraint::Length(input_rows),
        ])
        .split(area);
    let status = outer[0];
    let middle = outer[1];
    let input = outer[2];

    let horiz = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Fill(2), Constraint::Fill(1)])
        .split(middle);
    let transcript = horiz[0];
    let right = horiz[1];

    let right_split = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Fill(3), Constraint::Fill(2)])
        .split(right);

    PaneRects {
        status,
        transcript,
        plan_tree: right_split[0],
        todo: right_split[1],
        input,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// UI-SPEC §2: layout splits a terminal area into the 5 named regions
    /// with: (1) status = top 1 row, (2) input = bottom `input_rows` rows,
    /// (3) transcript left of plan+todo, (4) `plan_tree` above todo.
    #[test]
    fn compute_layout_splits_terminal_into_five_regions() {
        for (w, h, input_rows) in [(80_u16, 24_u16, 3_u16), (120, 40, 5), (200, 60, 8)] {
            let area = Rect::new(0, 0, w, h);
            let r = compute_layout(area, input_rows);

            // Status is the top 1 row.
            assert_eq!(r.status.y, 0, "status at top (w={w}, h={h})");
            assert_eq!(r.status.height, 1, "status 1 row (w={w}, h={h})");
            assert_eq!(r.status.width, w, "status full width (w={w}, h={h})");

            // Input is the bottom `input_rows` rows.
            assert_eq!(
                r.input.height, input_rows,
                "input height = input_rows (w={w}, h={h}, input={input_rows})"
            );
            assert_eq!(
                r.input.y + r.input.height,
                h,
                "input touches bottom (w={w}, h={h})"
            );
            assert_eq!(r.input.width, w, "input full width (w={w}, h={h})");

            // Transcript left of plan/todo; plan above todo.
            assert_eq!(r.transcript.x, 0, "transcript at left edge");
            assert_eq!(r.plan_tree.x, r.transcript.x + r.transcript.width);
            assert_eq!(r.todo.x, r.plan_tree.x);
            assert_eq!(r.todo.y, r.plan_tree.y + r.plan_tree.height);

            // Middle band spans between status and input.
            assert_eq!(r.transcript.y, 1);
            assert_eq!(r.transcript.y + r.transcript.height + input_rows, h);

            // All rects non-empty at the tested sizes.
            for (name, rect) in [
                ("status", r.status),
                ("transcript", r.transcript),
                ("plan_tree", r.plan_tree),
                ("todo", r.todo),
                ("input", r.input),
            ] {
                assert!(
                    rect.width > 0 && rect.height > 0,
                    "{name} rect non-empty (w={w}, h={h}): {rect:?}"
                );
            }
        }
    }

    /// `input_rows` is clamped to 3..=8 even when the caller passes extremes.
    #[test]
    fn compute_layout_clamps_input_rows_between_3_and_8() {
        let area = Rect::new(0, 0, 80, 30);
        assert_eq!(compute_layout(area, 0).input.height, 3);
        assert_eq!(compute_layout(area, 2).input.height, 3);
        assert_eq!(compute_layout(area, 3).input.height, 3);
        assert_eq!(compute_layout(area, 8).input.height, 8);
        assert_eq!(compute_layout(area, 99).input.height, 8);
    }
}
