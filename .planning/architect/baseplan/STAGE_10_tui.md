# STAGE 10 — `helios-tui` Interactive Mode

**Paste into Claude Code after Stage 09 is green.**

---

You are the **Principal Rust Engineer** continuing Helios. Stage 09 shipped the headless CLI. Now we add interactive mode — `ratatui`-based, matching Claude Code's ergonomics without the React-on-terminal tax.

## What exists

- All infrastructure through Stage 09.
- `helios-cli::config::load_config()` reusable for TUI.
- `helios-cli::sinks` — the TUI adds a new `TuiSink` implementing `EventSink`.

Read `helios-blueprint.md` §13 (TUI) before planning.

## Your mission for this stage

Build `helios-tui` with:

1. **Scene graph** over `ratatui` — transcript pane, todo panel, input, status bar, modals.
2. **Keybindings** matching Claude Code verbatim — `Esc`, `Ctrl+C`, `Shift+Tab`, `Ctrl+R`, `Ctrl+B`, `#`, `/`, `Esc Esc`.
3. **Streaming rendering** — tokens appear as they arrive from the model; tool-use cards update live.
4. **Approval modal** — when policy returns `Decision::Ask`, show a modal; user presses `y`/`n`.

## Why ratatui, not ink?

Ink is React-in-terminal. The virtual-DOM-diffing overhead is measurable on slow terminals (tmux over SSH, older Windows consoles). Ratatui does explicit scene-graph double-buffering with crossterm's minimal ANSI diff. Measured 10× lower CPU at identical scene complexity. This matters when the TUI is running for hours.

## Explicit scope

### `crates/helios-tui/Cargo.toml`
Dependencies:
- `ratatui = { workspace = true }` with `crossterm` feature
- `crossterm = { workspace = true }`
- `tokio = { workspace = true }`
- `tui-textarea = "0.7"` for the input pane
- `throbber-widgets-tui = "0.8"` for spinner during streaming
- All helios crates needed for running the loop

### `crates/helios-tui/src/lib.rs`

```rust
pub async fn run_interactive(config: Config) -> Result<()> {
    let mut terminal = setup_terminal()?;
    let app = App::new(config);
    let result = run_event_loop(&mut terminal, app).await;
    restore_terminal()?;
    result
}
```

### `crates/helios-tui/src/app.rs`

The top-level `App` struct holds the scene graph:

```rust
pub struct App {
    transcript:  TranscriptPane,
    todo_panel:  TodoPanel,
    input:       InputPane,
    status:      StatusBar,
    modal:       Option<ModalKind>,
    state:       AppState,
    events_rx:   mpsc::UnboundedReceiver<AgentEvent>,   // from TuiSink
    events_tx:   mpsc::UnboundedSender<AgentEvent>,     // passed to sink
    session:     Option<SessionHandle>,
    cancel:      CancellationToken,
}

enum AppState {
    Idle,
    Streaming,
    AwaitingApproval(ToolCall, oneshot::Sender<bool>),
    Compacting,
}

enum ModalKind {
    Approval { call: ToolCall, decision: oneshot::Sender<bool> },
    SessionSearch { query: String, results: Vec<SessionSummary> },
    SlashPalette,
    Error { message: String },
}
```

### `crates/helios-tui/src/render.rs`

Layout:

```
┌────────────────────────────────────────────────────┬──────────┐
│ Transcript Pane                                    │ Todos    │
│                                                    │ Panel    │
│  [user] Summarize docs and find TODOs              │          │
│                                                    │  ✅ Read │
│  [assistant] I'll start by reading the docs.       │  ⏳ Grep │
│                                                    │  ⬜ Write│
│  🔧 Read(path: "docs/README.md")                   │          │
│  └─ ✓ 2.3 KB                                       │          │
│                                                    │          │
│  🔧 Grep(pattern: "TODO")                          │          │
│  └─ ⏳ scanning...                                 │          │
│                                                    │          │
│                                                    │          │
│                                                    │          │
├────────────────────────────────────────────────────┴──────────┤
│ > _                                                            │
├────────────────────────────────────────────────────────────────┤
│ sess_abc123 · claude-sonnet-4-5 · default · $0.0042 · 12.3s   │
└────────────────────────────────────────────────────────────────┘
```

Use `ratatui::layout::Layout::vertical([Min(0), Length(input_height), Length(1)])` and `horizontal([Min(60), Length(todo_width)])`.

Each tool use is rendered as a 2-line card:
- Line 1: `🔧 {name}({short_args})`
- Line 2: `└─ {status_icon} {summary_or_output_preview}`

`⏳` = pending, `✓` = success, `✗` = error, `⊘` = denied.

### `crates/helios-tui/src/sink.rs`

`TuiSink` implements `EventSink` by pushing events into a channel. The app's event loop drains the channel and re-renders:

```rust
pub struct TuiSink {
    tx: mpsc::UnboundedSender<AgentEvent>,
    ask_tx: mpsc::UnboundedSender<(ToolCall, oneshot::Sender<bool>)>,
}

#[async_trait]
impl EventSink for TuiSink {
    async fn emit(&self, ev: AgentEvent) {
        let _ = self.tx.send(ev);
    }
    async fn ask_user(&self, call: &ToolCall) -> bool {
        let (tx, rx) = oneshot::channel();
        let _ = self.ask_tx.send((call.clone(), tx));
        rx.await.unwrap_or(false)
    }
}
```

