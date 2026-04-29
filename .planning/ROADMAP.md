# Roadmap: Helios

## Overview

Helios ships across three released rungs plus two forward horizons. v0.1.0-alpha (archived 2026-04-25) delivered the memory-first engine foundation. **v1.0 Helios Studio is re-laddered (2026-04-29) into v1.0-alpha → v1.0-beta → v1.1 → v1.2.**

- **v1.0-alpha** (target 2026-05-27, base; aggressive 2026-05-20) — ships the chat → artifact → memory wedge end-to-end on macOS. Phases 1–13 + new Phase 14a (`.helios/` scaffold + minimal gitoxide ArtifactStore) + new Phase 17a (ConversationId via `#[deprecated]` bridges per ADR-0003a). 4 of 9 renderers (Markdown, code, Mermaid, SVG). Line-based diff. BYOK + MCP + memory surface + agent surface already shipped from earlier phases.
- **v1.0-beta** (target ~6 weeks after alpha) — Claude-Code parity surface + ConversationId clean cutover. Phase 14b (full gitoxide §9 surface + ProjectRepoIntel) + Phase 16 (skills, slash commands, named agents, hooks, plugins, output styles, marketplace browse) + Phase 17b (drop bridges + recipes 2–5: EpisodicLog, ConversationDigest, ArtifactHistory, ProjectKnowledge + compaction policies + Episode citation chips).
- **v1.1** (target ~10 weeks after beta) — Phase 15 (tree-sitter for 10 langs + Markdown text-tree + AST-aware diff), Phase 18 (DOCX/XLSX/PPTX/PDF/.ipynb + ModelRouter polish + EngineEvent broadcast hardening), sidecar daemon + schedules + Telegram + cloud sync, remaining 6 memory recipes (SemanticFacts, SkillMemory, ToolOutcomes, ErrorPatterns, UserPreferences, CrossSessionRecall).
- **v1.2** — full computer-use automation.

**Re-ladder rationale (2026-04-29):** the 2026-04-28 unified-blueprint expansion doubled v1.0 scope (13 → 18 phases; +6 crates; +51-file ConversationId migration; +10-lang tree-sitter; +5 office-file pipelines) without changing the ship gate. Splitting alpha/beta keeps the wedge proof shippable while preserving the full extensibility/parity surface as the next milestone, not a v1 add-on. ADR-0001/0002/0003 unchanged; ADR-0003a (2026-04-29) records the alpha bridge strategy.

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
- [x] **Phase 13: Accessibility & Onboarding** - Keyboard navigation, screen reader labels, colorblind-safe indicators, auto-updater, onboarding flow
- [x] **Phase 14a: Workspace Scaffold + Minimal Artifact VCS** - Codex-style project=folder, `.helios/` scaffold, recents, HELIOS.md, IDE sidebar toggle, minimal `helios-vcs` (gitoxide), ProjectPicker (v1.0-alpha)
- [x] **Phase 14b: Full Artifact VCS + ProjectRepoIntel** - Branch ops, restore+per-hunk accept/reject, blame, ProjectRepoIntel scanner, RepoIntelService+IPC, FileTreePanel intel section (v1.0-beta)
- [ ] **Phase 15: Code Intelligence** - `helios-treesitter` crate, top-10 language parsers + Markdown text-tree, symbol outline, in-file go-to-def, semantic chunking, AST-aware diff, parsed-AST cache (DEMOTED to v1.1)
- [x] **Phase 16: Extensibility Surface** - `helios-skill` + `helios-extensibility` crates, full claude-code parity (skills, slash commands, named agents, hooks, plugins, output styles, marketplace registry), subagent runtime with typed brief/summary + concurrency caps (v1.0-beta)
- [x] **Phase 17a: ConversationId Newtype + Bridge** - ConversationId primitive (ADR-0003 migration) with #[deprecated] bridges (v1.0-alpha)
- [x] **Phase 17b: Recipes 2-5 + Compaction + Drop Bridges** - 4 recipes (EpisodicLog, ConversationDigest, ArtifactHistory, ProjectKnowledge), 3 compaction policies, citation chips with jump-to-source, /compact + /unpack, perf gates, bridge-drop (v1.0-beta)
- [ ] **Phase 18: Office Files & Streaming Polish** - DOCX/XLSX/PPTX structured edit, PDF read+extract, .ipynb Pyodide, content size limits; ModelRouter + per-phase override + fallback chain + ProviderRateLimiter + CostTracker; event bus + agent-per-thread + Tauri Channel projection + backpressure (DEMOTED to v1.1)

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

