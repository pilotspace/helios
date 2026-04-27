# Helios Studio vs Claude Desktop / Codex — Competitive Gap Analysis

**Date:** 2026-04-27
**Method:** Code audit + Playwright screenshots + Claude Code source reference

---

## Feature Matrix

### Core Chat (Ship-blocking)

| Feature | Claude Desktop/Code | Codex | Helios | Status |
|---|---|---|---|---|
| Send message + get AI response | Yes | Yes | **FIXED** (was sending empty messages) | DONE |
| Streaming tokens (SSE) | Yes | Yes | Real (24ms batching, Channel API) | DONE |
| Stop generation mid-stream | Yes | Yes | Real (CancellationToken) | DONE |
| Conversation history in API calls | Yes | Yes | **FIXED** (was empty vec) | DONE |
| Message display (user + assistant) | Yes | Yes | **FIXED** (was crashing — infinite re-render) | DONE |
| Session persistence to disk | JSONL files, 30-day retention | Yes | Real (JSON files, atomic writes) | DONE |
| Resume past sessions | /resume command + picker | Yes | Real (resume_session IPC + UI) | DONE |
| Multi-model support (BYOK) | Anthropic + Bedrock + Vertex | OpenAI | 8 providers wired | DONE |
| Model picker | Meta+P | Fixed | Real (Cmd+P shortcut, dropdown, auto/explicit) | DONE |

### Artifacts (Helios differentiator — not in Claude Code/Codex)

| Feature | Claude Desktop/Code | Codex | Helios | Status |
|---|---|---|---|---|
| Multi-artifact pane | N/A | N/A | Real (tab strip, version history) | DONE |
| Artifact renderers (10+) | N/A | N/A | Real (MD, Code, HTML, React, SVG, CSV, etc.) | DONE |
| MVCC artifact versioning | N/A | N/A | Real (InMemoryArtifactStore) | DONE |
| Diff view (per-hunk) | N/A | N/A | Real | DONE |
| Element picker | N/A | N/A | Real | DONE |

### Agent Surface

| Feature | Claude Desktop/Code | Codex | Helios | Status |
|---|---|---|---|---|
| Permission modes | 5 modes (shift+tab cycle) | Accept/Deny | 3 modes (Normal/Plan/Accept-edits) | DONE |
| Plan mode | EnterPlanMode/ExitPlanMode tools | N/A | System instruction injection | DONE |
| Tool call display | Collapsible tool use blocks | Collapsible | Phase-grouped with expand | DONE |
| Approval dialogs | Interactive permission prompt | Single approve | 4-option approval card | DONE |
| Cost tracking | /cost command | N/A | CostTicker + CostUpdate events | DONE |
| Spend cap | N/A | N/A | Real (IPC wired) | DONE |
| Subagent spawning | Agent tool + background tasks | N/A | SubagentPill display | DONE |
| Checkpoints + rewind | /rewind (file + conversation) | N/A | Checkpoint store + rewind IPC | DONE |

### Tools

| Feature | Claude Desktop/Code | Codex | Helios | Status |
|---|---|---|---|---|
| Bash execution | Yes (sandboxed) | Yes | Real (Bash tool via ToolDispatcher, 10-turn loop) | DONE |
| File read/write/edit | Yes | Yes | Real (Read/Write/Edit/Grep tools registered) | DONE |
| Web search | Yes (Anthropic beta) | Yes | Real (WebSearch tool, DuckDuckGo HTML, no API key) | DONE |
| Web fetch | Yes | N/A | Real (WebFetch tool, reqwest HTTP client, 30s timeout) | DONE |
| Tool registry + dispatch | Yes (40+ tools) | Yes | Real (5 tools: Read/Write/Edit/Grep/Bash, multi-turn loop) | DONE |

### Memory