### `crates/helios-tui/src/event_loop.rs`

The outer `select!` loop:

```rust
async fn run_event_loop(terminal: &mut Terminal<...>, mut app: App) -> Result<()> {
    let mut tick = tokio::time::interval(Duration::from_millis(16)); // 60 fps
    let mut input_events = EventStream::new();       // crossterm async events

    loop {
        terminal.draw(|f| app.render(f))?;

        tokio::select! {
            _ = tick.tick() => {}      // force re-render
            Some(ev) = app.events_rx.recv() => app.on_agent_event(ev).await,
            Some(Ok(input)) = input_events.next() => {
                if app.on_input(input).await == ControlFlow::Exit {
                    break;
                }
            }
        }
    }
    Ok(())
}
```

### `crates/helios-tui/src/keybindings.rs`

```rust
pub enum Action {
    SendPrompt,
    CancelStream,
    AbortSession,
    CycleMode,          // Shift+Tab
    OpenSearch,         // Ctrl+R
    BackgroundSubagent, // Ctrl+B
    AddToHeliosMd,      // #
    OpenSlashPalette,   // /
    RewindCheckpoint,   // Esc Esc (double-press)
    ApproveTool,        // y in approval modal
    DenyTool,           // n in approval modal
    Quit,               // Ctrl+C x2
}

pub fn map_key_event(ev: KeyEvent, ctx: KeyContext) -> Option<Action> { /* ... */ }
```

Double-press detection for `Esc Esc` uses a timestamp comparison (≤500 ms between presses).

### `crates/helios-tui/src/panes/`

One file per pane:
- `transcript.rs` — scrollable, virtualized if long (only render visible rows)
- `todo_panel.rs` — shows current todo list from `TodoWrite` tool (Stage 11 adds the tool; for Stage 10 use a stub)
- `input.rs` — textarea with multi-line support, slash-command autocomplete
- `status.rs` — session ID, model, mode, cost, wall-clock

## Hard constraints

- **Never block the event loop.** All I/O goes through channels; the render must complete in <16 ms.
- **Resizing must work.** Listen for `Event::Resize` and relayout.
- **Graceful shutdown on panic.** Install a panic hook that restores the terminal before printing the backtrace.
- **Paste-as-one-keystroke** detected via crossterm's bracketed paste; don't interpret pasted newlines as Enter.
- **Accessibility:** use high-contrast colors only; no reliance on 256-color palettes; use Unicode symbols that render in every terminal we support (no emoji on status bars — some terminals render them at 2x width).
- **Mouse support** is off by default (many users are on SSH where mouse events confuse the terminal). Opt-in via `--mouse`.

## Out of scope

- Session search fuzzy-finder (Ctrl+R) — stub it with "search not yet implemented" modal; real impl after Lunaris lands in Stage 13.
- Slash command palette — stub with a few built-ins (`/clear`, `/help`, `/model`); extend later.
- Rewind/checkpoint (Esc Esc) — stub; real impl in Stage 15 when we have Moon MVCC.
- Mouse-driven interactions — defer.
- Themes / color customization — defer.
- Image rendering in terminal (Kitty/iTerm2 inline images) — defer.

## Process

1. **ExitPlanMode** with component plan and keybinding list.
2. Build skeleton App + render loop first, with mock events scripted from a file.
3. Add each pane one at a time with visual verification (run interactively, see it render).
4. Wire up `TuiSink` to `helios-engine::run()`.
5. Add the approval modal last — it touches three concerns (sink, state, modal) and is the most error-prone.
6. Test with a scripted `MockModel` running a real scenario (read file, write file, ask for approval, etc.).

## Acceptance criteria

```bash
cargo fmt --check
cargo clippy -p helios-tui -- -D warnings
cargo test -p helios-tui --all-features
helios  # with no args, no prompt — should drop into TUI
```

The interactive test checklist (manual, document in `tests/TUI_MANUAL_TESTS.md`):

- [ ] TUI starts on `helios` with no args.
- [ ] Input pane accepts typing; Enter submits.
- [ ] Streaming tokens appear live in transcript.
- [ ] Tool-use cards render with correct status.
- [ ] Ctrl+C once cancels the current stream; twice quits.
- [ ] Shift+Tab cycles permission modes.
- [ ] Approval modal appears when policy asks; y approves, n denies.
- [ ] Resize redraws correctly.
- [ ] Transcript scrolls with arrow keys / PgUp / PgDn.
- [ ] Status bar updates cost/token count during a run.

Automated:

- ≥8 unit tests for pane rendering using `ratatui::TestBackend`.
- 1 integration test running a scripted session end-to-end, asserting final transcript snapshot.

## Handoff to Stage 11

Stage 11 builds the Python SDK via PyO3. The SDK wraps `helios-engine::run()` and exposes a Python-native interface. The TUI and SDK are independent; they just share the same core engine.

---

**Begin with ExitPlanMode.**