### Phase 14a: Workspace Scaffold + Minimal Artifact VCS [v1.0-alpha]
**Goal**: Project is a Codex-style folder on disk with a `.helios/` scaffold owning all project state; the agent can version artifacts in a dedicated gitoxide repo distinct from the user's project `.git/`; the user can navigate the file tree via an IDE-style sidebar toggle; HELIOS.md is loaded as the project memory file. **Alpha-scoped slice — minimal `helios-vcs` (3-method ArtifactStore); no ProjectRepoIntel; no ArtifactHistory join (those land in 14b).**
**Depends on**: Phase 1 (engine loop), Phase 2 (AppState scaffolding)
**Requirements**: WS-01, WS-02, WS-03, WS-04, WS-05, WS-06, WS-07, WS-08, VCS-01, VCS-02 (alpha-scoped)
**Source**: `.planning/Helios_blueprint_v1.0_unified.md` §4 (Workspace Model), §6 (Architecture), §9 (Artifact System — alpha-scoped subset); `.planning/adr/0001-embedded-engine-no-sidecar.md`, `.planning/adr/0002-gitoxide-artifact-mvcc.md` (intact — gix v0.83 spike confirmed 3-method surface viable in alpha); `.planning/CONTEXT.md` terms: Project, Artifact, File, VersionRef, ArtifactSnapshot, Settings cascade, HELIOS.md; `.planning/UI-SPEC.md` §6 (composites: ProjectPicker), §7 WF-1 (open project), §15 layout
**Success Criteria** (what must be TRUE):
  1. Studio launches into an Open-Project dialog with Open / Create / Recents; picking a folder either reads or scaffolds `<project>/.helios/` with the full subtree (settings.toml, .local.toml, HELIOS.md, sessions/, scratchpads/, memory/, skills/, commands/, agents/, hooks/, plugins/, output-styles/, artifacts/, mcp/, .cache/) plus the shipped `.gitignore`; "scratch" auto-creates `~/Documents/Helios/scratch/<timestamp>/`
  2. New `crates/helios-vcs/` exposes minimal `ArtifactStore` with `open(workspace)`, `commit_artifact(id, bytes) -> VersionRef`, `list_versions(id) -> Vec<VersionRef>`, `diff(from, to) -> DiffPlan` over a gitoxide repo at `<project>/.helios/artifacts/.git/`; `VersionRef(gix::ObjectId)` per ADR-0002; every artifact mutation creates a commit with a synthetic Helios author
  3. Left sidebar toggles between Agent panel and File-tree panel; toggle state persists per project; HELIOS.md is always loaded into the Plan-phase prompt prefix and editable from the UI
  4. `cargo test -p helios-vcs --all-features` passes with ≥ 8 tests covering open-init, commit-roundtrip, list-versions ordering, diff-blob, artifact repo isolation from user repo, scratch-workspace auto-create, settings.toml read, scaffold idempotency
**Plans**: TBD
**UI hint**: yes
**UI-SPEC**: §6 ProjectPicker composite, §7 WF-1 (open project flow), §2 design tokens