| Feature | Claude Desktop/Code | Codex | Helios | Status |
|---|---|---|---|---|
| Project memory (CLAUDE.md) | Yes (hierarchical) | N/A | Real (JSON persistence, atomic writes) | DONE |
| Auto-memory extraction | Yes (memdir) | N/A | Real (UI + IPC + disk persistence) | DONE |
| Memory citations | N/A | N/A | Real (citation chips, expand) | DONE |
| Incognito mode | N/A | N/A | Real | DONE |
| Context compaction | Yes (auto-compact) | N/A | Real (auto-compact at 80% context) | DONE |

### MCP

| Feature | Claude Desktop/Code | Codex | Helios | Status |
|---|---|---|---|---|
| MCP server management | Yes (7 transport types) | N/A | Real (stdio + HTTP + OAuth) | DONE |
| Built-in MCP servers | N/A | N/A | 3 built-in (artifact, session, memory) | DONE |
| MCP tool deny-list | Yes | N/A | Yes (namespace filtering) | DONE |

### Settings & System

| Feature | Claude Desktop/Code | Codex | Helios | Status |
|---|---|---|---|---|
| Settings panel | /config command | N/A | Real (Linear-style left-nav) | DONE |
| Theme (dark/light) | /theme command | N/A | Real (next-themes) | DONE |
| Command palette | Slash commands | N/A | Real (cmdk, Cmd+K) | DONE |
| Keyboard shortcuts | 50+ bindings | N/A | 15+ bindings | DONE |
| System tray | N/A | N/A | Real (status indicator) | DONE |
| Auto-updater | N/A | N/A | Real (check + install + signature verify) | DONE |
| Session export | /export command | N/A | **FIXED** (wired to IPC) | DONE |

### Onboarding & A11y

| Feature | Claude Desktop/Code | Codex | Helios | Status |
|---|---|---|---|---|
| First-launch experience | API key prompt | API key setup | Real (BYOK + Pro trial + Skip) | DONE |
| Suggestion chips | N/A | N/A | Real (pre-fills composer) | DONE |
| Time-aware greeting | N/A | N/A | Real ("Good morning/afternoon/evening") | DONE |
| ARIA landmarks + labels | N/A (TUI) | N/A | Real (15 a11y tests pass) | DONE |
| Reduced motion | N/A (TUI) | N/A | Real | DONE |
| Skip-to-content | N/A (TUI) | N/A | Real | DONE |

---

## Priority Gaps (ordered by impact) — Updated 2026-04-27

### P0 — Ship-blocking (CLOSED)

1. ~~**Session persistence**~~ — **CLOSED.** JSON files with atomic writes, startup hydration, resume/fork IPC.
2. ~~**Tool dispatch**~~ — **CLOSED.** 5 tools (Read/Write/Edit/Grep/Bash) + WebSearch + WebFetch, multi-turn loop (max 10 turns).
3. ~~**OpenRouter + env-var auto-detection**~~ — **CLOSED (2026-04-27).** OpenRouter added as 9th provider. `OPENROUTER_API_KEY`, `ANTHROPIC_API_KEY`, `OPENAI_API_KEY`, `GEMINI_API_KEY` auto-detected from env on startup.
4. ~~**Tavily WebSearch**~~ — **CLOSED.** `TAVILY_API_KEY` auto-detected from env, falls back to DuckDuckGo.

### P1 — Competitive parity (new gaps from April 2026 research)

| # | Gap | Claude Desktop | Codex | Helios | Effort | Priority |
|---|-----|---------------|-------|--------|--------|----------|
| 5 | **Parallel sessions + worktree isolation** | Per-session Git worktrees, side-by-side view | Thread-per-agent | Single active session | 3-5 days | HIGH |
| 6 | **Real PTY terminal** (A4) | Integrated terminal sharing env | Multiple terminal tabs | Read-only tool log | 2-3 days | HIGH |
| 7 | **Drag-drop pane layout** (A3) | Any-grid drag-drop arrangement | Thread layout | Fixed 3-column | 1-2 days | MEDIUM |
| 8 | **In-app preview MCP** | Dev server + headless browser + DOM inspect | In-app browser + annotation | None | 3-4 days | MEDIUM |
| 9 | **Queued input while agent works** | `!` shell prefix, slash commands queue | Same | None | 0.5 days | MEDIUM |
| 10 | **Cloud routines** (B2) | Cloud-side, laptop can be closed | Thread automations | Frontend scheduler only | 2-3 days | MEDIUM |
| 11 | **Plugin system / marketplace** | Plugin marketplace, community registry | 90+ plugins | None | 5+ days | LOW (v2) |
| 12 | **Dispatch / Remote Control** | Mobile↔desktop bridge | SSH remote TUI | None | 5+ days | LOW (v2) |
| 13 | **Hook system wired to Studio** | 25+ hook events | N/A | Engine-level only | 1-2 days | LOW |

