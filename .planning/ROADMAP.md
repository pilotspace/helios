# Roadmap: Helios

## Overview

Helios ships in two milestones. v0.1.0-alpha delivered the memory-first engine foundation (11 Rust crates, Plan-Act-Verify-Reflect loop, typestate session, Lunaris memory, two-tier model orchestration, microsandbox, benchmarks, CLI, TUI). v1.0 Helios Studio builds the product layer on top: a Tauri 2 desktop application with chat-first interface, multi-artifact generation with 9 renderers, real diff, inline editing, project-scoped auditable memory, agent surface with progressive disclosure, BYOK model providers, and MCP integration.

---

<details>
<summary>v0.1.0-alpha -- Memory-First Engine (archived 2026-04-25)</summary>

**Status:** 96% complete (8/10 phases done, 49/51 plans executed). Archived to begin v1.0 Studio milestone.

**Shipped crates:** helios-core, helios-memory, helios-provider, helios-tools, helios-engine, helios-sandbox, helios-eval, helios-cli, helios-tui, helios-mcp, xtask

**Carried forward to v1.0 Phase 1:** ENG-02 (full loop integration), ENG-05 (VerifyPhase after Act), ENG-08 (HELIOS.md hierarchy composer)

- [x] **Phase 1: Core Types & Typestate** -- helios-core domain types, Session<S> typestate, trait contracts (completed 2026-04-22)
- [x] **Phase 2: Memory via Lunaris** -- helios-memory LunarisPort + InMemoryPort (completed 2026-04-22)
- [x] **Phase 3: Providers & Two-Tier** -- helios-provider Model trait + Anthropic + OpenAI + TwoTierModel (completed)
- [x] **Phase 4: Memory-First Tools & Verifier** -- helios-tools builtins + Verifier trait (completed)
- [x] **Phase 5: Agent Engine (keystone)** -- helios-engine four-phase loop + watchdog + dispatch + policy + hooks (completed 2026-04-22)
- [x] **Phase 6: Sandbox** -- helios-sandbox microsandbox + HostExecSandbox + SandboxFactory (completed)
- [x] **Phase 7: Eval Harness** -- helios-eval SWE-Pro + tau-Bench + GAIA + Terminal-Bench 2.0 (completed)
- [x] **Phase 8: CLI** -- helios-cli headless binary + production wiring (completed)
- [x] **Phase 8.5: Eval Backfill** -- verifier signals + perf collectors + chaos harness + ship-gate aggregator (completed)
- [ ] **Phase 9: TUI & Alpha Ship Gate** -- helios-tui ratatui (96% -- paused for Studio)

</details>

---

## Milestone: v1.0 Helios Studio

**Goal:** Ship the Helios Studio desktop alpha -- a Tauri 2 application with chat-first interface, multi-artifact generation with 9 renderers, real diff, inline editing, project-scoped auditable memory, agent surface with progressive disclosure, BYOK model providers, and MCP integration.

**Core value gate:** (1) Plan-Act-Verify-Reflect loop runs end-to-end with real Verifier feeding Reflect, every episode persisted to Lunaris; (2) user types a message in chat composer, agent generates artifact in right-side pane, user iterates through conversation, agent updates artifact creating new MVCC version, user can diff any two versions with per-hunk accept/reject -- all with cross-session memory that surfaces past artifacts when relevant.

**Phase numbering:** Phases reset to 1 for this milestone. This is a new product (Tauri desktop Studio), distinct from the engine milestone.

## Phases