### Phase 14b: Full Artifact VCS + ProjectRepoIntel [v1.0-beta]
**Goal**: Land the full §9 gitoxide surface — `ArtifactHistory` recipe join on `list_versions`, `ProjectRepoIntel` read-only API over user `.git/`, branch ops, full DiffPlan with structured hunks, MVCC stress tests on round-trip artifact mutation. Migrates any alpha-window flat-file fallback paths into gitoxide commits.
**Depends on**: Phase 14a (minimal ArtifactStore), Phase 17b (ArtifactHistory recipe writeable)
**Requirements**: VCS-03, VCS-04, VCS-05, VCS-06
**Source**: `.planning/Helios_blueprint_v1.0_unified.md` §9 (full Artifact System surface); `.planning/adr/0002-gitoxide-artifact-mvcc.md`; `.planning/CONTEXT.md` terms: VersionRef, ArtifactSnapshot, ProjectRepoIntel
**Success Criteria** (what must be TRUE):
  1. `list_versions` joins gitoxide commit log with `ArtifactHistory` recipe rows (semantic descriptions); UI surfaces "v3 — added pricing tier" instead of "v3 — abc123f"
  2. Read-only `ProjectRepoIntel` API surfaces user `<project>/.git/` state (HEAD, branch, dirty, recent commits) without ever writing; the agent can answer "what branch are we on" and "what changed since last commit"
  3. `DiffPlan` returns structured per-hunk diff with line ranges + content + AST-block-tag-stub (real AST tags arrive in Phase 15); per-hunk accept/reject works against gitoxide tree mutation
  4. `cargo test -p helios-vcs --all-features` passes with ≥ 12 additional tests covering ArtifactHistory join, ProjectRepoIntel read-only enforcement, branch ops, MVCC round-trip on 100-version artifact
**Plans**: TBD
**UI hint**: yes
**UI-SPEC**: §6 VersionTimeline + ArtifactGallery composites, §7 WF-7 (diff flow), §7 WF-19 (project-repo intel chip)

### Phase 15: Code Intelligence [v1.1 — DEMOTED FROM v1.0]
**Goal**: Helios understands code structure for the top-10 supported languages and Markdown text-trees — symbol outlines for navigation, semantic chunking for retrieval, AST-aware diff for accurate per-hunk accept boundaries, in-file go-to-def for the file-tree panel. **Demoted to v1.1 on 2026-04-29** — alpha and beta ship line-based diff only; tree-sitter is a fidelity upgrade, not a wedge feature.
**Depends on**: Phase 14b (full ArtifactStore with structured DiffPlan)
**Requirements**: CI-01, CI-02, CI-03, CI-04, CI-05, CI-06, CI-07
**Source**: `.planning/Helios_blueprint_v1.0_unified.md` §10 (Code Intelligence), §9 (Artifact System — AST-aware diff); `.planning/CONTEXT.md` terms: Artifact, File (tree-sitter parser registration to be added to CONTEXT vocabulary if recurring across phases)
**Success Criteria** (what must be TRUE):
  1. New `crates/helios-treesitter/` registers parsers for Rust, TypeScript / JavaScript, Python, Go, Java, C / C++, Ruby, Swift, Kotlin (10 langs) plus a Markdown text-tree; parser registration is feature-gated per language so unused langs don't bloat the binary
  2. `outline(file) → Vec<SymbolNode>` returns a hierarchical outline (functions, types, methods); `chunks(file, target_tokens)` splits by AST nodes; `defn_at(file, position) → Option<Range>` resolves in-file declarations
  3. AST-aware diff augments line hunks with AST-block tags so per-hunk accept (ART-10) respects function / class / heading boundaries; verified by tests on each supported language
  4. Parsed AST cache at `<project>/.helios/.cache/treesitter/` keyed by file hash; invalidates on artifact write or external mtime change; cache hit ratio ≥ 0.9 on a typical edit session
  5. `cargo test -p helios-treesitter --all-features` passes with at least 2 tests per language (outline + chunk) plus AST-diff cross-language tests
**Plans**: TBD
**UI hint**: yes