### P2 — Nice-to-have (deferred)

- **Voice input** — Claude Code has push-to-talk. Not planned for Helios v1.
- **Vim mode** — Claude Code has it. Not in Helios scope.
- **Custom .tmTheme** — Codex supports custom themes. Helios has dark/light/system.
- **Thread-per-agent** — Rust ownership model is ideal; planned for Rust harness layer.
- **Computer Use integration** — Both competitors have it. Deferred to v0.2.0.

---

## Gaps Closed (April 27 session)

| Gap | Commit | Description |
|-----|--------|-------------|
| Side chat (⌘+;) | `d6f3151`, `2aebb3e` | Scaffold → functional with IPC streaming |
| Session recap | `fafd8eb` | Context summary on resume |
| Focus View (Ctrl+O) | `259954f` | Distraction-free reading mode |
| Verbosity modes | `018c745` | Verbose/normal/summary cycling |
| Memory auto-recall | `21b2919`, `196f26e` | Keyword extraction + pipeline wiring |
| Schedule executor | `a906708`, `4424bc5` | Time parser, executor hook, settings UI, 31 tests |
| Session filter | `1ca2936` | All/Running/Idle chips in sidebar |
| Task notifications | `1ca2936` | Tauri notification on completion/failure |
| Error boundaries | `b0426ba` | Chat, Artifact, Settings, SideChat wrapped |
| React.memo | `b0426ba` | MessageBubble + SessionRow memoized |
| Keyboard nav | `6d44d9b` | Arrow/Enter in session list |
| Loading skeletons | `1ef9f13` | Sidebar shimmer during hydration |
| PDF renderer | `1bef593` | pdfjs-dist v5, page navigation |
| Session resume in executor | `1bef593` | Thread context preservation |
| Memory suggestions | `6a33d5b` | Memory-based prompt chips on empty state |
| Session persistence | `fa6532f` | JSON files, atomic writes, startup hydration |
| Context auto-compact | `ebff6aa` | Auto-compact at 80% context window |
| Multi-turn tool loop | `fefbb7a` | Tool execution loop with re-invocation |
| /btw ephemeral question | `54ced53` | Send without persisting in session history |
| B2 backend scheduler | (latest) | Rust scheduler service + 4 IPC commands + disk persistence |
| B2 frontend migration | (latest) | Schedule store → backend IPC cache, 31 tests updated |
| In-conversation search | (latest) | Cmd+F floating search bar, match navigation, scroll-to-match |
| Model picker shortcut | (latest) | Cmd+P opens model picker, shared store state |
| Sidebar resize handle | (latest) | Draggable 4px handle, width 180-400px, persisted |
| Memory persistence | (latest) | JSON file persistence with atomic writes, startup hydration |
| Code block copy button | (latest) | Hover-revealed Copy icon on every code block |
| Custom instructions | (latest) | Persisted system prompt in Settings → General |
| Per-message token estimate | (latest) | ~words × 1.3 on completed assistant messages |
| Tool dispatch (P0) | `fefbb7a` | 5 tools (R/W/Edit/Grep/Bash), 10-turn multi-turn loop |
| WebFetch tool | (latest) | HTTP GET with reqwest, 30s timeout, 512KB cap, auto-registered |
| WebSearch tool | (latest) | DuckDuckGo HTML search, no API key, 20 results max |

---

## Remaining Gaps — Detailed Implementation Plans

