//! Status pane — single-row summary of session metadata (UI-SPEC §10).
//!
//! Format:
//!   `session {id5} │ {planner}→{executor} │ {mode} │ ↑{in} ↓{out} │ ${cost} │ {MM:SS}`
//!
//! When the rendered line exceeds the pane width, trailing fields are
//! dropped in order (wall-clock first, then cost, tokens, mode, models)
//! until the line fits — the session id always wins (D-27).

#![allow(dead_code, missing_docs)]

use std::time::{Duration, Instant};

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::panes::spinner::{Spinner, SpinnerKind};

#[derive(Debug, Clone)]
pub struct StatusState {
    pub session_id_short: String,
    pub planner_model: String,
    pub executor_model: String,
    pub mode: String,
    pub tokens_in: u64,
    pub tokens_out: u64,
    pub cost_usd: f64,
    pub wall_clock_secs: u64,
    pub toast: Option<(String, Instant)>,
    /// Phase Wheel spinner — D-39 brand glyph driven by `App::on_tick`.
    pub spinner: Spinner,
    /// Render gate: when `true` and `toast` is `None`, the spinner glyph is
    /// prepended to the status line. Set by `draw_frame` based on
    /// `AppState::Streaming | Compacting`.
    pub spinner_active: bool,
}

impl Default for StatusState {
    fn default() -> Self {
        Self {
            session_id_short: "xxxxx".into(),
            planner_model: "opus".into(),
            executor_model: "haiku".into(),
            mode: "default".into(),
            tokens_in: 0,
            tokens_out: 0,
            cost_usd: 0.0,
            wall_clock_secs: 0,
            toast: None,
            spinner: Spinner::with_kind(SpinnerKind::Helios, Instant::now()),
            spinner_active: false,
        }
    }
}

/// Toast duration — UI-SPEC §9: toast replaces the status row for 2 s.
const TOAST_DURATION: Duration = Duration::from_secs(2);

#[allow(clippy::cast_precision_loss)]
fn format_tokens(n: u64) -> String {
    // Precision loss above 2^53 tokens is acceptable — this is a UI format.
    if n >= 1_000_000 {
        let v = n as f64 / 1_000_000.0;
        format!("{v:.1}m")
    } else if n >= 1_000 {
        let v = n as f64 / 1_000.0;
        format!("{v:.1}k")
    } else {
        n.to_string()
    }
}

fn format_wall_clock(secs: u64) -> String {
    let mm = secs / 60;
    let ss = secs % 60;
    format!("{mm:02}:{ss:02}")
}

/// Build the status line with progressive truncation. Returns the
/// longest prefix of fields that fits in `width` columns.
///
/// Priority (always kept): `session {id}`.
/// Dropped from right in order: wall-clock, cost, tokens, mode,
/// models. Separator = ` │ `.
fn build_status_line(state: &StatusState, width: u16) -> String {
    let session = format!("session {}", state.session_id_short);
    let models = format!("{}→{}", state.planner_model, state.executor_model);
    let mode = state.mode.clone();
    let tokens = format!(
        "↑{} ↓{}",
        format_tokens(state.tokens_in),
        format_tokens(state.tokens_out)
    );
    let cost = format!("${:.2}", state.cost_usd);
    let clock = format_wall_clock(state.wall_clock_secs);

    // Try longest first, drop trailing fields until it fits.
    let all = [&session, &models, &mode, &tokens, &cost, &clock];
    let sep = " │ ";
    for take in (1..=all.len()).rev() {
        let joined = all[..take]
            .iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join(sep);
        if joined.chars().count() <= width as usize {
            return joined;
        }
    }
    // Even `session …` is too wide — hard-truncate.
    session.chars().take(width as usize).collect()
}

pub struct StatusPane;

impl StatusPane {
    pub fn render(state: &StatusState, area: Rect, frame: &mut Frame) {
        // Active toast takes priority for 2 s (UI-SPEC §9).
        if let Some((msg, at)) = &state.toast
            && at.elapsed() < TOAST_DURATION
        {
            let para =
                Paragraph::new(msg.clone()).style(Style::default().add_modifier(Modifier::BOLD));
            frame.render_widget(para, area);
            return;
        }
        if state.spinner_active {
            // Glyph + space = 2 cols. Reserve them so truncation still fits.
            let reserved = 2u16;
            let inner = area.width.saturating_sub(reserved);
            let line_text = build_status_line(state, inner);
            let glyph = state.spinner.glyph().to_string();
            let line = Line::from(vec![
                Span::styled(glyph, Style::default().fg(state.spinner.color_hint())),
                Span::raw(" "),
                Span::raw(line_text),
            ]);
            frame.render_widget(Paragraph::new(line), area);
            return;
        }
        let line = build_status_line(state, area.width);
        frame.render_widget(Paragraph::new(line), area);
    }
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::layout::Position;