### Phase 16: Extensibility Surface [v1.0-beta]
**Goal**: Full claude-code-shaped extensibility lands in v1.0-beta — project + user-level skills, slash commands, named agents, hooks, plugins, output styles, plus a marketplace registry hook; subagent runtime with typed brief/summary, hybrid invocation, scoped recipes, and concurrency caps
**Depends on**: Phase 14a (`.helios/` scaffold owns the loader paths), Phase 10 (subagent UI pills already shipped)
**Requirements**: EXT-01, EXT-02, EXT-03, EXT-04, EXT-05, EXT-06, EXT-07, EXT-08, EXT-09, EXT-10, EXT-11, EXT-12, SUB-01, SUB-02, SUB-03, SUB-04, SUB-05, SUB-06
**Source**: `.planning/Helios_blueprint_v1.0_unified.md` §11 (Extensibility Surface), §12 (Subagent Runtime), §14 (MCP Integration); `.planning/CONTEXT.md` terms: Skill, Agent, Subagent, Slash command, Hook, Plugin, Output style
**Success Criteria** (what must be TRUE):
  1. New `crates/helios-skill/` loads SKILL.md from `<project>/.helios/skills/` and `~/.helios/skills/`; project overrides user; skills are model-invoked and surfaced in the cmdk picker; activation produces a Skill Episode and a UI chip
  2. New `crates/helios-extensibility/` loads slash commands, named agents, hooks (PreToolUse / PostToolUse / UserPromptSubmit / SessionStart / Stop / SubagentStart / SubagentStop, command-handler only), plugins (`plugin.toml` bundles), and output styles; settings cascade resolution works (user → project → local can disable individual items)
  3. Marketplace registry adapter — listing, sha256-signed fetch, install into `~/.helios/plugins/<name>/`; registry endpoint disabled by default; user can configure their own registry URL
  4. Subagent runtime: typed `SubagentBrief` / `SubagentSummary` declared in `helios-core`; planner-auto and explicit (`@<name>` / `/agent <name>`) invocation paths share the same UI; per-Session concurrency cap (default 4) and global cap (default 16) configured via `settings.toml`; cap-overflow queues with `SubagentQueued` event
  5. Recipe scoping per subagent: researcher → EpisodicLog + ProjectKnowledge; verifier → last VerifyReport; default → parent recipes minus chat history; parent kill-switch cancels all child cancellation tokens
  6. `cargo test -p helios-skill -p helios-extensibility --all-features` passes with ≥ 25 tests covering skill activation, command parsing, agent instantiation, hook command dispatch + non-zero exit handling, plugin install, output-style application, subagent isolation, concurrency-cap queueing
**Plans**: TBD
**UI hint**: yes

### Phase 17a: ConversationId Newtype + Bridge [v1.0-alpha]
**Goal**: `ConversationId` ships as the supra-Session primitive. Scratchpad is re-keyed onto Conversation. The 51-file caller surface continues to compile via `#[deprecated]` bridges per ADR-0003a — alpha-blocking work is the newtype + Scratchpad re-key + migration test green; bridge cleanup is owned by 17b.
**Depends on**: Phase 9 (memory surface UI ships against new API)
**Requirements**: CONV-01, CONV-02 (alpha-scoped subset)
**Source**: `.planning/Helios_blueprint_v1.0_unified.md` §7 (Memory System); `.planning/adr/0003-conversation-supra-session.md`; `.planning/adr/0003a-conversation-id-bridge-strategy.md` (READ FIRST — bridge wins for alpha); `.planning/CONTEXT.md` terms: Conversation, Session, Scratchpad, Episode, HLC
**Success Criteria** (what must be TRUE):
  1. `ConversationId(uuid::Uuid)` newtype lands in `helios-core::id` via `id_type!` macro with serde / display / parse / roundtrip tests; alongside an explicit `ConversationId::new_single_session()` constructor used by deprecated bridges
  2. New trait surface: `ScratchpadPort::scratchpad(&self, conversation_id)`, `MemoryPort::recall_by_conversation(...)`, `SessionMeta { conversation_id, .. }`, `Session::new(..., conversation_id)`; old SessionId-keyed signatures stay compiled, marked `#[deprecated(since = "1.0.0-alpha", note = "use *_by_conversation; removed in v1.0-beta per ADR-0003a")]`
  3. Migration test `test_scratchpad_persists_across_sessions_in_conversation` passes against the **new** API (not the bridge): open Conversation A as Session 1, write scratchpad notes, close, open Session 2 with same `conversation_id` → scratchpad loaded with same content
  4. Bridge invariant test: two calls to a deprecated `MemoryPort` method within the same `Session` produce the same `ConversationId` (no fresh-mint per call)
  5. Specta TypeScript bindings regenerate; no studio frontend type breaks (frontend only ever sees the new surface; deprecated traits are backend-only)
