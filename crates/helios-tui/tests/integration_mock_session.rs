//! Scripted 3-turn agent session → TestBackend → insta snapshot (D-30, UI-SPEC §11).
//!
//! This is the TUI-05 completion-gate integration test. It constructs an
//! [`App`] and feeds it a scripted sequence of [`AgentEvent`]s equivalent
//! to what `helios-engine` would emit while driving a `MockModel`
//! through one Plan → Act → Verify pass. The final transcript pane and
//! plan-tree pane buffers are rendered to a [`TestBackend`] and asserted
//! via `insta::assert_snapshot!`.
//!
//! Why not drive `run_interactive()` directly: `run_interactive()` calls
//! `init_terminal()` which requires a real TTY. Headless CI has no TTY.
//! The TUI-05 contract (UI-SPEC §11 integration test row) is "scripted
//! MockModel session → final transcript + plan-tree snapshot" — the
//! behaviour under test is the TUI's rendering of an agent event stream,
//! not the engine's dispatch. Full end-to-end cover (init_terminal +
//! crossterm event ingestion) lives in `TUI_MANUAL_TESTS.md`.
//!
//! The scripted sequence mirrors the canonical 3-turn alpha flow:
//!
//! 1. **Plan turn** — user prompt + assistant text + `PlanStep` for root.
//! 2. **Act turn** — `ToolCall` (transcript tool card) + `PlanStep` child
//!    for the tool step.
//! 3. **Verify turn** — `VerifyResult { passed: true }` flipping the
//!    child + root status glyphs to ✓.

use helios_core::event::{AgentEvent, AssistantMessage};
use helios_core::id::{HlcStamp, MessageId, PlanNodeId, ToolCallId, VerifyReportId};
use helios_core::model::ContentBlock;
use helios_core::tool::ToolCall;
use helios_core::verify::VerifyReport;

use helios_tui::app::{App, draw};

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::layout::Position;

/// Dump the backend buffer as one newline-joined string, one row per line,
/// trailing whitespace stripped — a format insta diffs cleanly.
fn dump(buf: &Buffer) -> String {
    let mut out = String::new();
    for y in 0..buf.area.height {
        let mut row = String::new();
        for x in 0..buf.area.width {
            if let Some(cell) = buf.cell(Position::new(x, y)) {
                row.push_str(cell.symbol());
            }
        }
        let trimmed = row.trim_end().to_string();
        out.push_str(&trimmed);
        out.push('\n');
    }
    out
}

/// UI-SPEC §11 integration row: scripted Plan → Act → Verify session,
/// snapshot the final transcript + plan-tree buffers.
#[test]
fn mock_session_renders_final_transcript_and_plan_tree() {
    let mut app = App::new();

    // Deterministic ids so the plan-tree upsert + verify-result routing
    // line up.
    let root_id = PlanNodeId::new();
    let child_id = PlanNodeId::new();

    // --- Turn 1: Plan --------------------------------------------------
    // User prompt is surfaced by helios-engine → TuiSink as the first
    // transcript entry. The alpha App does not route UserPrompt through
    // on_agent_event yet (see app::on_agent_event — UserPrompt lands in
    // the `_ => {}` catch-all); we push it directly to match what
    // TuiSink ultimately writes to the transcript.
    app.transcript.push_user("Refactor the cache layer.");

    app.on_agent_event(AgentEvent::AssistantMessage(AssistantMessage {
        id: MessageId::new(),
        model: "mock-planner".into(),
        content: vec![ContentBlock::Text {
            text: "I'll plan, then run the tests.".into(),
        }],
        stop_reason: None,
        usage: None,
    }));

    app.on_agent_event(AgentEvent::PlanStep {
        node_id: root_id,
        parent: None,
        summary: "Refactor cache".into(),
    });

    // --- Turn 2: Act ---------------------------------------------------
    app.on_agent_event(AgentEvent::ToolCall {
        call: ToolCall {
            id: ToolCallId::new(),
            name: "Read".into(),
            input: serde_json::json!({ "path": "cache.rs" }),
        },
    });

    app.on_agent_event(AgentEvent::PlanStep {
        node_id: child_id,
        parent: Some(root_id),
        summary: "Read cache.rs".into(),
    });

    // --- Turn 3: Verify ------------------------------------------------
    // Flip child first (the act-step) then the root (overall plan).
    app.on_agent_event(AgentEvent::VerifyResult(VerifyReport {
        id: VerifyReportId::new(),
        step_id: child_id,
        passed: true,
        passed_count: 1,
        failed_count: 0,
        skipped_count: 0,
        failure_excerpts: vec![],
        duration_ms: 12,
        hlc: HlcStamp::from_parts(1, 0, 0),
        signals: vec![],
    }));
    app.on_agent_event(AgentEvent::VerifyResult(VerifyReport {
        id: VerifyReportId::new(),
        step_id: root_id,
        passed: true,
        passed_count: 3,
        failed_count: 0,
        skipped_count: 0,
        failure_excerpts: vec![],
        duration_ms: 42,
        hlc: HlcStamp::from_parts(2, 0, 0),
        signals: vec![],
    }));

    // --- Render whole frame at a deterministic size --------------------
    let backend = TestBackend::new(100, 30);
    let mut term = Terminal::new(backend).expect("TestBackend infallible");
    draw(&mut term, &mut app).expect("draw succeeds");

    let dump_str = dump(term.backend().buffer());

    // Snapshot the whole 100×30 frame — covers transcript, plan-tree,
    // todo, input, status in one diffable fixture.
    insta::assert_snapshot!("mock_session_final_frame", dump_str);

    // Additionally snapshot just the plan-tree pane's row band so a
    // regression in the glyph-flip path fails loudly in isolation. The
    // plan-tree pane sits in the right column (Fill(1) of the middle
    // split's Fill(2)+Fill(1) split) between status row (y=1) and the
    // top of the todo split.
    let plan_tree_band: String = dump_str
        .lines()
        .skip(1) // status
        .take_while(|line| !line.trim_start().starts_with("└")) // until input pane bottom
        .filter(|line| {
            // Heuristic: plan-tree rows contain either the PLAN title,
            // the (no plan yet) hint, or the ✓/⏳/⊘/✗ glyphs.
            line.contains("PLAN")
                || line.contains("Refactor")
                || line.contains("Read cache")
                || line.contains('✓')
                || line.contains('⏳')
        })
        .collect::<Vec<&str>>()
        .join("\n");

    insta::assert_snapshot!("mock_session_plan_tree_band", plan_tree_band);
}