- [x] **Phase 1: Engine Completion** - Wire full Plan-Act-Verify-Reflect loop with real Verifier + HELIOS.md hierarchy (carried forward from v0.1.0-alpha)
- [x] **Phase 2: Tauri Foundation & Shell** - Tauri 2 workspace, AppState, IPC bridge, Specta bindings, design system tokens
- [x] **Phase 3: Chat Composer & Streaming** - Composer, slash menu, @mentions, file/image attach, streaming text, stop-generation, keyboard shortcuts
- [x] **Phase 4: Session Management & Conversation** - Session sidebar, resume/fork, edit-to-branch, copy/regenerate, auto-titling, jump-to-bottom
- [x] **Phase 5: Model Providers (BYOK)** - Anthropic/OpenAI/Gemini/Ollama key management, model picker, Auto mode, validation, rate limits, circuit breaker
- [x] **Phase 6: Artifact Tools** - ArtifactCreate/Update/Get/List/Diff as Helios tools in helios-tools-artifact crate
- [x] **Phase 7: Artifact Pane & Renderers** - Artifact pane, drag gutter, tab strip, 9 renderers, detach-to-window, Python/Pyodide, content limits
- [x] **Phase 8: Artifact Editing & Diff** - Inline editing, element picker, surgical regeneration, version timeline, side-by-side diff with per-hunk accept, export, error recovery
- [x] **Phase 9: Memory Surface** - Project-scoped memory, incognito mode, citation chips, toast-with-undo, memory management, cross-session recall, bi-temporal tooltips, security
- [x] **Phase 10: Agent Surface** - Plan mode, approval tiers, subagent pills, todo panel, checkpoints, rewind, kill switch, cost ticker, spend cap, phase-grouped tool calls
- [x] **Phase 11: MCP Integration** - External client (stdio + HTTP + OAuth), in-process MCP servers (artifact, session, memory), config UI, namespacing
- [x] **Phase 12: Settings & System** - Command palette, shortcut overlay, settings panel, themes, project management, session export, system tray
- [ ] **Phase 13: Accessibility & Onboarding** - Keyboard navigation, screen reader labels, colorblind-safe indicators, auto-updater, onboarding flow

## Phase Details

### Phase 1: Engine Completion
**Goal**: The Plan-Act-Verify-Reflect loop runs end-to-end with a real Verifier -- verify failures route back to Reflect, revised plans are stored as new HLC-versioned nodes, and the HELIOS.md configuration hierarchy is composed and injected into agent context
**Depends on**: v0.1.0-alpha engine crates (all shipped)
**Requirements**: ENG-02, ENG-05, ENG-08
**Success Criteria** (what must be TRUE):
  1. Integration test `test_plan_act_verify_reflect_full_cycle` passes: MockModel produces a plan, acts on it, Verifier runs, Reflect revises, loop exits with Session<Finished>
  2. When `VerifyReport::passed == false`, the loop routes back to the planner for Reflect -- the revised plan is persisted as a new HLC-versioned Episode; at least 3 tests cover verifier-passes, verifier-fails-triggers-reflect, verifier-timeout-error
  3. HELIOS.md hierarchy composer merges enterprise/user/project/cwd/Lunaris layers with last-wins semantics; `paths:` frontmatter glob-conditional rules work; test covers 7-layer merge
**Plans**: 3 plans
Plans:
- [x] 01-01-PLAN.md -- HELIOS.md paths: frontmatter glob-conditional gating (TDD)
- [x] 01-02-PLAN.md -- HELIOS.md compose_with_memory + 7-layer Lunaris integration (TDD)
- [x] 01-03-PLAN.md -- Strengthen ENG-02/ENG-05 e2e assertions + verifier-timeout test (TDD)

