//! Sun prompt — the brand glyph that sits to the immediate left of the
//! input pane, signalling idle / thinking / streaming.
//!
//! - Idle     → `⊙` warm-white
//! - Thinking → `⊚ ↔ ⊛` 200 ms rotation (amber)
//! - Streaming→ `⊕` solid amber

use std::time::{Duration, Instant};

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::Span;
use ratatui::widgets::Paragraph;

use crate::motion::{MotionMode, SUN_PROMPT_IDLE, SUN_PROMPT_STREAMING, SUN_PROMPT_THINKING};
use crate::theme::Theme;

/// Sun-prompt semantic state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SunPromptState {
    /// Idle — plain `⊙`.
    #[default]
    Idle,
    /// Thinking — rotating `⊚ ↔ ⊛` at 200 ms cadence.
    Thinking,
    /// Streaming — solid `⊕`.
    Streaming,
}

/// Pane state carrying the rotation clock.
#[derive(Debug, Clone)]
pub struct SunPrompt {
    /// Semantic state.
    pub state: SunPromptState,
    /// Current frame within [`SUN_PROMPT_THINKING`].
    pub frame: u64,
    /// Wallclock timestamp of the last frame advance.
    pub last_tick: Instant,
}

impl Default for SunPrompt {
    fn default() -> Self {
        Self {
            state: SunPromptState::Idle,
            frame: 0,
            last_tick: Instant::now(),
        }
    }
}

impl SunPrompt {
    /// Advance the thinking rotation if at least 200 ms has elapsed and
    /// motion is not reduced. No-op otherwise.
    pub fn tick(&mut self, now: Instant, motion: MotionMode) {
        if !matches!(self.state, SunPromptState::Thinking) {
            return;
        }
        if matches!(motion, MotionMode::Reduced) {
            return;
        }
        if now.duration_since(self.last_tick) >= Duration::from_millis(200) {
            self.frame = self.frame.wrapping_add(1);
            self.last_tick = now;
        }
    }

    /// Current glyph — routed through the theme's unicode table.
    ///
    /// Both inputs (`SUN_PROMPT_*` consts, `ascii_fallback`) are `'static`
    /// `&str`, so the returned reference outlives any borrow of `theme`.
    #[must_use]
    pub fn glyph(&self, theme: Theme, motion: MotionMode) -> &'static str {
        let raw: &'static str = match self.state {
            SunPromptState::Idle => SUN_PROMPT_IDLE,
            SunPromptState::Streaming => SUN_PROMPT_STREAMING,
            SunPromptState::Thinking => motion.pick(self.frame, SUN_PROMPT_THINKING),
        };
        if theme.unicode {
            raw
        } else {
            crate::theme::ascii_fallback(raw)
        }
    }
}

/// Render the sun prompt into a 1-column area.
pub struct SunPromptPane;

impl SunPromptPane {
    /// Draw into `area`. Area must be at least 1 row × 1 col.
    pub fn render(
        prompt: &SunPrompt,
        theme: Theme,
        motion: MotionMode,
        area: Rect,
        frame: &mut Frame,
    ) {
        if area.width == 0 || area.height == 0 {
            return;
        }
        let color = match prompt.state {
            SunPromptState::Idle => theme.warm_white,
            SunPromptState::Thinking | SunPromptState::Streaming => theme.amber,
        };
        let modifier = if matches!(prompt.state, SunPromptState::Streaming) {
            Modifier::BOLD
        } else {
            Modifier::empty()
        };
        let glyph = prompt.glyph(theme, motion);
        let span = Span::styled(
            glyph.to_string(),
            Style::default().fg(color).add_modifier(modifier),
        );
        frame.render_widget(Paragraph::new(span), area);
    }
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::layout::Position;

    use super::*;

    fn render_glyph(state: SunPromptState, frame_idx: u64) -> String {
        let theme = Theme::default();
        let motion = MotionMode::Full;
        let prompt = SunPrompt {
            state,
            frame: frame_idx,
            last_tick: Instant::now(),
        };
        let backend = TestBackend::new(1, 1);
        let mut term = Terminal::new(backend).expect("terminal");
        term.draw(|f| SunPromptPane::render(&prompt, theme, motion, f.area(), f))
            .expect("draw");
        let buf = term.backend().buffer();
        buf.cell(Position::new(0, 0))
            .map_or(String::new(), |c| c.symbol().to_string())
    }

    #[test]
    fn idle_renders_dotted_sun() {
        assert_eq!(render_glyph(SunPromptState::Idle, 0), "⊙");
    }

    #[test]
    fn thinking_rotates_between_two_frames() {
        let a = render_glyph(SunPromptState::Thinking, 0);
        let b = render_glyph(SunPromptState::Thinking, 1);
        assert_eq!(a, "⊚");
        assert_eq!(b, "⊛");
    }

    #[test]
    fn streaming_renders_plus_sun() {
        assert_eq!(render_glyph(SunPromptState::Streaming, 0), "⊕");
    }

    #[test]
    fn reduced_motion_locks_thinking_to_frame_zero() {
        let theme = Theme::default();
        let mut p = SunPrompt {
            state: SunPromptState::Thinking,
            frame: 0,
            last_tick: Instant::now().checked_sub(Duration::from_secs(1)).unwrap(),
        };
        let start_frame = p.frame;
        p.tick(Instant::now(), MotionMode::Reduced);
        assert_eq!(p.frame, start_frame, "reduced motion must not advance");
        // Glyph under reduced motion is frame-0 regardless of frame counter.
        let g = p.glyph(theme, MotionMode::Reduced);
        assert_eq!(g, "⊚");
    }

    #[test]
    fn tick_advances_frame_after_200ms() {
        let mut p = SunPrompt {
            state: SunPromptState::Thinking,
            frame: 0,
            last_tick: Instant::now()
                .checked_sub(Duration::from_millis(250))
                .unwrap(),
        };
        p.tick(Instant::now(), MotionMode::Full);
        assert_eq!(p.frame, 1);
    }

    #[test]
    fn tick_does_not_advance_before_200ms() {
        let now = Instant::now();
        let mut p = SunPrompt {
            state: SunPromptState::Thinking,
            frame: 0,
            last_tick: now,
        };
        p.tick(now + Duration::from_millis(50), MotionMode::Full);
        assert_eq!(p.frame, 0);
    }
}