### GAP-A3: Drag-and-Drop Pane Layout

**What competitors have:** Claude Desktop's April 14 redesign lets users drag-and-drop
terminal, preview, diff viewer, and chat into any grid arrangement.

**Current state:** Shell.tsx has a fixed 3-column layout (Sidebar | ChatPane+TodoPanel | ArtifactPane)
with a Gutter for resize. No drag-drop, no grid rearrangement.

**Implementation plan:**

1. **Library selection:** `react-grid-layout` (13K stars, mature) or `dnd-kit` (11K stars, modern).
   Recommend `react-grid-layout` — it handles persistent layouts, responsive breakpoints, and
   serialization to JSON natively. `dnd-kit` requires building grid logic from scratch.

2. **Layout model:**
   ```ts
   interface PaneLayout {
     id: string;                // "chat" | "terminal" | "artifact" | "todo" | "preview"
     x: number; y: number;     // grid coordinates
     w: number; h: number;     // grid units
     minW?: number; minH?: number;
   }
   ```
   Store in `settings-store.ts` with `persist` middleware → survives restarts.

3. **Files to create/modify:**
   - NEW: `src/components/layout/WorkspaceGrid.tsx` — wraps `<ReactGridLayout>`, renders panes by id
   - NEW: `src/stores/layout-store.ts` — pane positions, presets, persist to localStorage
   - MODIFY: `Shell.tsx` — replace fixed flex layout with `<WorkspaceGrid>`
   - MODIFY: `ChatPane.tsx`, `ArtifactPane.tsx`, `TerminalPanel.tsx`, `TodoPanel.tsx` — accept `style` prop for grid sizing
   - NEW: `src/components/layout/PaneHeader.tsx` — drag handle + minimize/maximize/close per pane

4. **Presets:** Ship 3 default layouts:
   - "Focus" — Chat full-width
   - "Code" — Chat left, Artifact right
   - "Agent" — Chat left, Terminal bottom-right, Todo top-right

5. **Effort:** 1-2 days. Risk: Breaking existing responsive behavior.

6. **Dependencies:** `pnpm add react-grid-layout @types/react-grid-layout`

---

### GAP-A4: Real PTY Terminal (Separate Panel)

**What competitors have:** Claude Desktop has an integrated terminal for running tests/builds.
Codex Desktop has terminal + computer use.

**Current state:** `TerminalPanel.tsx` shows a read-only tool execution log from
`useAgentStore.phaseGroups[].toolCalls[]`. Not an interactive shell. User chose
"separate panel" design (keeps tool log, adds new shell panel).

**Implementation plan:**

1. **Backend — new IPC module:**
   - NEW: `studio/src-tauri/src/ipc/terminal.rs`
     - `spawn_terminal(cwd: String) -> Channel<TerminalEvent>` — spawns a shell PTY
     - `terminal_input(session_id: String, data: String)` — writes to PTY stdin
     - `terminal_resize(session_id: String, cols: u32, rows: u32)` — SIGWINCH
     - `kill_terminal(session_id: String)` — SIGHUP + cleanup
   - MODIFY: `ipc/mod.rs` — add `pub mod terminal;`
   - MODIFY: `lib.rs` — register all 4 commands in `specta_builder()`

2. **PTY crate:** `portable-pty` (not `pty_process`, not Tauri shell plugin).
   `portable-pty` gives a real PTY so `isatty()` returns true, enabling vim/htop/less.
   ```toml
   [dependencies]
   portable-pty = "0.9"
   ```

3. **Backend streaming:**
   ```rust
   pub enum TerminalEvent {
       Output { data: Vec<u8> },
       Exited { code: i32 },
       Error { message: String },
   }
   ```
   Spawn reader task: `tokio::spawn(async { loop { read PTY stdout → channel.send() } })`

