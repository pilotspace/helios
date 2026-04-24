//! Modal overlay renderers — approval prompt + slash palette.
//!
//! ## Approval modal (Design Brief §Amber-Ringed Approval)
//! Rounded single-line amber border, `⚠` amber warning glyph, bold key
//! legend `[a] approve / [d] deny / [e] explain / ↵ accept`. Rendered
//! centered inside the transcript rect. Width `min(60, transcript − 4)`,
//! height 7 rows. Legacy `y`/`n`/`Esc` keys remain accepted for
//! back-compat with existing integrations.
//!
//! ## Slash palette (UI-SPEC §8)
//! Single-line cyan border. Filters [`crate::commands::ALPHA_COMMANDS`] by
//! substring on the `filter` field; highlighted entry has a `▸ ` prefix.
//!
//! `ApprovalResponse` is re-exported from `helios_core::traits`.

pub use helios_core::traits::ApprovalResponse;
use ratatui::Frame;
use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::symbols::border;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph};
use tokio::sync::oneshot;

use crate::commands::ALPHA_COMMANDS;
use crate::theme::Theme;

/// Pending tool-approval request routed through the UI command channel.
#[derive(Debug)]
pub struct ApprovalRequest {
    /// One-line summary of the tool and its input ("Bash: rm -rf …").
    pub summary: String,
    /// Oneshot sender the App fulfils when the user answers.
    pub tx: oneshot::Sender<ApprovalResponse>,
}

/// Slash-palette runtime state (filter text + selected row index).
#[derive(Debug, Default)]
pub struct PaletteState {
    /// Substring filter (empty → show all 5 commands).
    pub filter: String,
    /// Highlighted row within the FILTERED list.
    pub highlight: usize,
}

impl PaletteState {
    /// Indices (into [`ALPHA_COMMANDS`]) of the rows the filter admits.
    #[must_use]
    pub fn visible_indices(&self) -> Vec<usize> {
        ALPHA_COMMANDS
            .iter()
            .enumerate()
            .filter(|(_, c)| c.name.contains(&self.filter))
            .map(|(i, _)| i)
            .collect()
    }
}

/// Center a rect of `w × h` inside `area`.
fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(area.width);
    let h = h.min(area.height);
    let x = area.x + area.width.saturating_sub(w) / 2;
    let y = area.y + area.height.saturating_sub(h) / 2;
    Rect {
        x,
        y,
        width: w,
        height: h,
    }
}

/// Render the approval modal with a rounded amber border (Design Brief).
///
/// Uses the default theme for color resolution; [`render_approval_themed`]
/// takes an explicit [`Theme`] when the App threads one through.
pub fn render_approval(frame: &mut Frame, area: Rect, req: &ApprovalRequest) {
    render_approval_themed(frame, area, req, Theme::default());
}

/// Render the approval modal with an explicit theme.
pub fn render_approval_themed(frame: &mut Frame, area: Rect, req: &ApprovalRequest, theme: Theme) {
    let w = 60.min(area.width.saturating_sub(4));
    let modal = centered(area, w, 7);
    frame.render_widget(Clear, modal);

    let amber = theme.amber;
    let warm_white = theme.warm_white;

    let warn_glyph = theme.glyph("⚠");
    let title = Line::from(vec![
        Span::styled(
            format!("{warn_glyph} "),
            Style::default().fg(amber).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            "APPROVAL",
            Style::default().fg(amber).add_modifier(Modifier::BOLD),
        ),
    ]);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_set(border::ROUNDED)
        .border_style(Style::default().fg(amber))
        .style(Style::default().fg(warm_white))
        .title(title);

    // Key-legend spans — each key bracket amber-bold, label warm-white.
    let bold_amber = Style::default().fg(amber).add_modifier(Modifier::BOLD);
    let plain = Style::default().fg(warm_white);
    let legend = Line::from(vec![
        Span::styled("[a]", bold_amber),
        Span::styled(" approve  ", plain),
        Span::styled("[d]", bold_amber),
        Span::styled(" deny  ", plain),
        Span::styled("[e]", bold_amber),
        Span::styled(" explain  ", plain),
        Span::styled("↵", bold_amber),
        Span::styled(" accept", plain),
    ])
    .alignment(Alignment::Center);

    let lines = vec![
        Line::from("Tool requests approval"),
        Line::from(""),
        Line::from(req.summary.clone()).style(Style::default().add_modifier(Modifier::BOLD)),
        Line::from(""),
        legend,
    ];
    // `Color` intentionally referenced to silence unused import when theme
    // lookups supply every color — but keep it available for the palette.
    let _ = Color::Reset;
    frame.render_widget(Paragraph::new(lines).block(block), modal);
}

/// Render the slash-palette modal with a filtered command list.
pub fn render_palette(frame: &mut Frame, area: Rect, state: &PaletteState) {
    let w = 40.min(area.width.saturating_sub(4));
    let h = 8.min(area.height.saturating_sub(2));
    let modal = centered(area, w, h);
    frame.render_widget(Clear, modal);

    let visible = state.visible_indices();
    let items: Vec<ListItem<'_>> = visible
        .iter()
        .map(|i| {
            let c = &ALPHA_COMMANDS[*i];
            ListItem::new(Line::from(format!("{}  {}", c.name, c.help)))
        })
        .collect();

    let block = Block::default()
        .borders(Borders::ALL)
        .title(format!("/{}", state.filter))
        .style(Style::default().fg(Color::Cyan));

    let list = List::new(items)
        .block(block)
        .highlight_symbol("▸ ")
        .highlight_style(Style::default().add_modifier(Modifier::BOLD));
    let mut list_state = ListState::default();
    if !visible.is_empty() {
        list_state.select(Some(state.highlight.min(visible.len().saturating_sub(1))));
    }
    frame.render_stateful_widget(list, modal, &mut list_state);
}
