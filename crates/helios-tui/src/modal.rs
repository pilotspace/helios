//! Modal overlay renderers — approval prompt + slash palette.
//!
//! ## Approval modal (UI-SPEC §7)
//! Double-line magenta border. Rendered centered inside the transcript rect.
//! Width `min(60, transcript_width − 4)`, height 7 rows.
//!
//! ## Slash palette (UI-SPEC §8)
//! Single-line cyan border. Filters [`crate::commands::ALPHA_COMMANDS`] by
//! substring on the `filter` field; highlighted entry has a `▸ ` prefix.
//!
//! TODO(09-04): replace the local [`ApprovalResponse`] enum with
//! `helios_core::ApprovalResponse` once the trait widening lands. The local
//! copy exists because 09-03 and 09-04 run in parallel-safe waves; 09-04 is
//! the owner of the helios-core widening. The crate-level `pub use
//! modal::ApprovalResponse` alias in `lib.rs` is the single choke point for
//! that swap.

use ratatui::Frame;
use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::symbols::border;
use ratatui::text::Line;
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph};
use tokio::sync::oneshot;

use crate::commands::ALPHA_COMMANDS;

/// Approval decision — TODO(09-04) supersede with `helios_core::ApprovalResponse`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalResponse {
    /// User pressed y/Y.
    Approve,
    /// User pressed n/N/Esc.
    Deny,
}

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

/// Render the approval modal with double-line magenta borders.
pub fn render_approval(frame: &mut Frame, area: Rect, req: &ApprovalRequest) {
    let w = 60.min(area.width.saturating_sub(4));
    let modal = centered(area, w, 7);
    frame.render_widget(Clear, modal);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_set(border::DOUBLE)
        .style(Style::default().fg(Color::Magenta))
        .title("APPROVAL");

    let lines = vec![
        Line::from("Tool requests approval"),
        Line::from(""),
        Line::from(req.summary.clone()).style(Style::default().add_modifier(Modifier::BOLD)),
        Line::from(""),
        Line::from("[y] Approve     [n] Deny").alignment(Alignment::Center),
    ];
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
