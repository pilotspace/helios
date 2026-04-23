//! App state machine + async event loop.
//!
//! **RED STUB** — filled in by Task 2 GREEN commit.
//!
//! Design notes (see UI-SPEC §6, CONTEXT.md D-08/D-10/D-23, TRACE §9):
//! - [`App`] does not own a `Terminal` — drawing is a free function
//!   [`draw`] parameterised over `ratatui::backend::Backend` so tests can
//!   drop in [`ratatui::backend::TestBackend`].
//! - Event-loop code path uses `crossterm::event::EventStream` + biased
//!   `tokio::select!`; handler code path is pure synchronous methods on
//!   `App` so tests can drive the state machine without a runtime.
//! - Terminal is owned by the single task that runs [`run`] — never wrapped
//!   in `Arc<Mutex<_>>` (TRACE §9 bonus pitfall).

#![allow(dead_code, missing_docs)]

use std::time::Instant;

use helios_core::event::AgentEvent;
use ratatui::Terminal;
use ratatui::backend::Backend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::commands::ALPHA_COMMANDS;
use crate::event::{AppEvent, QuitDecision, QuitLatch};
use crate::keymap::{Action, Keymap};
use crate::modal::{ApprovalRequest, ApprovalResponse, PaletteState};
use crate::panes::{
    InputPane, PlanTreeState, StatusState, TodoState, ToolCardStatus, TranscriptState,
};
use crate::render::compute_layout;

/// App state machine states (UI-SPEC §6).
#[derive(Debug)]
pub enum AppState {
    Idle,
    Streaming,
    AwaitingApproval(ApprovalRequest),
    SlashPalette(PaletteState),
    Compacting,
    Cancelled,
    Finished,
}

/// The App — transient state for a single TUI session.
pub struct App {
    pub transcript: TranscriptState,
    pub plan_tree: PlanTreeState,
    pub todo: TodoState,
    pub input: InputPane,
    pub status: StatusState,
    pub keymap: Keymap,
    pub quit_latch: QuitLatch,
    pub state: AppState,
}

impl Default for App {
    fn default() -> Self {
        Self {
            transcript: TranscriptState::new(),
            plan_tree: PlanTreeState::default(),
            todo: TodoState::default(),
            input: InputPane::new(),
            status: StatusState::default(),
            keymap: Keymap::alpha(),
            quit_latch: QuitLatch::default(),
            state: AppState::Idle,
        }
    }
}

impl App {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Handle a key press — dispatches via `Keymap`, then falls through to
    /// modal/input-specific routing. STUB — no-op.
    pub fn on_key(&mut self, _ev: KeyEvent, _now: Instant) {}

    /// Handle a paste blob — STUB.
    pub fn on_paste(&mut self, _s: &str) {}

    /// Handle a resize — STUB (layout recomputed next draw).
    pub fn on_resize(&mut self, _cols: u16, _rows: u16) {}

    /// Handle an `AgentEvent` from the engine — STUB.
    pub fn on_agent_event(&mut self, _ev: AgentEvent) {}

    /// 33 ms tick — STUB.
    pub fn on_tick(&mut self) {}
}