**Plans**: TBD
**UI hint**: no
**UI-SPEC**: n/a (backend-only phase)

### Phase 17b: Recipes 2-5 + Compaction + Drop Bridges [v1.0-beta]
**Goal**: Implement EpisodicLog, ConversationDigest, ArtifactHistory, ProjectKnowledge recipes; ship the 4 task-type compaction policies; render citation chips for both Episodes and Artifact versions; drop every `#[deprecated]` bridge from 17a in atomic per-crate cutover.
**Depends on**: Phase 17a (newtype + bridges), Phase 14a (ArtifactStore for ArtifactHistory writes)
**Requirements**: REC-01, REC-02, REC-03, REC-04, REC-05, REC-06, REC-07, REC-08, REC-09, REC-10, CONV-03, CONV-04
**Source**: `.planning/Helios_blueprint_v1.0_unified.md` §7 (Memory System — recipes 1-5), §16 (compaction triggers); `.planning/adr/0003-conversation-supra-session.md` (Breaking Changes — now applies as bridge-removal + new-recipe sequencing); `.planning/adr/0003a-conversation-id-bridge-strategy.md` (cleanup spec); `.planning/CONTEXT.md` terms: Recipe, Episode, Digest, ProjectKnowledge
**Success Criteria** (what must be TRUE):
  1. **Bridge-drop subphase first** (atomic per-crate, topo-sort: helios-core → helios-memory → helios-engine → helios-tools → studio/src-tauri): all `#[deprecated]` bridges removed; `cargo clippy --workspace -- -D deprecated` passes; grep returns zero hits for bridge sentinels
  2. 4 new recipes (EpisodicLog, ConversationDigest, ArtifactHistory, ProjectKnowledge) implemented as `helios-memory::recipes::*`; auto-write triggers from the event bus; recall integration tests cover RRF hybrid scoring, time-bounded queries, and consolidation freshness ≤ 60 s
  3. Conversation compaction triggers at > 80 % budget and replaces oldest 50 % turns with a ConversationDigest; pinned-no-matter-what set verified (scratchpad + last 5 turns + last VerifyReport + active artifact references); Long-running Act and Subagent compaction policies have their own tests; user `/compact` and `/unpack` commands work
  4. Citation chips render `[scratchpad:line N]`, `[ep:HLC]`, `[artifact:title#hunk]`; click navigates correctly; Episode chips open the memory inspector with surrounding context
  5. Performance gates met on a 10 k-episode corpus: hybrid RRF p99 ≤ 200 ms; consolidation freshness ≤ 60 s; scratchpad load on session resume ≤ 50 ms p95
**Plans**: TBD
**UI hint**: yes
**UI-SPEC**: §6 CitationChip + MemoryChip composites, §7 WF-9 (memory inspector), §7 WF-13 (compaction toast)

