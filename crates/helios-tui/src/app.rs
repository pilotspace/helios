//! App state machine + async event loop.
//!
//! ## Design (UI-SPEC §6, CONTEXT.md D-08/D-10/D-23, TRACE §9)
//!
//! - [`App`] does **not** own a `Terminal` — drawing is a free function
//!   [`draw`] parameterised over [`Backend`] so tests can swap in
//!   [`ratatui::backend::TestBackend`]. In production `run` owns the
//!   `Terminal` for the duration of the session and passes `&mut` into
//!   [`draw`] on every paint.
//! - Terminal is owned by the single task that runs [`run`] — never wrapped
//!   in `Arc<Mutex<_>>` (TRACE §9 bonus pitfall).
//! - Event-loop code path uses `crossterm::event::EventStream` + biased
//!   `tokio::select!`; handler code path is pure synchronous methods on
//!   `App` so tests drive the state machine without a runtime.
//! - Keybinding dispatch goes through [`Keymap::lookup`] + [`Action`]; the
//!   event loop's key arm is a `match Action {…}` table rather than a deep
//!   match over `KeyCode` (D-36).
//! - `KeyEventKind` filter: [`KeyEventKind::Press`] and
//!   [`KeyEventKind::Repeat`] are dispatched; `Release` is dropped. Repeat
//!   was initially filtered (TRACE §9 pitfall #4) but crossterm 0.29
//!   emits it on kitty-keyboard-protocol / Windows `ConPTY` / `iTerm2`-CSI-u
//!   terminals and dropping it left the TUI fully unresponsive there
//!   (UAT test 8 blocker, plan 09-07). For a chat TUI "hold key" = "tap
//!   repeatedly" is the correct UX.
//! - 33 ms tick drives spinner frames + transcript coalescing (D-08, D-26).

use std::time::{Duration, Instant};

use helios_core::event::AgentEvent;
use ratatui::Frame;
use ratatui::Terminal;
use ratatui::backend::Backend;
use ratatui::crossterm::event::{Event as CtEvent, KeyCode, KeyEvent, KeyEventKind};
use tokio_util::sync::CancellationToken;

use crate::event::{QuitDecision, QuitLatch};
use crate::keymap::{Action, Keymap};
use crate::modal::{
    ApprovalRequest, ApprovalResponse, PaletteState, render_approval, render_palette,
};
use crate::panes::{
    InputPane, PlanTreePane, PlanTreeState, StatusPane, StatusState, TodoPane, TodoState,
    TranscriptPane, TranscriptState, VerifyStatus,
};
use crate::render::compute_layout;

/// App state machine states (UI-SPEC §6).
#[derive(Debug)]
pub enum AppState {
    /// Waiting for user input.
    Idle,
    /// Assistant is streaming a response.
    Streaming,
    /// A tool approval modal is open; user must answer y/n/Esc.
    AwaitingApproval(ApprovalRequest),
    /// The slash palette is open.
    SlashPalette(PaletteState),
    /// A consolidation / compaction pass is running.
    Compacting,
    /// The current operation was cancelled.
    Cancelled,
    /// The session has ended — [`run`] should break the loop.
    Finished,
}

/// The App — transient state for a single TUI session.
pub struct App {
    /// Transcript pane state.
    pub transcript: TranscriptState,
    /// Plan-tree pane state.
    pub plan_tree: PlanTreeState,
    /// Todo pane state.
    pub todo: TodoState,
    /// Input pane (tui-textarea wrapper).
    pub input: InputPane,
    /// Status bar state.
    pub status: StatusState,
    /// Locked alpha keymap.
    pub keymap: Keymap,
    /// Ctrl+C double-tap detector.
    pub quit_latch: QuitLatch,
    /// State-machine cursor.
    pub state: AppState,
    /// Motion mode — `Reduced` silences the spinner tick so
    /// low-vestibular-tolerance users see a still frame.
    pub motion: crate::motion::MotionMode,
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
            motion: crate::motion::MotionMode::default(),
        }
    }
}

impl App {
    /// Build an `App` with default state.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Build an `App` seeded from a [`crate::TuiConfig`]. Currently wires
    /// the motion mode onto `App::motion`; future fields fold in here.
    #[must_use]
    pub fn with_config(config: crate::TuiConfig) -> Self {
        Self {
            motion: config.motion,
            ..Self::default()
        }
    }