/// Pure draw function — lays out all 5 panes + any active modal.
/// Parameterised over `Backend` so tests can use `TestBackend`.
///
/// # Errors
/// Propagates the backend's draw error verbatim.
pub fn draw<B: Backend>(
    term: &mut Terminal<B>,
    _app: &mut App,
) -> Result<(), <B as Backend>::Error> {
    term.draw(|_f| {})?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::crossterm::event::{KeyEventKind, KeyEventState};
    use tokio::sync::oneshot;

    use super::*;

    fn key(code: KeyCode, mods: KeyModifiers) -> KeyEvent {
        KeyEvent {
            code,
            modifiers: mods,
            kind: KeyEventKind::Press,
            state: KeyEventState::NONE,
        }
    }

    /// UI-SPEC §11 #14: resize → layout recomputes; no panic. Draw must
    /// render at least one non-blank cell (proves actual rendering happened).
    #[test]
    fn resize_relayout_recomputes_panes() {
        let mut app = App::new();
        app.on_resize(40, 20);

        let backend = TestBackend::new(40, 20);
        let mut term = Terminal::new(backend).expect("terminal");
        draw(&mut term, &mut app).expect("draw");

        let buf = term.backend().buffer();
        let has_content = (0..buf.area.height).any(|y| {
            (0..buf.area.width).any(|x| {
                buf.cell(ratatui::layout::Position::new(x, y))
                    .is_some_and(|c| !c.symbol().trim().is_empty())
            })
        });
        assert!(has_content, "draw must render something after resize");
    }

    /// UI-SPEC §11 #10: approval modal renders centered with double-border.
    #[test]
    fn approval_modal_renders_centered() {
        let mut app = App::new();
        let (tx, _rx) = oneshot::channel::<ApprovalResponse>();
        app.state = AppState::AwaitingApproval(ApprovalRequest {
            summary: "Bash: rm -rf node_modules".into(),
            tx,
        });

        let backend = TestBackend::new(80, 24);
        let mut term = Terminal::new(backend).expect("terminal");
        draw(&mut term, &mut app).expect("draw");

        let buf = term.backend().buffer();
        let mut found_double_border = false;
        for y in 0..buf.area.height {
            for x in 0..buf.area.width {
                if let Some(cell) = buf.cell(ratatui::layout::Position::new(x, y)) {
                    let s = cell.symbol();
                    if matches!(s, "╔" | "╗" | "╚" | "╝" | "║" | "═") {
                        found_double_border = true;
                    }
                }
            }
        }
        assert!(
            found_double_border,
            "approval modal must render with double-line border glyphs"
        );
    }

    /// UI-SPEC §11 #11: palette filters on substring — typing 'cl' leaves '/clear' highlighted.
    #[test]
    fn slash_palette_filters_on_substring() {
        let mut app = App::new();
        app.state = AppState::SlashPalette(PaletteState {
            filter: "cl".into(),
            highlight: 0,
        });

        let backend = TestBackend::new(80, 24);
        let mut term = Terminal::new(backend).expect("terminal");
        draw(&mut term, &mut app).expect("draw");

        let buf = term.backend().buffer();
        let mut row_texts: Vec<String> = Vec::new();
        for y in 0..buf.area.height {
            let mut row = String::new();
            for x in 0..buf.area.width {
                if let Some(cell) = buf.cell(ratatui::layout::Position::new(x, y)) {
                    row.push_str(cell.symbol());
                }
            }
            row_texts.push(row);
        }
        let has_clear = row_texts.iter().any(|r| r.contains("/clear"));
        let has_model = row_texts.iter().any(|r| r.contains("/model"));
        assert!(has_clear, "filter 'cl' must keep /clear visible");
        assert!(
            !has_model,
            "filter 'cl' must hide /model (no substring match)"
        );
    }

    /// UI-SPEC §11 #12: Ctrl+R stub key sets a status toast; draw shows it.
    #[test]
    fn stub_toast_replaces_status_bar_2s() {
        let mut app = App::new();
        app.on_key(key(KeyCode::Char('r'), KeyModifiers::CONTROL), Instant::now());

        assert!(
            app.status.toast.is_some(),
            "Ctrl+R must register a status toast"
        );

        let backend = TestBackend::new(80, 24);
        let mut term = Terminal::new(backend).expect("terminal");
        draw(&mut term, &mut app).expect("draw");

        let buf = term.backend().buffer();
        let row0: String = (0..buf.area.width)
            .filter_map(|x| {
                buf.cell(ratatui::layout::Position::new(x, 0))
                    .map(|c| c.symbol().to_string())
            })
            .collect();
        assert!(
            row0.contains("deferred"),
            "status row 0 must show the stub toast text; got {row0:?}"
        );
    }

    /// UI-SPEC §11 #9: bracketed paste inserts newlines without submitting.
    #[test]
    fn bracketed_paste_inserts_newlines_without_submit() {
        let mut app = App::new();
        let transcript_len_before = app.transcript.lines.len();

        app.on_paste("a\nb");

        // Input should now have 2 lines; no submit side-effect on transcript.
        assert_eq!(
            app.input.textarea().lines().len(),
            2,
            "paste with \\n must insert a newline → 2 lines"
        );
        assert_eq!(
            app.transcript.lines.len(),
            transcript_len_before,
            "paste must NOT submit (no transcript growth)"
        );
    }

    /// State transition: Idle + Enter (non-empty input) → Streaming.
    #[test]
    fn enter_submits_input_from_idle_to_streaming() {
        let mut app = App::new();
        app.input.textarea_mut().insert_str("hello");

        app.on_key(key(KeyCode::Enter, KeyModifiers::NONE), Instant::now());

        assert!(
            matches!(app.state, AppState::Streaming),
            "Enter with non-empty input must transition Idle → Streaming"
        );
        assert!(
            app.transcript
                .lines
                .iter()
                .any(|l| matches!(l, crate::panes::transcript::TranscriptLine::User(t) if t == "hello")),
            "transcript must record the submitted user prompt"
        );
    }

    /// AgentEvent::VerifyResult routes into plan_tree.
    #[test]
    fn verify_result_updates_plan_tree() {
        use helios_core::id::{HlcStamp, PlanNodeId, VerifyReportId};

        let mut app = App::new();
        let node_id = PlanNodeId::new();
        app.plan_tree.upsert_step(node_id, None, "Verify");

        let report = helios_core::verify::VerifyReport {
            id: VerifyReportId::new(),
            step_id: node_id,
            passed: true,
            passed_count: 1,
            failed_count: 0,
            skipped_count: 0,
            failure_excerpts: Vec::new(),
            duration_ms: 42,
            hlc: HlcStamp::ZERO,
            signals: Vec::new(),
        };
        app.on_agent_event(AgentEvent::VerifyResult(report));

        let status = app
            .plan_tree
            .nodes
            .iter()
            .find(|n| n.id == node_id)
            .map(|n| n.status);
        assert_eq!(
            status,
            Some(crate::panes::VerifyStatus::Pass),
            "VerifyResult passed must set plan-tree node to Pass"
        );
    }

    /// Ctrl+C double-tap quits (routes through QuitLatch).
    #[test]
    fn double_ctrl_c_within_500ms_requests_quit() {
        let mut app = App::new();
        let t0 = Instant::now();
        app.on_key(key(KeyCode::Char('c'), KeyModifiers::CONTROL), t0);
        assert!(!matches!(app.state, AppState::Finished));
        app.on_key(
            key(KeyCode::Char('c'), KeyModifiers::CONTROL),
            t0 + std::time::Duration::from_millis(200),
        );
        assert!(
            matches!(app.state, AppState::Finished),
            "second Ctrl+C within 500 ms must transition → Finished"
        );
    }
}