### Phase 18: Office Files & Streaming Polish [v1.1 — DEMOTED FROM v1.0]
**Goal**: Office-file artifacts (DOCX / XLSX / PPTX structured edit, PDF read, Jupyter notebooks with Pyodide) round out the artifact matrix; ModelRouter polish + EngineEvent broadcast hardening. **Demoted to v1.1 on 2026-04-29** — alpha and beta ship 4 of 9 renderers (Markdown, code, Mermaid, SVG); office files are breadth, not depth. Each office format is a multi-day Rust-lib integration; bundling them was over-promise from the unified-blueprint expansion.
**Depends on**: Phase 7 (artifact pane + renderers), Phase 5 (BYOK), Phase 14b (gitoxide MVCC for round-tripped office-file commits)
**Requirements**: OFF-01, OFF-02, OFF-03, OFF-04, OFF-05, OFF-06, OFF-07, OFF-08, MDL-11, MDL-12, MDL-13, MDL-14, MDL-15, MDL-16, EVT-01, EVT-02, EVT-03, EVT-04, EVT-05, EVT-06
**Source**: `.planning/Helios_blueprint_v1.0_unified.md` §8 (Provider & Model Layer), §9 (Artifact System — office files), §16 (Streaming & Event Model); `.planning/multi-provider-overview.md` (mirrors §8); `.planning/CONTEXT.md` terms: Provider, Model, TwoTierModel, Artifact, EngineEvent, StudioEvent
**Success Criteria** (what must be TRUE):
  1. DOCX (docx-rs) round-trips OOXML through a typed tree; XLSX (calamine + umya-spreadsheet) edits at cell level; PDF (pdf-extract) is read-only with text extraction; .ipynb reader + cell-granular diff (Pyodide cell execution deferred to Phase 19 sidecar); Mermaid + SVG renderers and source-diff land. **PPTX deferred to v1.2** (2026-04-29: no production-grade Rust crate; pptx-rs unmaintained, pandoc-bridge violates no-external-binary posture)
  2. Office-file size limits enforced (DOCX 10 MB, XLSX 25 MB, PDF 100 MB, .ipynb 5 MB); over-limit shows banner + "open externally" action
  3. ModelRouter composes TwoTierModel default with PhaseOverrides for Plan / Act / Verify / Reflect; per-project and per-Session overrides work; capability gate refuses tool_use-incapable Models for Act with a clear startup error
  4. fallback_chain on 429 / 5xx works; circuit breaker (3 fails / 30 s open) verified; ProviderRateLimiter token-bucket per provider; `Arc<Mutex<...>>` lock holds zero `.await`s (clippy enforced); CostTracker surfaces `$X today · $Y session` with cost_warn_threshold and cost_hard_cap
  5. New `OpenAICompatModel` works against vLLM, LM Studio, llama.cpp, and at least one OpenAI-compatible third-party endpoint
  6. Smart-prompt assembly emits `AgentEvent::PromptComposed { sources, sizes }` once per phase in the engine loop; `EventReplayService::replay_by_conversation(conversation_id, since: HlcStamp)` reconstructs past episodes from the Lunaris Episode log (episodes carry serialized `AgentEvent` JSON per `LunarisPort::project_by_conversation`); `ChunkCoalescer` in Studio IPC batches `StudioEvent::TokenChunk` events within a 16 ms window into `StudioEvent::TokenBatch { content: String }` achieving ≥ 40 fps. **Broadcast-bus drop-class invariant (T10) deferred to v1.2** — no `tokio::sync::broadcast` bus exists in the current architecture; the direct `EventSink::emit()` path has no overflow scenario. `EngineEvent` was renamed `AgentEvent` in `helios-core/src/event.rs`; the broadcast-bounded-at-1024 / drop-class language referenced a bus that was never built.
**Plans**: TBD
**UI hint**: yes

## Progress

**Execution Order (re-laddered 2026-04-29):**
- **v1.0-alpha** (target 2026-05-27 base / 2026-05-20 aggressive): finish 2-03 → 3-05/06/07 → 12 → 13 → 14a → 17a. P5 BYOK ran parallel; engine completion (P1) and shipped phases (4, 6, 8, 9, 10, 11) done.
- **v1.0-beta** (~6 weeks after alpha): 14b → 16 → 17b. P14b depends on 17b for ArtifactHistory; sequence 16 first, then 17b, then 14b.
- **v1.1** (~10 weeks after beta): 15, 18, sidecar daemon (new), remaining 6 recipes (new).

