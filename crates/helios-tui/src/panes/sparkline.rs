//! Cost sparkline — 20-cell unicode block row rendered in the status
//! area to summarize session cost trajectory.
//!
//! Normalization: each cell is sized relative to the session-peak cost,
//! so the row visualizes *rhythm*, not absolute dollars. Initial state
//! (no samples yet) is 20 dim `·` dots, matching the brief.

use std::collections::VecDeque;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::theme::Theme;

/// Fixed cell count for the sparkline — the brief pins 20.
pub const SPARKLINE_CELLS: usize = 20;

/// 8-level block ramp used for the sparkline (eighth block up to full).
pub const BLOCKS: [&str; 8] = ["▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"];

/// Rolling window of cost samples — last [`SPARKLINE_CELLS`] entries.
#[derive(Debug, Clone, Default)]
pub struct SparklineState {
    /// Cost deltas (one per observation). Oldest front, newest back.
    pub samples: VecDeque<f64>,
    /// Peak cost observed this session — used for normalization.
    pub peak: f64,
}

impl SparklineState {
    /// Push a new cost sample and drop the oldest if we exceed the cell cap.
    pub fn push(&mut self, sample: f64) {
        if sample > self.peak {
            self.peak = sample;
        }
        self.samples.push_back(sample);
        while self.samples.len() > SPARKLINE_CELLS {
            self.samples.pop_front();
        }
    }

    /// Resolve each cell to either a dim dot (no sample) or a block rung.
    #[must_use]
    pub fn cells(&self, theme: Theme) -> Vec<(String, Style)> {
        let dot = theme.glyph("·").to_string();
        let dim = Style::default()
            .fg(theme.warm_gray)
            .add_modifier(Modifier::DIM);
        let live = Style::default().fg(theme.amber);

        let mut out = Vec::with_capacity(SPARKLINE_CELLS);
        let pad = SPARKLINE_CELLS.saturating_sub(self.samples.len());
        for _ in 0..pad {
            out.push((dot.clone(), dim));
        }
        // Avoid division by zero: default peak of 1.0 when nothing recorded.
        let peak = if self.peak > 0.0 { self.peak } else { 1.0 };
        #[allow(clippy::cast_precision_loss)]
        let block_len = BLOCKS.len() as f64;
        for s in &self.samples {
            let ratio = (s / peak).clamp(0.0, 1.0);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let mut idx = (ratio * block_len) as usize;
            if idx >= BLOCKS.len() {
                idx = BLOCKS.len() - 1;
            }
            let raw = BLOCKS[idx];
            let glyph = if theme.unicode { raw } else { "#" };
            out.push((glyph.to_string(), live));
        }
        out
    }
}

/// Sparkline renderer — paints exactly [`SPARKLINE_CELLS`] cells.
pub struct SparklinePane;

impl SparklinePane {
    /// Draw into a 1-row area at least [`SPARKLINE_CELLS`] cells wide. If
    /// the supplied area is narrower, as many cells as fit are rendered.
    pub fn render(state: &SparklineState, theme: Theme, area: Rect, frame: &mut Frame) {
        if area.width == 0 || area.height == 0 {
            return;
        }
        let cells = state.cells(theme);
        let spans: Vec<Span<'_>> = cells
            .into_iter()
            .take(area.width as usize)
            .map(|(glyph, style)| Span::styled(glyph, style))
            .collect();
        frame.render_widget(Paragraph::new(Line::from(spans)), area);
    }
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::layout::Position;

    use super::*;

    fn render_row(state: &SparklineState) -> String {
        let theme = Theme::default();
        let backend = TestBackend::new(SPARKLINE_CELLS as u16, 1);
        let mut term = Terminal::new(backend).expect("terminal");
        term.draw(|f| SparklinePane::render(state, theme, f.area(), f))
            .expect("draw");
        let buf = term.backend().buffer();
        (0..SPARKLINE_CELLS as u16)
            .map(|x| buf.cell(Position::new(x, 0)).map_or("", |c| c.symbol()))
            .collect::<String>()
    }

    #[test]
    fn empty_state_renders_twenty_dim_dots() {
        let state = SparklineState::default();
        let row = render_row(&state);
        assert_eq!(row, "·".repeat(SPARKLINE_CELLS));
    }

    #[test]
    fn single_sample_at_peak_renders_one_full_block() {
        let mut state = SparklineState::default();
        state.push(1.0);
        let row = render_row(&state);
        // 19 dim dots then one full block.
        assert!(row.ends_with('█'), "expected trailing █; got {row:?}");
        let dot_count = row.chars().filter(|c| *c == '·').count();
        assert_eq!(dot_count, SPARKLINE_CELLS - 1);
    }

    #[test]
    fn push_retains_only_last_twenty_samples() {
        let mut state = SparklineState::default();
        for i in 0..50 {
            state.push(f64::from(i));
        }
        assert_eq!(state.samples.len(), SPARKLINE_CELLS);
        assert!((state.peak - 49.0).abs() < f64::EPSILON);
    }

    #[test]
    fn zero_peak_does_not_divide_by_zero() {
        let mut state = SparklineState::default();
        state.push(0.0);
        state.push(0.0);
        let _ = render_row(&state); // must not panic
    }
}