    /// Handle a single key press. `now` is injected (not `Instant::now()`
    /// internally) so tests can drive deterministic quit-latch windows.
    ///
    /// ## `KeyEventKind` gate
    ///
    /// Accepts `Press` AND `Repeat`. Crossterm 0.29 delivers `Repeat`
    /// events on several terminals — kitty keyboard protocol, Windows
    /// `ConPTY`, `iTerm2` with CSI u — and filtering it out leaves the TUI
    /// fully unresponsive on those surfaces (UAT 09-UAT.md test 8
    /// "blocker": "I can not do anything" → plan 09-07). For a chat TUI
    /// holding a key should behave identically to tapping it repeatedly;
    /// treating Repeat as Press is both correct and required.
    ///
    /// `Release` remains filtered — pressing and releasing a key must
    /// fire the bound action exactly once (on Press), not twice.
    pub fn on_key(&mut self, ev: KeyEvent, now: Instant) {
        if !matches!(ev.kind, KeyEventKind::Press | KeyEventKind::Repeat) {
            return;
        }

        // Modal states trap focus — route first.
        match &mut self.state {
            AppState::AwaitingApproval(_) => {
                self.handle_approval_key(ev);
                return;
            },
            AppState::SlashPalette(_) => {
                self.handle_palette_key(ev);
                return;
            },
            _ => {},
        }

        // Keymap-dispatched actions.
        if let Some(action) = self.keymap.lookup(&ev) {
            self.dispatch_action(action, now);
            return;
        }

        // Fall-through: forward printable + editing keys to the input pane.
        // Translated manually rather than via `tui_textarea::Input::from`
        // because the Input impl is gated on tui-textarea's own
        // `crossterm` dep, which confuses the type-equality check against
        // `ratatui::crossterm` re-exports in some build configurations.
        if matches!(self.state, AppState::Idle) {
            let ta = self.input.textarea_mut();
            match ev.code {
                KeyCode::Char(c) => ta.insert_char(c),
                KeyCode::Enter => ta.insert_newline(),
                KeyCode::Backspace => {
                    let _ = ta.delete_char();
                },
                KeyCode::Tab => {
                    let _ = ta.insert_str("    ");
                },
                _ => {},
            }
        }
    }

    fn dispatch_action(&mut self, action: Action, now: Instant) {
        match action {
            Action::Submit => self.submit_input(),
            Action::Cancel => self.cancel_current(),
            Action::QuitTap => {
                if self.quit_latch.tap(now) == QuitDecision::Quit {
                    self.state = AppState::Finished;
                }
            },
            Action::CycleMode => {
                self.status.mode = match self.status.mode.as_str() {
                    "default" => "plan".into(),
                    "plan" => "bypass".into(),
                    _ => "default".into(),
                };
            },
            Action::OpenPalette => {
                self.state = AppState::SlashPalette(PaletteState::default());
            },
            Action::StubToast(text) => {
                self.status.toast = Some((text.to_string(), Instant::now()));
            },
            // Approval / palette actions are reachable only from within those
            // modal states; their keymap entries are inert at top level.
            Action::Approve
            | Action::Deny
            | Action::PaletteUp
            | Action::PaletteDown
            | Action::PaletteConfirm
            | Action::PaletteCancel => {},
        }
    }

    fn submit_input(&mut self) {
        let text = self.input.textarea().lines().join("\n");
        if text.trim().is_empty() {
            return;
        }
        self.transcript.push_user(text);
        // Clear input by rebuilding — tui-textarea's clear isn't exposed
        // in its 0.7 API. Swapping out the whole textarea is the cheapest
        // path and matches the "submit clears" UX.
        self.input = InputPane::new();
        self.state = AppState::Streaming;
    }

    fn cancel_current(&mut self) {
        match self.state {
            AppState::Streaming => {
                self.state = AppState::Cancelled;
            },
            AppState::Idle => {
                self.input = InputPane::new();
            },
            _ => {},
        }
    }

    fn handle_approval_key(&mut self, ev: KeyEvent) {
        // Amber-ringed approval modal (Design Brief): primary keys are
        // [a]pprove / [d]eny / [e]xplain / Enter(accept). Legacy y/n/Esc
        // remain accepted so existing integrations keep working.
        let decision = match ev.code {
            KeyCode::Char('a' | 'A' | 'y' | 'Y') | KeyCode::Enter => {
                Some(ApprovalResponse::Approve)
            },
            KeyCode::Char('d' | 'D' | 'n' | 'N') | KeyCode::Esc => Some(ApprovalResponse::Deny),
            KeyCode::Char('e' | 'E') => {
                // Explain is a future hook — treat as "more info requested",
                // keep the modal open for now. W1 shell only.
                None
            },
            _ => None,
        };
        let Some(decision) = decision else {
            return;
        };

        // Swap state back to Idle and send on the oneshot.
        let prev = std::mem::replace(&mut self.state, AppState::Idle);
        if let AppState::AwaitingApproval(req) = prev {
            // `oneshot::Sender::send` consumes self; ignore error if
            // receiver dropped (the agent moved on).
            let _ = req.tx.send(decision);
        }
    }

