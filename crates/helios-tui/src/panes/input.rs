//! Input pane — wraps `tui_textarea::TextArea`.
//!
//! Plan 09-02 scope: struct + `height_rows()` + `render()`. The bracketed-
//! paste / event wiring belongs to 09-03.
//!
//! # Rendering adaptation
//!
//! `tui-textarea 0.7` is pinned to `ratatui 0.29`, whose `Widget` trait lives
//! in `ratatui_widgets 0.1`. Our crate uses `ratatui 0.30`, whose `Widget`
//! trait lives in `ratatui_core 0.1`. The two traits are nominally identical
//! but not interchangeable — `TextArea::widget()` cannot be passed to the
//! 0.30 `Frame::render_widget`. Until tui-textarea ships a 0.30-compatible
//! release (or we adopt a forked shim), `render` renders the textarea's
//! text content as a bordered `Paragraph`. 09-03 will reassess once event
//! wiring is in place; the `textarea()` / `textarea_mut()` accessors keep
//! the real textarea state available for event-driven edits.

#![allow(dead_code, missing_docs)]

use ratatui::Frame;
use ratatui::layout::{Position, Rect};
use ratatui::widgets::{Block, Borders, Paragraph};
use tui_textarea::TextArea;

pub struct InputPane {
    textarea: TextArea<'static>,
}

impl Default for InputPane {
    fn default() -> Self {
        Self::new()
    }
}

impl InputPane {
    #[must_use]
    pub fn new() -> Self {
        Self {
            textarea: TextArea::default(),
        }
    }

    /// Underlying textarea (read-only access for 09-03 event loop).
    #[must_use]
    pub fn textarea(&self) -> &TextArea<'static> {
        &self.textarea
    }

    /// Mutable access — 09-03 drives input events through this.
    pub fn textarea_mut(&mut self) -> &mut TextArea<'static> {
        &mut self.textarea
    }

    /// Pane height in rows, clamped to `3..=8` (grows with content).
    #[must_use]
    pub fn height_rows(&self) -> u16 {
        let lines = u16::try_from(self.textarea.lines().len()).unwrap_or(u16::MAX);
        lines.clamp(3, 8)
    }

    /// Insert a paste blob verbatim, including embedded newlines.
    /// 09-03 wires this to `Event::Paste` from crossterm.
    pub fn insert_paste(&mut self, s: &str) {
        for c in s.chars() {
            if c == '\n' {
                self.textarea.insert_newline();
            } else {
                self.textarea.insert_char(c);
            }
        }
    }

    pub fn render(&self, area: Rect, frame: &mut Frame) {
        // ratatui-0.30 ↔ ratatui-0.29 Widget-trait split — see module docs.
        let body: String = self.textarea.lines().join("\n");
        let block = Block::default().borders(Borders::ALL).title("INPUT");
        frame.render_widget(Paragraph::new(body).block(block), area);

        // Cursor positioning — the Paragraph fallback doesn't own cursor
        // state, so we compute it from textarea state and place it via
        // frame.set_cursor_position. Without this call ratatui hides the
        // cursor each draw, leaving the input pane cursor-less.
        // See 09-02 SUMMARY deviation #1 and UAT test 7 ("no cursor").
        let (row, col) = self.textarea.cursor();
        // Borders consume one cell on each side; clamp cursor to the
        // drawable interior so an over-long line or over-tall content
        // doesn't paint the cursor outside the pane's Rect. This trades
        // correct horizontal/vertical scrolling (not implemented by our
        // Paragraph fallback) for a visually pinned edge cursor, which is
        // acceptable for the alpha. Proper scrolling lands when upstream
        // tui-textarea ships a ratatui-0.30-compatible widget.
        let max_x = area.x + area.width.saturating_sub(2);
        let max_y = area.y + area.height.saturating_sub(2);
        let cx = (area.x + 1 + u16::try_from(col).unwrap_or(u16::MAX)).min(max_x);
        let cy = (area.y + 1 + u16::try_from(row).unwrap_or(u16::MAX)).min(max_y);
        frame.set_cursor_position(Position::new(cx, cy));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::layout::Position;

    /// RED gate for plan 09-09 (UAT test 7 "no cursor").
    ///
    /// After rendering, the terminal cursor MUST be positioned at the text-
    /// entry point within the input pane's bordered interior. For content
    /// `"hello"` in `Rect { x:0, y:4, w:30, h:4 }`, `textarea.cursor()`
    /// returns `(0, 5)` and the expected terminal position is
    /// `Position::new(0+1+5, 4+1+0)` = `Position::new(6, 5)`.
    #[test]
    fn input_pane_sets_cursor_at_text_entry_position() {
        let backend = TestBackend::new(30, 10);
        let mut terminal = Terminal::new(backend).expect("TestBackend terminal");
        let mut pane = InputPane::new();
        pane.textarea_mut().insert_str("hello");

        terminal
            .draw(|f| pane.render(Rect::new(0, 4, 30, 4), f))
            .expect("draw succeeds");

        let got = terminal
            .get_cursor_position()
            .expect("backend cursor position");
        assert_eq!(got, Position::new(6, 5), "cursor after 'hello'");
    }

    /// RED gate for plan 09-09 multi-line case.
    ///
    /// `"line1"` + newline + `"ab"` → `textarea.cursor() == (1, 2)`.
    /// Expected terminal position in `Rect { x:0, y:4, w:30, h:5 }` is
    /// `Position::new(0+1+2, 4+1+1)` = `Position::new(3, 6)`.
    #[test]
    fn input_pane_cursor_follows_newline() {
        let backend = TestBackend::new(30, 10);
        let mut terminal = Terminal::new(backend).expect("TestBackend terminal");
        let mut pane = InputPane::new();
        pane.textarea_mut().insert_str("line1");
        pane.textarea_mut().insert_newline();
        pane.textarea_mut().insert_str("ab");
        assert_eq!(pane.textarea().cursor(), (1, 2), "pre-render cursor state");

        terminal
            .draw(|f| pane.render(Rect::new(0, 4, 30, 5), f))
            .expect("draw succeeds");

        let got = terminal
            .get_cursor_position()
            .expect("backend cursor position");
        assert_eq!(got, Position::new(3, 6), "cursor after newline + 'ab'");
    }

    /// UI-SPEC §11 #8: input pane grows from 3 rows to 8 rows as content
    /// lines exceed 3. `height_rows()` is clamped to `3..=8`.
    #[test]
    fn input_grows_from_3_to_8_rows() {
        let mut pane = InputPane::new();
        // Default (empty textarea is one empty line): at the 3-row floor.
        assert_eq!(pane.height_rows(), 3, "empty input sits at 3-row floor");

        // Insert 5 newlines → 6 lines of content → grows to 6 rows.
        pane.insert_paste("a\nb\nc\nd\ne\nf");
        assert_eq!(
            pane.height_rows(),
            6,
            "6 content lines should grow pane to 6 rows"
        );

        // Add enough newlines to exceed the 8-row ceiling.
        pane.insert_paste("\ng\nh\ni\nj\nk\nl\nm");
        assert_eq!(
            pane.height_rows(),
            8,
            "pane must clamp to the 8-row ceiling"
        );
    }
}