4. **Frontend — xterm.js:**
   - `pnpm add xterm @xterm/addon-fit @xterm/addon-web-links`
   - NEW: `src/components/chat/ShellPanel.tsx` (separate from TerminalPanel)
     - Mount `<div ref={termRef}>`, init `new Terminal()`, `fitAddon.fit()`
     - `terminal.onData(data => commands.terminalInput(sessionId, data))`
     - `channel.onmessage = (e) => terminal.write(e.data)`
   - MODIFY: `ChatPane.tsx` — add "Shell" toggle tab next to existing "Terminal"

5. **Lifecycle:**
   - Spawn on panel open, kill on close
   - Handle window resize via `fitAddon.fit()` + `terminal_resize` IPC
   - Default cwd: project root or home directory

6. **Sandbox integration (future):**
   Route through `helios-sandbox` `LocalPtySandbox` when available.
   Log WARN for unsandboxed execution per CLAUDE.md security rules.

7. **Testing:**
   - Backend: integration test with `echo hello` → verify output contains "hello"
   - Backend: unit test for TerminalEvent serialization
   - Frontend: mount test with mocked channel

8. **Effort:** 2-3 days. Risk: PTY crate selection (test `portable-pty` on macOS first),
   xterm.js bundle size (~200KB).

---

### GAP-B2: Cloud Routines / Backend Scheduler

**What competitors have:** Codex Desktop schedules tasks that fire even when the app is
minimized, across days/weeks. Claude Desktop has "Routines" (cloud-side automation,
5-25/day depending on tier). Both preserve conversation thread context.

**Current state:** `useScheduleExecutor` polls with `setInterval(30s)` — frontend-only,
throttled when minimized, dies on app close.

**Implementation plan:**

1. **Backend timer service:**
   - NEW: `studio/src-tauri/src/services/scheduler.rs`
     ```rust
     pub struct Scheduler {
         tasks: Arc<RwLock<Vec<ScheduledTask>>>,
         persistence: Arc<SessionPersistence>,
     }
     
     impl Scheduler {
         pub async fn start(self: Arc<Self>) {
             let mut interval = tokio::time::interval(Duration::from_secs(30));
             loop {
                 interval.tick().await;
                 self.execute_due_tasks().await;
             }
         }
     }
     ```
   - Runs inside `tokio::spawn` — fires reliably even when webview is background/minimized
   - Persists tasks to `{app_data_dir}/schedules.json` (same atomic-write pattern as `SessionPersistence`)

2. **IPC commands:**
   - `schedule_add(prompt, scheduled_at, session_id, project_id) -> ScheduledTaskResponse`
   - `schedule_list() -> Vec<ScheduledTaskResponse>`
   - `schedule_cancel(task_id) -> ()`
   - Remove frontend localStorage persistence — backend is source of truth

3. **Session context on fire:**
   - Load session messages from `SessionManager` before calling model
   - Append scheduled prompt as new user message
   - Stream response into session (persisted for later review)

4. **Notification on completion:**
   - Use Tauri's `app.emit("studio-event", StudioEvent::ScheduleCompleted { .. })`
   - Frontend shows toast + optional system notification

5. **Frontend migration:**
   - `schedule-store.ts` becomes a thin IPC cache (no persist middleware)
   - `useScheduleExecutor` replaced with event listener on `schedule_completed` events
   - `SchedulePanel` calls IPC instead of local store
   - `/schedule` handler in Composer calls `commands.scheduleAdd()` instead of local store

6. **Effort:** 1-2 days. Dependencies: None (Tokio already available).

---

## What Helios Does Better Than Claude Code

1. **Artifact system** — Claude Code has zero artifact support. Helios has 10+ renderers, MVCC versioning, diff view, element picker. This is the core differentiator.
2. **Visual settings** — Linear-style settings panel vs CLI /config command.
3. **Onboarding** — Greeting + suggestion chips + first-launch screen vs bare terminal.
4. **Command palette** — cmdk fuzzy search vs slash commands.
5. **Theme system** — Dark/light/system with live toggle vs /theme command.
6. **MCP UI** — Visual server management vs config file editing.
7. **Agent UX** — Phase groups, subagent pills, cost ticker, spend cap — none exist in Claude Code's UI layer.