    fn handle_palette_key(&mut self, ev: KeyEvent) {
        let AppState::SlashPalette(ref mut palette) = self.state else {
            return;
        };
        match ev.code {
            KeyCode::Esc => {
                self.state = AppState::Idle;
            },
            KeyCode::Up => {
                palette.highlight = palette.highlight.saturating_sub(1);
            },
            KeyCode::Down => {
                let visible = palette.visible_indices().len();
                if visible > 0 {
                    palette.highlight = (palette.highlight + 1).min(visible - 1);
                }
            },
            KeyCode::Enter => {
                // For alpha: close palette; command dispatch is a future
                // 09-04 concern (commands return side-effect descriptors).
                self.state = AppState::Idle;
            },
            KeyCode::Backspace => {
                palette.filter.pop();
                palette.highlight = 0;
            },
            KeyCode::Char(c) => {
                palette.filter.push(c);
                palette.highlight = 0;
            },
            _ => {},
        }
    }

    /// Handle a bracketed-paste payload. Newlines are preserved; paste does
    /// NOT submit (UI-SPEC §11 #9, D-28).
    pub fn on_paste(&mut self, s: &str) {
        self.input.insert_paste(s);
    }

    /// Handle a terminal resize — layout is recomputed on every draw per
    /// D-07, so this is effectively a no-op plus a dirty-mark. Kept for
    /// symmetry with the event loop's `Resize` arm and for future hooks.
    #[allow(clippy::unused_self)]
    pub fn on_resize(&mut self, _cols: u16, _rows: u16) {}

    /// Route an `AgentEvent` into the appropriate pane state.
    ///
    /// Per D-23:
    /// - `PlanStep` → upsert into plan tree
    /// - `VerifyResult` → flip plan-tree node status + record todo row
    /// - `Consolidated` → status-bar banner only, no plan-tree mutation
    /// - `AssistantMessage` → coalesce into transcript (alpha: push as a
    ///   single assistant chunk)
    /// - `ToolCall` / `ToolResult` → push/finalize tool cards
    /// - `SessionFinished` / `SessionCancelled` / `SessionError` → state
    ///   transition + transcript notice
    pub fn on_agent_event(&mut self, ev: AgentEvent) {
        match ev {
            AgentEvent::PlanStep {
                node_id,
                summary,
                parent,
            } => {
                self.plan_tree.upsert_step(node_id, parent, summary);
            },
            AgentEvent::VerifyResult(report) => {
                let status = if report.passed {
                    VerifyStatus::Pass
                } else {
                    VerifyStatus::Fail
                };
                self.plan_tree.set_verify_status(report.step_id, status);
                let step_name = self
                    .plan_tree
                    .nodes
                    .iter()
                    .find(|n| n.id == report.step_id)
                    .map_or_else(|| "step".into(), |n| n.label.clone());
                self.todo.record_verify_result(step_name, &report);
            },
            AgentEvent::Consolidated(_) => {
                self.status.toast = Some(("memory consolidated".into(), Instant::now()));
            },
            AgentEvent::AssistantMessage(msg) => {
                // Alpha: flatten all text blocks into a single chunk.
                use helios_core::model::ContentBlock;
                for block in &msg.content {
                    if let ContentBlock::Text { text } = block {
                        self.transcript.push_assistant_chunk(text.clone());
                    }
                }
            },
            AgentEvent::ToolCall { call } => {
                let input_summary = call.input.to_string();
                let trunc: String = input_summary.chars().take(40).collect();
                self.transcript.push_tool_call(
                    call.name.clone(),
                    trunc,
                    crate::panes::ToolCardStatus::Running,
                );
            },
            #[allow(clippy::match_same_arms)]
            AgentEvent::ToolResult(_) => {
                // Tool finalize rendering is 09-04 territory; no-op for alpha.
            },
            AgentEvent::SessionFinished { .. } | AgentEvent::SessionCancelled => {
                self.state = AppState::Idle;
            },
            AgentEvent::SessionError { error } => {
                self.status.toast = Some((format!("error: {error}"), Instant::now()));
            },
            // Stream / ToolProgress / Recalled / AsOfRead / HookFired / UserPrompt —
            // alpha ignores. 09-05 can re-visit.
            _ => {},
        }
    }