    use super::*;
    use crate::panes::spinner::{HELIOS_FRAMES, Spinner, SpinnerKind};

    fn row0(term: &Terminal<TestBackend>) -> String {
        let buf = term.backend().buffer();
        (0..buf.area.width)
            .map(|x| buf.cell(Position::new(x, 0)).map_or("", |c| c.symbol()))
            .collect::<String>()
    }

    /// Gap closure 09-08: spinner glyph must render at row 0 when
    /// `spinner_active` is true and there is no toast. The session id must
    /// still survive — spinner is prepended, not replacing.
    #[test]
    fn status_pane_renders_spinner_glyph_when_streaming() {
        let now = Instant::now();
        let state = StatusState {
            session_id_short: "abc12".into(),
            planner_model: "opus".into(),
            executor_model: "haiku".into(),
            mode: "default".into(),
            tokens_in: 0,
            tokens_out: 0,
            cost_usd: 0.0,
            wall_clock_secs: 0,
            toast: None,
            spinner: Spinner::with_kind(SpinnerKind::Helios, now),
            spinner_active: true,
        };

        let backend = TestBackend::new(80, 1);
        let mut term = Terminal::new(backend).expect("terminal");
        term.draw(|f| StatusPane::render(&state, f.area(), f))
            .expect("draw");
        let row = row0(&term);

        let glyph = HELIOS_FRAMES[0].to_string();
        assert!(
            row.contains(&glyph),
            "row 0 must contain Helios frame-0 glyph {glyph:?}; got {row:?}"
        );
        assert!(
            row.contains("session abc12"),
            "session id must be preserved with spinner prepended; got {row:?}"
        );
    }

    /// Gap closure 09-08: when `spinner_active` is false, the spinner glyph
    /// MUST NOT render — keeps idle state visually quiet.
    #[test]
    fn status_pane_omits_spinner_when_inactive() {
        let now = Instant::now();
        let state = StatusState {
            session_id_short: "abc12".into(),
            planner_model: "opus".into(),
            executor_model: "haiku".into(),
            mode: "default".into(),
            tokens_in: 0,
            tokens_out: 0,
            cost_usd: 0.0,
            wall_clock_secs: 0,
            toast: None,
            spinner: Spinner::with_kind(SpinnerKind::Helios, now),
            spinner_active: false,
        };

        let backend = TestBackend::new(80, 1);
        let mut term = Terminal::new(backend).expect("terminal");
        term.draw(|f| StatusPane::render(&state, f.area(), f))
            .expect("draw");
        let row = row0(&term);
        let glyph = HELIOS_FRAMES[0].to_string();
        assert!(
            !row.starts_with(&glyph),
            "inactive spinner must not render glyph; got {row:?}"
        );
    }

    /// UI-SPEC §11 #7: status truncates from the RIGHT; session id preserved.
    #[test]
    fn status_bar_truncates_right_first() {
        let state = StatusState {
            session_id_short: "abc12".into(),
            planner_model: "opus-4.7".into(),
            executor_model: "haiku-4.5".into(),
            mode: "plan".into(),
            tokens_in: 12_400,
            tokens_out: 3_200,
            cost_usd: 1.23,
            wall_clock_secs: 125,
            toast: None,
            spinner: Spinner::with_kind(SpinnerKind::Helios, Instant::now()),
            spinner_active: false,
        };

        // Narrow width: must truncate trailing fields but keep session id.
        let backend = TestBackend::new(24, 1);
        let mut term = Terminal::new(backend).expect("terminal");
        term.draw(|f| StatusPane::render(&state, f.area(), f))
            .expect("draw");
        let narrow = row0(&term);
        assert!(
            narrow.contains("abc12"),
            "session id prefix must survive truncation; got: {narrow:?}"
        );
        assert!(
            !narrow.contains("02:05"),
            "wall-clock should be dropped first in narrow mode; got: {narrow:?}"
        );

        // Wide width: all fields present.
        let backend = TestBackend::new(120, 1);
        let mut term = Terminal::new(backend).expect("terminal");
        term.draw(|f| StatusPane::render(&state, f.area(), f))
            .expect("draw");
        let wide = row0(&term);
        assert!(wide.contains("abc12"), "session id in wide: {wide:?}");
        assert!(wide.contains("02:05"), "wall clock MM:SS in wide: {wide:?}");
        assert!(wide.contains("plan"), "mode in wide: {wide:?}");
    }
}
