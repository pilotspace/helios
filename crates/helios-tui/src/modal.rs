//! Modal overlay renderers — approval prompt + slash palette.
//!
//! **RED STUB** — filled in by Task 2 GREEN commit.
//!
//! TODO(09-04): replace the local [`ApprovalResponse`] enum with
//! `helios_core::ApprovalResponse` once the trait widening lands. The local
//! copy exists because 09-03 and 09-04 run in parallel-safe waves; 09-04 is
//! the owner of the helios-core widening.

#![allow(dead_code, missing_docs)]

use ratatui::Frame;
use ratatui::layout::Rect;
use tokio::sync::oneshot;

/// Approval decision — TODO(09-04) supersede with `helios_core::ApprovalResponse`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalResponse {
    Approve,
    Deny,
}

/// Pending tool-approval request.
#[derive(Debug)]
pub struct ApprovalRequest {
    pub summary: String,
    pub tx: oneshot::Sender<ApprovalResponse>,
}

/// Slash-palette runtime state.
#[derive(Debug, Default)]
pub struct PaletteState {
    pub filter: String,
    pub highlight: usize,
}

impl PaletteState {
    #[must_use]
    pub fn visible_indices(&self) -> Vec<usize> {
        // STUB — returns empty; real body filters ALPHA_COMMANDS.
        Vec::new()
    }
}

/// Approval modal renderer (stub — renders nothing).
pub fn render_approval(_frame: &mut Frame, _area: Rect, _req: &ApprovalRequest) {}

/// Slash-palette renderer (stub — renders nothing).
pub fn render_palette(_frame: &mut Frame, _area: Rect, _state: &PaletteState) {}