| Phase | Plans | Status | Rung | Completed |
|-------|-------|--------|------|-----------|
| 1. Engine Completion | 3/3 | **DONE** | v1.0-alpha | 2026-04-25 |
| 2. Tauri Foundation & Shell | 3/3 | **DONE** (design tokens landed in 12-03; AppearanceSection + tokens.css confirmed) | v1.0-alpha | 2026-04-29 |
| 3. Chat Composer & Streaming | 7/7 | **DONE** (SlashMenu, MentionMenu, AttachmentPreview confirmed on disk) | v1.0-alpha | 2026-04-29 |
| 4. Session Management | 7/7 | **DONE** | v1.0-alpha | 2026-04-26 |
| 5. Model Providers (BYOK) | 7/7 | **DONE** | v1.0-alpha | 2026-04-26 |
| 6. Artifact Tools | 5/5 | **DONE** (helios-tools-artifact crate exists) | v1.0-alpha | 2026-04-27 |
| 7. Artifact Pane & Renderers | TBD/TBD | **DONE** (4 of 9 renderers shipped: Markdown, code, Mermaid, SVG; office renderers deferred to v1.1) | v1.0-alpha | 2026-04-27 |
| 8. Artifact Editing & Diff | 7/7 | **DONE** (line diff only; AST-aware → Phase 15 in v1.1) | v1.0-alpha | 2026-04-27 |
| 9. Memory Surface | 9/9 | **DONE** | v1.0-alpha | 2026-04-27 |
| 10. Agent Surface | 12/12 | **DONE** | v1.0-alpha | 2026-04-28 |
| 11. MCP Integration | 7/7 | **DONE** | v1.0-alpha | 2026-04-28 |
| 12. Settings & System | 8/8 | **DONE** (all 8 plans: ProjectService, SessionExporter, theme, tray, settings panel, cmd palette, project UI, export dialog) | v1.0-alpha | 2026-04-29 |
| 13. Accessibility & Onboarding | 5/5 | **DONE** (a11y primitives, auto-updater, onboarding, ARIA hardening, contextual tips) | v1.0-alpha | 2026-04-29 |
| 14a. Workspace Scaffold + Min Artifact VCS | 8/8 | **DONE** (helios-vcs crate + gix backend + diff + WorkspaceService + IPC + ProjectPicker + sidebar toggle + integration) | **v1.0-alpha** | 2026-04-29 |
| 17a. ConversationId Newtype + Bridge | 5/5 | **DONE** (newtype + Session fields + trait bridges + LunarisPort impl + migration tests) | **v1.0-alpha** | 2026-04-29 |
| 14b. Full Artifact VCS + ProjectRepoIntel | 6/6 | **DONE** (branch+log, restore+hunks, blame, ProjectRepoIntel scanner, RepoIntelService+IPC w/60s TTL, FileTreePanel intel section) | **v1.0-beta** | 2026-04-29 |
| 16. Extensibility Surface | 8/8 | **DONE** (helios-skill, helios-extensibility, hook dispatcher, subagent runtime w/4+16 caps, plugin manager+marketplace, skills chip, e2e suite) | **v1.0-beta** | 2026-04-29 |
| 17b. Recipes 2-5 + Compaction + Drop Bridges | 8/8 | **DONE** (bridge-drop, EpisodicLog, ConversationDigest, ArtifactHistory, ProjectKnowledge, LongAct+Subagent compactors, citation chips+MemoryInspector, perf gates+/compact+/unpack) | **v1.0-beta** | 2026-04-29 |
| 15. Code Intelligence | 0/TBD | Not planned | **v1.1 (demoted)** | — |
| 18. Office Files & Streaming Polish | 0/TBD | Not planned | **v1.1 (demoted)** | — |
| 19. Sidecar daemon + Schedules + Telegram | 0/TBD | Not planned (NEW v1.1) | v1.1 | — |
| 20. Recipes 6-11 + Cloud Sync | 0/TBD | Not planned (NEW v1.1) | v1.1 | — |

---

*Roadmap created: 2026-04-21 (v0.1.0-alpha)*
*Milestone archived: 2026-04-25 (v0.1.0-alpha -> v1.0 Helios Studio)*
*v1.0 Roadmap created: 2026-04-25 -- 13 phases, 94 v1 requirements, standard granularity*
*v1.0 Roadmap expanded: 2026-04-28 -- 18 phases, ~160 v1 requirements (added WS, VCS, CI, EXT, SUB, REC, CONV, OFF, MDL routing, EVT categories from unified blueprint at .planning/Helios_blueprint_v1.0_unified.md). Phases 1-9 shipped; Phase 10 in progress; phases 14-18 await /gsd-discuss-phase 14.*
*Note: Phase numbering resets to 1 for the v1.0 milestone (new product, distinct from engine milestone)*