    /// 33 ms tick — advance spinner frames, coalesce transcript deltas,
    /// age the quit latch.
    ///
    /// Plan 09-08 wired the status-bar Phase Wheel: `Spinner::tick` is
    /// 80 ms-rate-limited internally, so calling it on every 33 ms tick
    /// is cheap and gives the correct cadence without coupling. The
    /// spinner's render visibility is gated separately in `draw_frame`
    /// via `status.spinner_active`.
    pub fn on_tick(&mut self) {
        // Honor `--motion reduced`: freeze the Phase Wheel spinner so the
        // status bar stays still for users with low vestibular tolerance.
        if matches!(self.motion, crate::motion::MotionMode::Reduced) {
            return;
        }
        self.status.spinner.tick(Instant::now());
    }
}

/// Pure draw function — lays out all 5 panes + any active modal.
/// Parameterised over [`Backend`] so tests can use
/// [`ratatui::backend::TestBackend`].
///
/// # Errors
/// Propagates the backend's draw error verbatim.
pub fn draw<B: Backend>(
    term: &mut Terminal<B>,
    app: &mut App,
) -> Result<(), <B as Backend>::Error> {
    term.draw(|f| draw_frame(f, app))?;
    Ok(())
}

fn draw_frame(f: &mut Frame, app: &mut App) {
    let area = f.area();
    let rects = compute_layout(area, app.input.height_rows());

    // Gate Phase Wheel visibility on active loop work (D-39, plan 09-08).
    app.status.spinner_active = matches!(app.state, AppState::Streaming | AppState::Compacting);

    StatusPane::render(&app.status, rects.status, f);
    TranscriptPane::render(&mut app.transcript, rects.transcript, f);
    PlanTreePane::render(&mut app.plan_tree, rects.plan_tree, f);
    TodoPane::render(&mut app.todo, rects.todo, f);
    app.input.render(rects.input, f);

    // Modal overlays draw over the transcript rect.
    match &app.state {
        AppState::AwaitingApproval(req) => render_approval(f, rects.transcript, req),
        AppState::SlashPalette(state) => render_palette(f, rects.transcript, state),
        _ => {},
    }
}

/// Run the interactive event loop until shutdown or quit.
///
/// Owns a `Terminal` for the full session, reads crossterm events through an
/// [`EventStream`], merges engine events (via `engine_rx`) and a 33 ms tick,
/// and calls [`draw`] after every state mutation.
///
/// # Errors
/// Returns the first IO / backend error encountered. The caller is expected
/// to have installed the crash-safety panic hook before invoking this.
#[allow(dead_code)] // reserved for 09-04 sink wiring; kept here to lock the shape.
pub async fn run<B, S>(
    term: &mut Terminal<B>,
    app: &mut App,
    events: &mut S,
    mut engine_rx: tokio::sync::mpsc::UnboundedReceiver<AgentEvent>,
    cancel: CancellationToken,
) -> Result<(), <B as Backend>::Error>
where
    B: Backend,
    S: futures::Stream<Item = std::io::Result<CtEvent>> + Unpin + Send,
{
    use futures::StreamExt;

    let mut interval = tokio::time::interval(Duration::from_millis(33));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    // Initial paint.
    term.draw(|f| draw_frame(f, app))?;

    loop {
        if matches!(app.state, AppState::Finished) {
            break;
        }

        tokio::select! {
            biased;

            // Cancellation preempts every other arm.
            () = cancel.cancelled() => {
                app.state = AppState::Finished;
            },

            // Crossterm events.
            maybe_ev = events.next() => {
                match maybe_ev {
                    Some(Ok(ct)) => handle_ct_event(app, ct),
                    Some(Err(_)) | None => {
                        // Terminal gone or stream errored — wind down.
                        app.state = AppState::Finished;
                    },
                }
            },

            // Engine → UI event stream.
            maybe_agent = engine_rx.recv() => {
                if let Some(ev) = maybe_agent {
                    app.on_agent_event(ev);
                }
            },

            // 33 ms tick.
            _ = interval.tick() => {
                app.on_tick();
            },
        }

        term.draw(|f| draw_frame(f, app))?;
    }

    Ok(())
}

