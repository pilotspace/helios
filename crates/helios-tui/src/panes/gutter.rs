//! Radiance gutter — single-column state indicator rendered at the left
//! edge of the input / composing area.
//!
//! Three states:
//! - `Idle`     → `╎` dim warm-gray
//! - `Composing`→ `│` warm-white
//! - `Active`   → `┃` amber (streaming / tool running)

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::motion::{GUTTER_ACTIVE, GUTTER_COMPOSING, GUTTER_IDLE};
use crate::theme::Theme;

/// Semantic gutter state — driven by the App's `AppState`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GutterState {
    /// App is idle (waiting for user).
    #[default]
    Idle,
    /// User is typing in the input pane.
    Composing,
    /// Agent is actively streaming / running a tool.
    Active,
}

/// Renderer for the radiance gutter — 1 column wide, `area.height` tall.
pub struct GutterPane;

impl GutterPane {
    /// Render the gutter into `area`. Theme supplies color + unicode mapping.
    pub fn render(state: GutterState, theme: Theme, area: Rect, frame: &mut Frame) {
        if area.width == 0 || area.height == 0 {
            return;
        }
        let (raw, color, modifier) = match state {
            GutterState::Idle => (GUTTER_IDLE, theme.warm_gray, Modifier::DIM),
            GutterState::Composing => (GUTTER_COMPOSING, theme.warm_white, Modifier::empty()),
            GutterState::Active => (GUTTER_ACTIVE, theme.amber, Modifier::BOLD),
        };
        let glyph = theme.glyph(raw);
        let style = Style::default().fg(color).add_modifier(modifier);
        let lines: Vec<Line<'_>> = (0..area.height)
            .map(|_| Line::from(Span::styled(glyph.to_string(), style)))
            .collect();
        frame.render_widget(Paragraph::new(lines), area);
    }
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::layout::Position;

    use super::*;

    fn render_and_grab(state: GutterState) -> String {
        let theme = Theme::default();
        let backend = TestBackend::new(1, 3);
        let mut term = Terminal::new(backend).expect("terminal");
        term.draw(|f| GutterPane::render(state, theme, f.area(), f))
            .expect("draw");
        let buf = term.backend().buffer();
        (0..3)
            .map(|y| {
                buf.cell(Position::new(0, y))
                    .map_or("", |c| c.symbol())
                    .to_string()
            })
            .collect()
    }

    #[test]
    fn idle_state_renders_idle_glyph_on_every_row() {
        let out = render_and_grab(GutterState::Idle);
        assert_eq!(out, format!("{0}{0}{0}", GUTTER_IDLE));
    }

    #[test]
    fn composing_state_renders_composing_glyph() {
        let out = render_and_grab(GutterState::Composing);
        assert_eq!(out, format!("{0}{0}{0}", GUTTER_COMPOSING));
    }

    #[test]
    fn active_state_renders_active_glyph() {
        let out = render_and_grab(GutterState::Active);
        assert_eq!(out, format!("{0}{0}{0}", GUTTER_ACTIVE));
    }

    #[test]
    fn zero_width_area_is_noop() {
        let theme = Theme::default();
        let backend = TestBackend::new(1, 1);
        let mut term = Terminal::new(backend).expect("terminal");
        // Just verify no panic when area has 0 height
        term.draw(|f| {
            let r = Rect::new(0, 0, 0, 0);
            GutterPane::render(GutterState::Active, theme, r, f);
        })
        .expect("draw");
    }
}