### Phase 2: Tauri Foundation & Shell
**Goal**: A buildable Tauri 2 desktop application with Helios engine embedded as a Rust library dependency, React 19 + Vite frontend rendering a shell layout, IPC bridge streaming StudioEvents from backend to frontend, auto-generated TypeScript bindings, and design system tokens applied
**Depends on**: Phase 1
**Requirements**: SHL-01, SHL-02, SHL-03, SHL-04, SHL-05
**Success Criteria** (what must be TRUE):
  1. `cargo tauri build` produces a working desktop binary on macOS; `studio/src-tauri/` is a Cargo workspace member consuming helios-engine as a path dep; `studio/src-ui/` renders a React shell with sidebar/chat/artifact layout placeholders
  2. AppState holds SessionManager, ArtifactManager, McpService, ModelService as managed Tauri state; a test IPC command round-trips data from frontend to backend and back
  3. `Channel<StudioEvent>` streams at least one event variant (e.g., TokenChunk) from Tauri backend to React frontend; Specta v2 generates TypeScript interfaces in `studio/src-ui/src/ipc/bindings.ts` from Rust types at build time
  4. Design system tokens are applied: Geist Sans/Mono loaded, Tailwind v4 with OKLCH @theme tokens, warm-dark palette (#0F0E0D bg, #E8833A accent), 4px grid, shadcn/ui primitives installed
**Plans**: 3 plans
Plans:
- [x] 02-01-PLAN.md -- Tauri 2 workspace scaffold + Cargo integration (SHL-01)
- [x] 02-02-PLAN.md -- AppState + IPC bridge + Specta TypeScript bindings (SHL-02, SHL-03, SHL-04)
- [ ] 02-03-PLAN.md -- Design system tokens + shell layout (SHL-05)
**UI hint**: yes

### Phase 3: Chat Composer & Streaming
**Goal**: Users can type messages in a chat composer, invoke slash commands, use @mentions for context, attach files and images, and see streaming responses with progressive markdown rendering -- the core interaction loop that everything else builds on
**Depends on**: Phase 2
**Requirements**: CHAT-01, CHAT-02, CHAT-03, CHAT-04, CHAT-05, CHAT-06, CHAT-07, CHAT-12
**Success Criteria** (what must be TRUE):
  1. User can type in the bottom-anchored composer (auto-grow, rounded 12px), send with Cmd+Enter, and see a streaming response with 24ms token batching, progressive markdown, and incremental syntax highlighting; Shift+Enter inserts newline
  2. Typing "/" opens a fuzzy-matched cmdk popover with grouped sections; typing "@" opens a category-based mention menu (Files, URLs, Artifacts, Memory, MCP tools); both are keyboard-navigable
  3. User can paste/drag-drop images (up to 10) and attach files (txt, md, pdf, csv) with thumbnails/previews above the composer
  4. Stop-generation button replaces Send during streaming; clicking it triggers `CancellationToken::cancel()` on the backend producing synthetic `ToolResult::Error("Interrupted")` for in-flight tools; Cmd+Shift+. keyboard shortcut works
**Plans**: 7 plans
Plans:
- [x] 03-01-PLAN.md -- Zustand stores + type contracts (CHAT-01, CHAT-06, CHAT-07, CHAT-12)
- [x] 03-02-PLAN.md -- Composer component + ChatPane wiring (CHAT-01, CHAT-12)
- [x] 03-03-PLAN.md -- MessageList + streaming markdown renderer (CHAT-06)
- [x] 03-04-PLAN.md -- Backend send_message/stop_session + 24ms streaming consumer (CHAT-06, CHAT-07, CHAT-12)
- [ ] 03-05-PLAN.md -- Slash command menu (CHAT-02)
- [ ] 03-06-PLAN.md -- @mention menu + chip rendering (CHAT-03)
- [ ] 03-07-PLAN.md -- File/image attachments (CHAT-04, CHAT-05)
**UI hint**: yes

### Phase 4: Session Management & Conversation
**Goal**: Users can manage multiple conversations through a sidebar, resume past sessions, fork conversations, edit previous messages to create branches, and navigate chat history -- the session lifecycle that makes the Studio feel like a persistent workspace
**Depends on**: Phase 3
**Requirements**: SESS-01, SESS-02, SESS-03, SESS-04, CHAT-08, CHAT-09, CHAT-10, CHAT-14, CHAT-15, CHAT-17
**Success Criteria** (what must be TRUE):
  1. Session sidebar (280px, collapsible to 56px icon rail) shows conversations grouped by Pinned/Today/Yesterday/Last 7 days/Last 30 days/Older; sessions render with AI-generated titles (after 50 tokens, never first user message); hover reveals rename
  2. User can resume a past session (`session_resume` IPC reconstructs messages via Lunaris HLC-ordered recall); user can fork a session from any conversation turn (new session_id with HLC range query of parent)
  3. User can edit any previous message to regenerate as a sibling branch with visible branch navigation arrows; user can regenerate any response as a non-destructive sibling branch; copy-as-Markdown button works on every assistant message
  4. Cmd+F searches sessions scoped to folder or global; Cmd+Shift+O creates new chat; "Jump to bottom" pill appears when scrolled >100px up during streaming
**Plans**: 7 plans
Plans:
- [x] 04-01-PLAN.md -- Session type contracts + Zustand session store (TDD) (SESS-01, SESS-02, SESS-03, CHAT-14, CHAT-15)
- [x] 04-02-PLAN.md -- Branch model for edit-to-branch + regenerate (TDD) (CHAT-08, CHAT-10)
- [x] 04-03-PLAN.md -- Backend session IPC commands + auto-titling (TDD) (SESS-02, SESS-03, SESS-04, CHAT-14, CHAT-15)
- [x] 04-04-PLAN.md -- Session sidebar UI with virtualized list + search (SESS-01, SESS-04)
- [x] 04-05-PLAN.md -- Branch navigation + message actions UI (CHAT-08, CHAT-09, CHAT-10)
- [x] 04-06-PLAN.md -- Context menu, rename, project folders, delete confirmation (SESS-01, SESS-03, CHAT-15)
- [x] 04-07-PLAN.md -- Keyboard shortcuts + JumpToBottom accent + empty state (SESS-04, CHAT-17)
**UI hint**: yes

### Phase 5: Model Providers (BYOK)
**Goal**: Users can bring their own API keys for multiple model providers, stored securely in OS keychain, with a model picker in the composer, automatic model selection, and resilient error handling with rate limiting and circuit breakers
**Depends on**: Phase 2 (can parallel with Phases 3-4)
**Requirements**: MDL-01, MDL-02, MDL-04, MDL-05, MDL-06, MDL-08, MDL-09, MDL-10
**Success Criteria** (what must be TRUE):
  1. User can add API keys for Anthropic, OpenAI, Gemini, Azure OpenAI, AWS Bedrock stored in OS keychain via tauri-plugin-keychain; user can add local provider endpoints (Ollama, vLLM, LM Studio); key validation test API call shows success/failure inline
  2. Model picker pill in composer shows name + descriptor + cost tier indicator; user can set a per-session default model and override per-message via dropdown
  3. "Auto" default model selects Sonnet for most tasks, Haiku for light tasks, Opus for heavy tasks; actually-used model shown as subtle badge under each response
  4. Rate limit detection triggers exponential backoff retry; circuit breaker opens after 3 consecutive failures with 30s pause then probe; graceful fallback to secondary model on persistent failure
**Plans**: 7 plans
Plans:
- [x] 05-01-PLAN.md -- TS model type contracts + Auto-selection logic (TDD) (MDL-04, MDL-05, MDL-06)
- [x] 05-02-PLAN.md -- Backend domain types + keychain scaffold + Provider enum extension (MDL-01, MDL-02)
- [x] 05-03-PLAN.md -- ResilientModelWrapper retry + circuit breaker (TDD) (MDL-09, MDL-10)
- [x] 05-04-PLAN.md -- ModelService CRUD + validate IPC commands (TDD) (MDL-01, MDL-02, MDL-08)
- [x] 05-05-PLAN.md -- ModelPickerPill + dropdown UI (MDL-04, MDL-06)
- [x] 05-06-PLAN.md -- Settings Model Providers panel (MDL-01, MDL-02, MDL-08)
- [x] 05-07-PLAN.md -- Wire send_message + Auto badge + resilience UI (MDL-04, MDL-05, MDL-09, MDL-10)
**UI hint**: yes

### Phase 6: Artifact Tools
**Goal**: Artifact CRUD operations are registered as first-class Helios tools in the ToolRegistry, backed by in-memory MVCC storage (Lunaris-shaped contract for Phase 9 drop-in replacement) -- enabling the agent to create, update, read, list, and diff artifacts through the standard tool dispatch pipeline
**Depends on**: Phase 1 (engine loop), Phase 2 (AppState/ArtifactManager)
**Requirements**: ATOOL-01, ATOOL-02, ATOOL-03, ATOOL-04, ATOOL-05
**Success Criteria** (what must be TRUE):
  1. `ArtifactCreate` tool creates an artifact with `{kind, title, content}`, commits to MVCC store via ArtifactPort, returns `{artifact_id, version_id, renderer}` (not full content); marked `isConcurrencySafe: false`, `interruptBehavior: block`
  2. `ArtifactUpdate` tool creates a new MVCC version; `ArtifactGet` reads artifact at optional HLC timestamp returning full content; `ArtifactList` returns bounded summaries (~4KB); `ArtifactDiff` computes structured hunks between two versions
  3. All 5 tools are registered in ToolRegistry, pass input validation via JSON Schema, and work end-to-end in an integration test: create artifact -> update -> get -> list -> diff shows correct hunks
  4. `cargo test -p helios-tools-artifact --all-features` passes with >= 15 tests covering happy paths, error cases, and MVCC version integrity
**Plans**: 5 plans
Plans:
- [ ] 06-01-PLAN.md -- Crate scaffold + domain types + ArtifactPort + InMemoryArtifactStore + diff engine + schemas (ATOOL-01..05)
- [x] 06-02-PLAN.md -- ArtifactCreate + ArtifactUpdate tools (ATOOL-01, ATOOL-02)
- [x] 06-03-PLAN.md -- ArtifactGet + ArtifactList tools (ATOOL-03, ATOOL-04)
- [x] 06-04-PLAN.md -- ArtifactDiff tool (ATOOL-05)
- [x] 06-05-PLAN.md -- Registration helper + e2e integration test (ATOOL-01..05)

### Phase 7: Artifact Pane & Renderers
**Goal**: When the agent creates an artifact, a pane opens on the right with the correct renderer -- users can view multiple artifacts as tabs, resize the pane, detach to a separate window, and see Python execution results inline
**Depends on**: Phase 6 (artifact tools must exist for agent to create artifacts)
**Requirements**: ART-01, ART-02, ART-03, ART-04, ART-05, ART-13, ART-17, ART-18, ART-19
**Success Criteria** (what must be TRUE):
  1. Artifact pane opens on right at 40% width when agent creates an artifact (never auto-steers, preserves user scroll/focus); user can pin to 100%; drag-resizable gutter persists preferred width per-project
  2. Multi-artifact tab strip shows up to 6 tabs with overflow dropdown (browser-style UX); each tab shows filetype icon + truncated title + close X
  3. Per-kind renderers work: Code (Monaco), Markdown (TipTap), HTML (sandboxed iframe), React/JSX (sandboxed iframe with esbuild Worker), SVG (direct embed), Mermaid (mermaid-js), Python (Pyodide Worker with stdout/chart inline), JSON/YAML/TOML (Monaco), CSV (table + chart views); Preview/Code toggle for HTML, React, SVG, Mermaid
  4. `@artifact:[title]` in composer opens fuzzy picker over all session artifacts; Cmd+Shift+D detaches artifact to separate Tauri WebViewWindow; content size limits enforced (Markdown 200KB, Code 500KB, HTML 1MB, Image 5MB, JSON/YAML/TOML 500KB)
**Plans**: TBD
**UI hint**: yes

### Phase 8: Artifact Editing & Diff
**Goal**: Users can directly edit artifacts inline, surgically regenerate selected text, browse version history, and compare any two versions with real diff and per-hunk accept/reject -- the category-defining wedge feature where no competitor has shipped
**Depends on**: Phase 7 (pane and renderers must exist)
**Requirements**: ART-06, ART-07, ART-08, ART-09, ART-10, ART-12, ART-15
**Success Criteria** (what must be TRUE):
  1. User can click into code or preview and type; manual edits create a new MVCC version with `created_by: User`; Helios respects manual edits on next AI invocation (does not overwrite)
  2. Element picker in HTML/React preview: hover highlights DOM elements with crosshair, click inserts `@element#id` chip into composer; highlight text in Code view, right-click -> "Ask Helios to rewrite" triggers surgical regeneration of only selected lines
  3. Version timeline shows up to 5 recent versions as tabs, collapsed "History" strip for older; any autosave promotes to named version with one click; diff view shows side-by-side for >10 line changes, inline hunks for smaller, with per-hunk accept/reject
  4. Export menu offers Download, Copy to clipboard, Save to project directory; on runtime error in preview, inline red-border banner with stack trace + "Fix with Helios" button + "Revert to last working version"
**Plans**: 7 plans
Plans:
- [x] 08-01-PLAN.md -- Backend artifact IPC: update, versions, get_version, diff (TDD) (ART-06, ART-09, ART-10, ART-15)
- [x] 08-02-PLAN.md -- Artifact store: editing state, version history, diff state, error recovery (TDD) (ART-06, ART-09, ART-10, ART-15)
- [x] 08-03-PLAN.md -- Inline editing: CodeRenderer + MarkdownRenderer editable mode + autosave (ART-06)
- [x] 08-04-PLAN.md -- Version timeline: tabs, History strip, compare selection (ART-09)
- [x] 08-05-PLAN.md -- Diff view: side-by-side, inline hunks, per-hunk accept/reject (ART-10)
- [x] 08-06-PLAN.md -- Element picker + surgical regeneration (ART-07, ART-08)
- [x] 08-07-PLAN.md -- Export menu + error recovery enhancement (ART-12, ART-15)
**UI hint**: yes

### Phase 9: Memory Surface
**Goal**: Memory is project-scoped, inline-cited, and auditable -- users see exactly what memory was used in each response, can undo writes, manage their memory, and recall past artifacts across sessions with bi-temporal provenance
**Depends on**: Phase 7 (artifacts must exist for citation chips to reference them)
**Requirements**: MEM-S01, MEM-S02, MEM-S03, MEM-S04, MEM-S05, MEM-S06, MEM-S07, MEM-S08, MEM-S09
**Success Criteria** (what must be TRUE):
  1. Memory is scoped to Projects (source LIKE 'helios:transcript/<project_id>/%'); project identity is canonical git root; optional Global memory toggle in settings (off by default)
  2. Inline citation chip appears under AI reply when memory is used, showing count + preview titles; clicking expands full list with source content quoted + jump-to-source link navigating to artifact version at that HLC via `as_of()`
  3. Per-session Incognito mode: ghost icon + gray border on composer, memory not written or read; toast-with-undo on every memory write ("Saved: [summary] - Undo - Manage"); Settings -> Memory shows editable list with inline edit, delete, search, per-Project pause/reset
  4. Cross-session artifact recall via `@artifact` mention searches all past Project artifacts through LunarisPort::recall() RRF-hybrid (no extra API call); bi-temporal hover tooltips show when/recorded/superseded; only trusted settings sources can redirect Lunaris storage path
**Plans**: 9 plans
Plans:
- [x] 09-01-PLAN.md -- Backend MemoryService + types (TDD) (MEM-S01, MEM-S09)
- [x] 09-02-PLAN.md -- Frontend memory-store + types + toast utility (TDD) (MEM-S05)
- [x] 09-03-PLAN.md -- StudioEvent extensions: MemoryRecalled + MemoryWritten (MEM-S03, MEM-S05)
- [x] 09-04-PLAN.md -- Backend IPC commands + AppState wiring (TDD) (MEM-S01, MEM-S02, MEM-S05, MEM-S06, MEM-S09)
- [x] 09-05-PLAN.md -- Citation chip + expansion panel + MessageBubble integration (MEM-S03, MEM-S04)
- [x] 09-06-PLAN.md -- Incognito mode: session-store + Composer visual treatment (MEM-S02)
- [x] 09-07-PLAN.md -- Settings Memory panel + BiTemporalTooltip + GlobalToggle + security banner (MEM-S01, MEM-S06, MEM-S08, MEM-S09)
- [x] 09-08-PLAN.md -- Memory toast wiring + event-stream extension (MEM-S03, MEM-S05)
- [x] 09-09-PLAN.md -- @artifact recall picker: cross-session search (MEM-S07)
**UI hint**: yes
### Phase 10: Agent Surface
**Goal**: Long-running agent work feels confident and controllable -- users see progressive disclosure of plan/act/verify/reflect phases, can approve or reject plans, monitor subagents, track costs, set spend caps, rewind to checkpoints, and always have a visible kill switch
**Depends on**: Phase 3 (cancellation wiring), Phase 6 (artifact tools for plan artifacts)
**Requirements**: AGT-01, AGT-02, AGT-04, AGT-05, AGT-06, AGT-07, AGT-08, AGT-10, AGT-11, AGT-12, AGT-13, AGT-14, AGT-16
**Success Criteria** (what must be TRUE):
  1. Shift+Tab cycles three permission modes (Normal/Plan/Accept-edits) with persistent status pill; Plan mode produces editable Markdown plan artifact with 4-option approval dialog (auto-accept / manually approve / refine / tell agent what to change)
  2. Subagent spawns render as colored pills with collapsed single-line summary; click expands to show prompt + output in overlay; todo-list right-rail panel shows pending/in-progress/complete tasks driven by phase events, each expandable to tool-call trace
  3. Per-turn checkpoints stored as Lunaris Episodes with HLC; Cmd+Shift+Z opens 4-option rewind menu (restore conversation / restore artifacts / restore both / summarize from here); persistent kill switch in header triggers CancellationToken::cancel() for all in-flight tools
  4. Permission cascade with 3 UI tiers: AUTO (no UI, read-only), DEFAULT (inline approval card, write tools), CRITICAL (blocking modal with 5-min auto-reject); cost ticker shows live Xm Ys / $Z.ZZ / N steps in header; hard spend cap with graceful model downgrade fallback
  5. Phase-grouped tool-call rendering: related tools grouped into named phases ("Research - 5 searches", "Implementation - 12 edits") each collapsed to single row with count; errors auto-expand
**Plans**: 12 plans
Plans:
- [x] 10-01-PLAN.md -- Backend StudioEvent extensions (AGT-04, AGT-07, AGT-12, AGT-13) [TDD]
- [x] 10-02-PLAN.md -- Frontend agent-store + type contracts (AGT-01, AGT-04, AGT-06, AGT-07, AGT-12, AGT-14, AGT-16) [TDD]
- [x] 10-03-PLAN.md -- Backend agent services: checkpoints, permissions, cost, spend cap (AGT-07, AGT-11, AGT-12, AGT-13) [TDD]
- [x] 10-04-PLAN.md -- Event stream wiring + session-store permissionMode (AGT-01, AGT-04, AGT-06, AGT-07, AGT-12, AGT-14, AGT-16)
- [x] 10-05-PLAN.md -- IPC commands + AppState AgentServices (AGT-07, AGT-08, AGT-11, AGT-13)
- [x] 10-06-PLAN.md -- Permission Mode Pill + Plan Approval Dialog (AGT-01, AGT-02)
- [x] 10-07-PLAN.md -- Kill Switch + Cost Ticker + Context Window Meter in Shell (AGT-10, AGT-12)
- [x] 10-08-PLAN.md -- Subagent Pills + Phase-Grouped Tool Rendering (AGT-04, AGT-05, AGT-14, AGT-16)
- [x] 10-09-PLAN.md -- Todo Panel right-rail (AGT-06)
- [x] 10-10-PLAN.md -- Permission Cascade UI: DEFAULT card + CRITICAL modal (AGT-11)
- [x] 10-11-PLAN.md -- Rewind Menu + Checkpoint Indicators (AGT-07, AGT-08)
- [x] 10-12-PLAN.md -- Spend Cap settings panel (AGT-13)
**UI hint**: yes

### Phase 11: MCP Integration
**Goal**: External MCP servers connect via stdio and HTTP with OAuth support, and 3 in-process MCP servers expose artifact, session, and memory operations to any MCP-aware agent (Claude Desktop, Cursor, etc.)
**Depends on**: Phase 6 (ATOOL must exist for in-process artifact MCP server)
**Requirements**: MCP-01, MCP-02, MCP-03, MCP-04, MCP-05, MCP-09
**Success Criteria** (what must be TRUE):
  1. MCP client supports stdio and Streamable HTTP transports with exponential backoff reconnect (5 attempts, 1s-30s); only remote transports reconnect, stdio terminal failure is permanent
  2. OAuth 2.1 PKCE flow works for HTTP MCP servers (RFC 9728 PRM discovery, DCR, PKCE auth, token exchange); tokens stored in OS keychain
  3. MCP server config UI in Settings: add/remove/test with connection state machine (Connected/Failed/NeedsAuth/Pending/Disabled) and status indicator per server; tool name namespacing as `mcp__<server>__<tool>` with deny rule prefix matching
  4. 3 in-process MCP servers (helios-artifact, helios-session, helios-memory) implemented via tokio mpsc InProcessTransportPair; `helios-artifact` server exposes artifact_list, artifact_get, artifact_create (w/ approval), artifact_update (w/ approval), artifact_history
**Plans**: 7 plans
Plans:
- [x] 11-01-PLAN.md -- ConnectionState types + McpServerStatusChanged StudioEvent + deny-rule matcher (TDD) (MCP-09)
- [x] 11-02-PLAN.md -- InProcessTransportPair via tokio mpsc + rmcp SinkStreamTransport (TDD) (MCP-04)
- [x] 11-03-PLAN.md -- McpManager service: lifecycle, exponential backoff, capability gating (TDD) (MCP-01, MCP-09)
- [x] 11-04-PLAN.md -- helios-artifact in-process server: 5 verbs with approval gate (TDD) (MCP-04, MCP-05)
- [x] 11-05-PLAN.md -- Session + Memory skeleton servers + register all 3 built-ins in McpManager (MCP-04, MCP-05)
- [x] 11-06-PLAN.md -- OAuth 2.1 PKCE flow: PRM discovery + localhost callback + keychain storage (TDD) (MCP-02)
- [x] 11-07-PLAN.md -- IPC commands + MCP settings panel UI with connection state machine (MCP-03, MCP-09)
**UI hint**: yes

### Phase 12: Settings & System
**Goal**: Users can discover and execute any action through a command palette, configure the application through a searchable settings panel, switch themes, manage projects, and see agent status in the system tray
**Depends on**: Phase 4 (sessions), Phase 5 (model config), Phase 11 (MCP config UI)
**Requirements**: SET-01, SET-02, SET-03, SET-04, SET-06, SET-07, SHL-06
**Success Criteria** (what must be TRUE):
  1. Cmd+K opens command palette (cmdk) with scoped sections: Navigate, Actions, Recent Chats, Settings, Help; "?" shows keyboard shortcut overlay (Linear pattern)
  2. Settings panel with left-nav modal layout and search (Linear pattern); includes all model, memory, MCP, project, and display settings from prior phases
  3. Dark and light themes work: warm-dark default (#0F0E0D bg, #E8833A accent), light mode (#FAF8F4 bg, #C06020 accent), system-default detection; project creation/rename/archive/delete with shared instructions + knowledge; session export as Markdown or JSON
  4. Desktop system tray shows agent status (running/idle/error) with actionable menu
**Plans**: 8 plans
Plans:
- [ ] 12-01-PLAN.md -- ProjectService + 5 IPC CRUD commands for project management (TDD) (SET-06 backend)
- [ ] 12-02-PLAN.md -- SessionExporter Markdown/JSON formatters + session_export IPC (TDD) (SET-07 backend)
- [ ] 12-03-PLAN.md -- Theme system: CSS tokens, next-themes provider, settings-store, system detection (SET-04)
- [ ] 12-04-PLAN.md -- System tray: TrayManager, HUD WebviewWindow, running/idle/error states (SHL-06)
- [ ] 12-05-PLAN.md -- Settings panel: left-nav modal, search, Appearance section, ⌘, shortcut (SET-03, SET-04)
- [ ] 12-06-PLAN.md -- Command palette ⌘K + keyboard shortcut overlay ? (SET-01, SET-02)
- [ ] 12-07-PLAN.md -- Project management UI: list, create, rename inline, archive, delete confirm (SET-06 frontend)
- [ ] 12-08-PLAN.md -- Session export dialog: format selector, download, clipboard, settings entry point (SET-07 frontend)
**UI hint**: yes

### Phase 13: Accessibility & Onboarding
**Goal**: All primary flows are keyboard-navigable and screen-reader-accessible, state indicators are colorblind-safe, the app auto-updates, and new users are guided through BYOK setup and first artifact creation within 60 seconds
**Depends on**: Phase 12 (settings must exist for accessibility preferences)
**Requirements**: SET-08, SET-09, SHL-07, SESS-05
**Success Criteria** (what must be TRUE):
  1. Keyboard navigation is complete for all primary flows (chat, artifacts, sidebar, settings); every interactive element has ARIA labels for screen readers; reduced-motion is respected (prefers-reduced-motion media query)
  2. State indicators use shape encoding redundant with color (colorblind-safe); error/success/warning states distinguishable without color alone
  3. Desktop auto-updater via tauri-plugin-updater with signed `latest.json`; update check on launch, user-initiated check in settings
  4. Time-aware greeting + four suggestion chips calibrated to artifact strengths; no forced tour; first-artifact celebration toast; BYOK setup achievable within first 60 seconds of launch
**Plans**: 5 plans
Plans:
- [ ] 13-01-PLAN.md -- A11y primitives: useReducedMotion hook + StateIndicator component + axe-core scaffold (SET-08, SET-09)
- [ ] 13-02-PLAN.md -- Desktop auto-updater: tauri-plugin-updater + UpdaterToast + Settings General tab (SHL-07)
- [ ] 13-03-PLAN.md -- Onboarding empty state: Greeting + SuggestionChips + FirstArtifactToast + Composer integration (SESS-05)
- [ ] 13-04-PLAN.md -- ARIA hardening pass: Shell landmarks + skip link + TabStrip/SessionList/Settings ARIA (SET-08, SET-09)
- [ ] 13-05-PLAN.md -- Contextual tips + first-launch BYOK screen + Settings reset (SESS-05)
**UI hint**: yes

## Progress

**Execution Order:** Phase 1 -> 2 -> 3 -> 4 (parallel: 5) -> 6 -> 7 -> 8 -> 9 -> 10 -> 11 -> 12 -> 13. Phase 5 (BYOK) can execute in parallel with Phases 3-4 as it is an independent backend subsystem. All other phases are sequential.

| Phase | Plans Complete | Status | Completed |
|-------|----------------|--------|-----------|
| 1. Engine Completion | 0/3 | Planning complete | - |
| 2. Tauri Foundation & Shell | 2/3 | In Progress|  |
| 3. Chat Composer & Streaming | 2/7 | In Progress|  |
| 4. Session Management & Conversation | 0/7 | Planning complete | - |
| 5. Model Providers (BYOK) | 0/7 | Planning complete | - |
| 6. Artifact Tools | 0/5 | Planning complete | - |
| 7. Artifact Pane & Renderers | 0/TBD | Not started | - |
| 8. Artifact Editing & Diff | 0/7 | Planning complete | - |
| 9. Memory Surface | 0/9 | Planning complete | - |
| 10. Agent Surface | 0/12 | Planning complete | - |
| 11. MCP Integration | 0/7 | Planning complete | - |
| 12. Settings & System | 0/8 | Planning complete | - |
| 13. Accessibility & Onboarding | 0/TBD | Not started | - |

---

*Roadmap created: 2026-04-21 (v0.1.0-alpha)*
*Milestone archived: 2026-04-25 (v0.1.0-alpha -> v1.0 Helios Studio)*
*v1.0 Roadmap created: 2026-04-25 -- 13 phases, 94 v1 requirements, standard granularity*
*Note: Phase numbering resets to 1 for the v1.0 milestone (new product, distinct from engine milestone)*
