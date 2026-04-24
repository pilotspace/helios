//! Checkpoint scrubber — UI shell for navigating session history.
//!
//! The scrubber is deliberately a *shell* in W1: it defines the
//! [`CheckpointSource`] trait and an in-memory stub, plus the keybinding
//! surface (`←` / `→` / `Space` / `0`). Real wiring into
//! `helios-memory`'s `MemoryPort::as_of` is tracked in `DEFERRED.md`.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};

use crate::theme::Theme;

/// A single scrubbable checkpoint — opaque to the TUI shell.
#[derive(Debug, Clone)]
pub struct Checkpoint {
    /// Short label rendered in the scrubber (e.g. `12:34:07`).
    pub label: String,
    /// Free-form description (e.g. plan summary, tool call).
    pub description: String,
}

/// Pluggable source of checkpoints — the real impl will wrap
/// `MemoryPort::as_of` once `helios-memory` is wired in (DEFERRED).
pub trait CheckpointSource: Send + Sync {
    /// All available checkpoints in chronological order.
    fn checkpoints(&self) -> &[Checkpoint];
}

/// In-memory `CheckpointSource` used by the W1 shell and tests.
#[derive(Debug, Default, Clone)]
pub struct InMemoryCheckpointSource {
    /// Backing storage.
    pub items: Vec<Checkpoint>,
}

impl CheckpointSource for InMemoryCheckpointSource {
    fn checkpoints(&self) -> &[Checkpoint] {
        &self.items
    }
}

/// Runtime state for the scrubber UI.
#[derive(Debug, Default)]
pub struct ScrubberState {
    /// Cursor into the source list. `None` means "now" (rightmost).
    pub cursor: Option<usize>,
    /// Play is engaged — tick advancer steps one frame per second.
    pub playing: bool,
}

impl ScrubberState {
    /// Step cursor one checkpoint earlier.
    pub fn step_back(&mut self, source: &dyn CheckpointSource) {
        let len = source.checkpoints().len();
        if len == 0 {
            return;
        }
        let cur = self.cursor.unwrap_or(len - 1);
        self.cursor = Some(cur.saturating_sub(1));
    }

    /// Step cursor one checkpoint later. Advancing past the last frame
    /// collapses cursor back to `None` ("now").
    pub fn step_forward(&mut self, source: &dyn CheckpointSource) {
        let len = source.checkpoints().len();
        if len == 0 {
            return;
        }
        match self.cursor {
            None => {},
            Some(i) if i + 1 >= len => {
                self.cursor = None;
            },
            Some(i) => {
                self.cursor = Some(i + 1);
            },
        }
    }

    /// Toggle play. Playing is a UX affordance; the actual tick driver
    /// lives in the App loop (deferred).
    pub fn toggle_play(&mut self) {
        self.playing = !self.playing;
    }

    /// Jump to "now" (rightmost).
    pub fn jump_now(&mut self) {
        self.cursor = None;
        self.playing = false;
    }
}

/// Scrubber renderer.
pub struct ScrubberPane;

impl ScrubberPane {
    /// Render the scrubber into `area`. The visualization is a 1-row
    /// progress track plus a status line.
    pub fn render(
        state: &ScrubberState,
        source: &dyn CheckpointSource,
        theme: Theme,
        area: Rect,
        frame: &mut Frame,
    ) {
        if area.width == 0 || area.height == 0 {
            return;
        }
        let items = source.checkpoints();
        let total = items.len();
        let pos = state.cursor.unwrap_or(total.saturating_sub(1));

        // Track: one `·` per checkpoint plus an amber `◆` at the cursor.
        let track_w = area.width.saturating_sub(2) as usize;
        let mut spans: Vec<Span<'_>> = Vec::new();
        let dot = theme.glyph("·").to_string();
        let diamond = if theme.unicode { "◆" } else { "*" };
        let live_style = Style::default()
            .fg(theme.amber)
            .add_modifier(Modifier::BOLD);
        let dim_style = Style::default()
            .fg(theme.warm_gray)
            .add_modifier(Modifier::DIM);
        if total == 0 {
            for _ in 0..track_w {
                spans.push(Span::styled(dot.clone(), dim_style));
            }
        } else {
            // Remap checkpoint cursor to column cursor.
            let col = if track_w == 0 {
                0
            } else if total <= 1 {
                track_w / 2
            } else {
                (pos * (track_w - 1)) / (total - 1)
            };
            for i in 0..track_w {
                if i == col {
                    spans.push(Span::styled(diamond.to_string(), live_style));
                } else {
                    spans.push(Span::styled(dot.clone(), dim_style));
                }
            }
        }

        let title = if state.cursor.is_none() {
            "history (now)".to_string()
        } else {
            format!("history ({}/{})", pos + 1, total)
        };
        let block = Block::default()
            .borders(Borders::ALL)
            .title(title)
            .border_style(Style::default().fg(theme.outer_border()));
        frame.render_widget(Paragraph::new(Line::from(spans)).block(block), area);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(n: usize) -> InMemoryCheckpointSource {
        InMemoryCheckpointSource {
            items: (0..n)
                .map(|i| Checkpoint {
                    label: format!("cp{i}"),
                    description: format!("step {i}"),
                })
                .collect(),
        }
    }

    #[test]
    fn step_back_clamps_at_zero() {
        let src = source(3);
        let mut st = ScrubberState::default();
        st.step_back(&src);
        st.step_back(&src);
        st.step_back(&src);
        st.step_back(&src);
        assert_eq!(st.cursor, Some(0));
    }

    #[test]
    fn step_forward_past_end_collapses_to_now() {
        let src = source(3);
        let mut st = ScrubberState {
            cursor: Some(1),
            playing: false,
        };
        st.step_forward(&src);
        assert_eq!(st.cursor, Some(2));
        st.step_forward(&src);
        assert_eq!(st.cursor, None);
    }

    #[test]
    fn toggle_play_flips_flag() {
        let mut st = ScrubberState::default();
        assert!(!st.playing);
        st.toggle_play();
        assert!(st.playing);
        st.toggle_play();
        assert!(!st.playing);
    }

    #[test]
    fn jump_now_resets_state() {
        let mut st = ScrubberState {
            cursor: Some(0),
            playing: true,
        };
        st.jump_now();
        assert_eq!(st.cursor, None);
        assert!(!st.playing);
    }

    #[test]
    fn empty_source_is_noop_on_steps() {
        let src = source(0);
        let mut st = ScrubberState::default();
        st.step_back(&src);
        st.step_forward(&src);
        assert_eq!(st.cursor, None);
    }
}