fn handle_ct_event(app: &mut App, ev: CtEvent) {
    match ev {
        CtEvent::Key(k) => app.on_key(k, Instant::now()),
        CtEvent::Paste(s) => app.on_paste(&s),
        CtEvent::Resize(cols, rows) => app.on_resize(cols, rows),
        CtEvent::FocusGained | CtEvent::FocusLost | CtEvent::Mouse(_) => {},
    }
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::crossterm::event::{KeyEventKind, KeyEventState, KeyModifiers};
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
    /// render at least one non-blank cell.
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

    /// Design Brief §Amber-Ringed Approval: modal renders with a rounded
    /// single-line amber border and shows the `⚠` warning glyph. Legacy
    /// test previously required double-line glyphs — reworked here.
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
        let mut found_rounded_corner = false;
        let mut found_warn_glyph = false;
        for y in 0..buf.area.height {
            for x in 0..buf.area.width {
                if let Some(cell) = buf.cell(ratatui::layout::Position::new(x, y)) {
                    let s = cell.symbol();
                    if matches!(s, "╭" | "╮" | "╰" | "╯") {
                        found_rounded_corner = true;
                    }
                    if s == "⚠" {
                        found_warn_glyph = true;
                    }
                }
            }
        }
        assert!(
            found_rounded_corner,
            "approval modal must render with rounded corners (╭╮╰╯)"
        );
        assert!(
            found_warn_glyph,
            "approval modal must include the ⚠ warning glyph"
        );
    }

    /// UI-SPEC §11 #11: palette substring filter keeps /clear, drops /model.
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
        app.on_key(
            key(KeyCode::Char('r'), KeyModifiers::CONTROL),
            Instant::now(),
        );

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

    /// UI-SPEC §11 #9: bracketed paste preserves newlines and does NOT submit.
    #[test]
    fn bracketed_paste_inserts_newlines_without_submit() {
        let mut app = App::new();
        let transcript_len_before = app.transcript.lines.len();

        app.on_paste("a\nb");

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

    /// State transition: Idle + Enter with non-empty input → Streaming.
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
            app.transcript.lines.iter().any(
                |l| matches!(l, crate::panes::transcript::TranscriptLine::User(t) if t == "hello")
            ),
            "transcript must record the submitted user prompt"
        );
    }

    /// `AgentEvent::VerifyResult` updates the `plan_tree` node status.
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

    /// Gap closure 09-08: in `Streaming` state, `on_tick` (driven by 33 ms
    /// interval in `run`) MUST advance the spinner frame. We seed the
    /// spinner with `last_advance` ≥ 80 ms in the past so a single
    /// `on_tick` triggers an advance.
    #[test]
    fn streaming_state_animates_spinner_on_tick() {
        use crate::panes::spinner::{Spinner, SpinnerKind};

        let mut app = App::new();
        app.state = AppState::Streaming;

        // Seed spinner with last_advance well in the past so tick() advances.
        let past = Instant::now()
            .checked_sub(Duration::from_millis(200))
            .expect("monotonic clock supports 200 ms back-step in test");
        app.status.spinner = Spinner::with_kind(SpinnerKind::Helios, past);
        let glyph_before = app.status.spinner.glyph();

        app.on_tick();

        let glyph_after = app.status.spinner.glyph();
        assert_ne!(
            glyph_before, glyph_after,
            "on_tick during Streaming must advance the spinner frame"
        );
    }

    /// `--motion reduced` must freeze the status-bar spinner on `on_tick`.
    #[test]
    fn reduced_motion_freezes_spinner_on_tick() {
        use crate::panes::spinner::{Spinner, SpinnerKind};

        let mut app = App::with_config(crate::TuiConfig {
            motion: crate::motion::MotionMode::Reduced,
            ..crate::TuiConfig::default()
        });
        app.state = AppState::Streaming;

        let past = Instant::now()
            .checked_sub(Duration::from_millis(500))
            .expect("monotonic clock");
        app.status.spinner = Spinner::with_kind(SpinnerKind::Helios, past);
        let before = app.status.spinner.glyph();

        app.on_tick();
        app.on_tick();
        app.on_tick();

        let after = app.status.spinner.glyph();
        assert_eq!(
            before, after,
            "reduced motion must freeze the spinner glyph (was {before}, became {after})"
        );
    }

    /// Ctrl+C double-tap within 500 ms → Finished.
    #[test]
    fn double_ctrl_c_within_500ms_requests_quit() {
        let mut app = App::new();
        let t0 = Instant::now();
        app.on_key(key(KeyCode::Char('c'), KeyModifiers::CONTROL), t0);
        assert!(!matches!(app.state, AppState::Finished));
        app.on_key(
            key(KeyCode::Char('c'), KeyModifiers::CONTROL),
            t0 + Duration::from_millis(200),
        );
        assert!(
            matches!(app.state, AppState::Finished),
            "second Ctrl+C within 500 ms must transition → Finished"
        );
    }
}
