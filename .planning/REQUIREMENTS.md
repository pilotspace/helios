# Requirements: Helios Studio

**Defined:** 2026-04-25
**Milestone:** v1.0 Helios Studio (Desktop Alpha)
**Core Value:** A memory-first Rust agent harness realized as a chat-first desktop Studio — Lunaris bi-temporal storage, real diff and inline editing, confident agent UX with Plan → Act → Verify → Reflect loop, progressive disclosure.
**Sources:** `.planning/Helios_PRD_v1.0.md` (PRD §8), `.planning/Helios_blueprint_v1.0.md` (architecture), `.planning/Helios_design_v1.0.md` (design system), `.planning/research/` (Claude Code patterns)

---

## v1 Requirements (v1.0 Desktop Alpha)

### Foundation & Shell

`studio/src-tauri/` + `studio/src-ui/`: Tauri 2 desktop application with Helios engine embedded.

- [x] **SHL-01**: Tauri 2 workspace setup — `studio/src-tauri/` as Cargo workspace member, `studio/src-ui/` as pnpm workspace. Helios engine crates consumed as path deps. `tauri-plugin-keychain`, `tauri-plugin-updater`, `tauri-plugin-dialog`, `tauri-plugin-fs`, `tauri-plugin-notification` registered. macOS 13+, Linux x86_64 + arm64.
- [x] **SHL-02**: `AppState` in Tauri backend — `SessionManager`, `ArtifactManager`, `SkillManager`, `ApprovalRouter`, `McpService`, `ModelService` as managed Tauri state. One `ActiveSession` per conversation with `CancellationToken` tree.
- [x] **SHL-03**: Tauri IPC bridge — `Channel<StudioEvent>` for streaming agent events to frontend. `invoke()` for commands. `StudioEvent` enum with variants: `TokenChunk`, `AssistantMessage`, `ToolDispatch`, `ToolResult`, `ArtifactCreated`, `ArtifactUpdated`, `PhaseStart`, `PhaseComplete`, `Recalled`, `ApprovalRequest`, `CostUpdate`, `SessionResumed`, `Error`.
- [x] **SHL-04**: TypeScript bindings via Specta v2 — Rust types auto-generate TS interfaces in `studio/src-ui/src/ipc/bindings.ts`. Build-time generation via `build.rs`.
- [ ] **SHL-05**: Shared design system — Geist Sans (UI body) + Geist Mono (code) + Fraunces (editorial). Tailwind v4 with `@theme` OKLCH tokens. Warm-dark default palette (`--bg-deep: #0F0E0D`, `--accent: #E8833A`). Light mode ships day-one. 4px grid. shadcn/ui primitives.
- [ ] **SHL-06**: Desktop system tray with agent status and actionable menu (running/idle/error states).
- [ ] **SHL-07**: Desktop auto-updater via `tauri-plugin-updater` with signed `latest.json`.

### Engine Completion (carried forward)

Wire the full Plan → Act → Verify → Reflect loop with real Verifier before Studio integration.

- [ ] **ENG-02**: `run(Session<Idle>, prompt, ctx) -> HeliosResult<Session<Finished>>` — Plan phase dispatches to planner with `Phase::Plan`, receives plan tree, persists each node as Episode; Act phase runs one step at a time via executor; Verify phase calls `Verifier::verify(step, artifacts)` and persists `VerifyReport`; Reflect phase dispatches to planner with verify report, revises plan or exits. Full integration test: `test_plan_act_verify_reflect_full_cycle`.
- [ ] **ENG-05**: `VerifyPhase` runs after every Act phase — `VerifyReport::passed == false` routes back to planner for Reflect; revisions stored as new HLC-versioned plan nodes. ≥ 3 tests: verifier-passes-advances, verifier-fails-triggers-reflect, verifier-timeout-error.
- [x] **ENG-08**: HELIOS.md hierarchy composer — enterprise (`/etc/helios/HELIOS.md`) → user (`~/.helios/HELIOS.md`) → project (git tree walk) → cwd subdirectories → Lunaris consolidated facts (7th layer). Merges with headers; last wins. `paths:` frontmatter for glob-conditional rules.

### Chat Composer & Conversation

`studio/src-ui/src/components/chat/`: ChatView ported from PilotSpace patterns.

- [x] **CHAT-01**: Chat composer — bottom-anchored, max-width 768px, auto-grow to 280px then internal scroll, rounded 12px. Attach (+) and `@` context chip region left-inside; model picker pill, tool toggles, send/stop right-inside.
- [ ] **CHAT-02**: Slash menu — inline cmdk popover anchored to caret, 420px wide, fuzzy-matched with keyword aliases, grouped sections (Commands · Prompts · Agents · Recent). Esc leaves literal "/". Tab autocompletes.
- [ ] **CHAT-03**: `@` mention menu — categories: Files, URLs, Past chats, Artifacts, Memory, MCP tools. Chips render inline, backspace-atomic, path shown on hover.
- [ ] **CHAT-04**: Attach image via paste, drag-drop, or attachment button; up to 10 per message. Thumbnails above composer.
- [ ] **CHAT-05**: Attach file (txt, md, pdf, csv) as context; extracted content shown in composer preview.
- [x] **CHAT-06**: Streaming text — 24ms token batching (~40fps), progressive markdown, incremental syntax highlighting (Shiki), pulsing caret at stream tip.
- [x] **CHAT-07**: Stop-generation button — replaces Send in place during streaming. Server-side abort via `CancellationToken`. Synthetic `ToolResult::Error("Interrupted")` for in-flight tools (Claude Code invariant #1).
- [ ] **CHAT-08**: Edit-to-branch — edit any user message, regenerate as sibling branch. `◀ 2/3 ▶` arrows visible.
- [ ] **CHAT-09**: Copy response as Markdown button on every assistant message.
- [ ] **CHAT-10**: Regenerate response as sibling branch (non-destructive).
- [x] **CHAT-12**: Keyboard shortcuts — `⌘Enter` send, `Shift+Enter` newline, `⌘Shift+.` stop, `↑` edit last.
- [ ] **CHAT-14**: Session auto-titling after 50 tokens of user input; never use first user message as title.
- [ ] **CHAT-15**: Session rename on hover from sidebar.
- [ ] **CHAT-17**: "Jump to bottom" floating pill appears when user scrolls > 100px up during streaming.

### Artifact Surface

`studio/src-ui/src/components/artifact/`: the distinguishing product feature.

- [ ] **ART-01**: Artifact pane opens on right when agent creates an artifact — 40% soft-open, user can pin 100%. Never auto-steer; preserve user scroll and focus.
- [ ] **ART-02**: Drag-resizable gutter between chat and artifact; persist user's preferred width per-Project.
- [ ] **ART-03**: Multi-artifact tab strip — up to 6 tabs visible, overflow dropdown. Browser-style tab UX.
- [ ] **ART-04**: Per-kind renderers — Code (Monaco), Markdown (TipTap), HTML (sandboxed iframe), React/JSX (sandboxed iframe w/ esbuild Worker), SVG (direct embed), Mermaid (mermaid-js), Python (Pyodide), JSON/YAML/TOML (Monaco), CSV (table + chart views).
- [ ] **ART-05**: Preview/Code segmented toggle for kinds that have both (HTML, React, SVG, Mermaid).
- [ ] **ART-06**: Direct inline editing — click into code or preview and type. Manual edits create new version with `created_by: User`. Helios respects manual edits on next AI invocation.
- [ ] **ART-07**: Element picker in HTML/React preview — hover highlights DOM elements with crosshair; click inserts `@element#id` chip into composer.
- [ ] **ART-08**: Surgical regeneration — highlight text in Code view, right-click → "Ask Helios to rewrite this selection." Only selected lines regenerate.
- [ ] **ART-09**: Version timeline — up to 5 tabs for recent versions, collapsed "History" strip for older. Promote any autosave to named version with one click. MVCC-backed by Lunaris Episodes.
- [ ] **ART-10**: Diff view — side-by-side for >10 line changes, inline hunks for smaller. Per-hunk accept/reject (Cursor pattern).
- [ ] **ART-12**: Export menu — Download as file, Copy to clipboard, Save to project directory.
- [ ] **ART-13**: Detach-to-window (desktop) — `⌘Shift+D` opens artifact in separate Tauri `WebViewWindow`.
- [ ] **ART-15**: On artifact runtime error — inline red-border banner + stack trace collapsed + "Fix with Helios" button + "Revert to last working version."
- [ ] **ART-17**: `@artifact:[title]` in composer opens fuzzy picker over all artifacts in Project.
- [ ] **ART-18**: Python artifacts execute in Pyodide Worker; stdout and exceptions render inline; charts render inline.
- [ ] **ART-19**: Artifact content size limits — Markdown 200KB, Code 500KB, HTML 1MB, Image 5MB, JSON/YAML/TOML 500KB.

### Artifact Tools

`crates/helios-tools-artifact/`: artifact CRUD as Helios tools, registered in ToolRegistry.

- [ ] **ATOOL-01**: `ArtifactCreate` tool — creates artifact with `{kind, title, content}`. PostToolUse hook commits to Lunaris MVCC. Returns `{artifact_id, version_id, renderer}` (not full content — keeps model context lean). `isConcurrencySafe: false`, `interruptBehavior: block`.
- [ ] **ATOOL-02**: `ArtifactUpdate` tool — updates artifact with `{artifact_id, content, diff_hunks?}`. Creates new MVCC version in Lunaris. `backfillObservableInput` adds `previous_version_id` for hooks/audit without busting model prompt cache. `isConcurrencySafe: false`, `interruptBehavior: block`.
- [ ] **ATOOL-03**: `ArtifactGet` tool — reads artifact by ID at optional HLC timestamp. Returns full content (model needs it to reason). `isConcurrencySafe: true`, `maxResultSizeChars: u64::MAX` (no spill).
- [ ] **ATOOL-04**: `ArtifactList` tool — lists artifacts in session/project with filters. Returns summaries (bounded ~4KB). `isConcurrencySafe: true`.
- [ ] **ATOOL-05**: `ArtifactDiff` tool — computes diff between two versions of an artifact. Returns structured hunks for per-hunk accept/reject.

### Memory Surface

`studio/src-ui/src/components/memory/`: project-scoped, auditable, citation-first.

- [ ] **MEM-S01**: Memory scoped to Projects — not global. Scope boundary: `source LIKE 'helios:transcript/<project_id>/%'`. Project identity: canonical git root (same as Claude Code's `sanitizePath(getAutoMemBase())`). Optional "Global memory" toggle in settings, off by default.
- [ ] **MEM-S02**: Per-session Incognito mode — composer has ghost icon + gray border. Memory not written or read. Ephemeral session ID not stored in project namespace.
- [ ] **MEM-S03**: Inline citation chip under AI reply when memory is used — shows count + preview titles. Data flow: `build_context()` → `AgentEvent::Recalled { hits: Vec<CitationHit> }` → Tauri IPC → citation chip components. Each chip: filename, preview snippet, HLC timestamp, relevance score.
- [ ] **MEM-S04**: Citation chip expansion — full list of memory items with source content quoted + jump-to-source link. Click navigates to artifact version at that HLC via `as_of()`.
- [ ] **MEM-S05**: Toast-with-undo on every memory write — "Saved: [summary] · Undo · Manage." Copy ChatGPT wording. Never silently update memory.
- [ ] **MEM-S06**: Settings → Memory — editable list, one memory per row, inline edit, delete, search. Per-Project toggle to pause/reset.
- [ ] **MEM-S07**: Cross-session artifact semantic recall — `@artifact` mention searches all past artifacts in Project via `LunarisPort::recall()` RRF-hybrid. No extra API call (replaces Claude Code's Sonnet sideQuery).
- [ ] **MEM-S08**: Bi-temporal hover tooltips on memory entries — when (valid time) · recorded (transaction time) · superseded.
- [ ] **MEM-S09**: Memory write security — only trusted settings sources (user/enterprise) can redirect Lunaris storage path. Project-committed config cannot override `autoMemoryDirectory`.

### Agent Surface

`studio/src-ui/src/components/chat/` + `approval/`: progressive disclosure for long-running agents.

- [ ] **AGT-01**: `Shift+Tab` cycles three permission modes — Normal · Plan · Accept-edits. Persistent status pill at bottom-right of composer.
- [ ] **AGT-02**: Plan mode — agent produces editable Markdown plan artifact. Four-option approval dialog: (1) Yes, auto-accept edits (2) Yes, manually approve each (3) No, refine the plan (4) Tell agent what to change.
- [ ] **AGT-04**: Subagent spawn (Task tool) renders as colored pill inline with collapsed single-line summary. `SubagentPill` maps to Claude Code's `task-notification` pattern.
- [ ] **AGT-05**: Subagent pill click expands to show prompt + output in overlay.
- [ ] **AGT-06**: Todo-list right-rail panel for multi-step agent work — pending/in-progress/complete states. Driven by Plan → Act → Verify → Reflect phase events. Each task expandable to show tool-call trace.
- [ ] **AGT-07**: Per-turn checkpoints — every assistant turn creates a checkpoint automatically. Stored as Lunaris Episode with HLC.
- [ ] **AGT-08**: `⌘Shift+Z` opens 4-option rewind menu — restore conversation · restore artifacts · restore both · summarize from here. Powered by Lunaris `as_of()` bi-temporal queries.
- [ ] **AGT-10**: Persistent kill switch always visible in header when agent is actively running. Clicks trigger `CancellationToken::cancel()` → synthetic `ToolResult::Error("Interrupted")` for all in-flight tools.
- [ ] **AGT-11**: Permission cascade with 3 UI tiers — AUTO (no UI, read-only tools), DEFAULT (inline approval card, write tools), CRITICAL (blocking modal with 5-min auto-reject timer, destructive ops). Maps to `helios-engine::policy` five-layer cascade.
- [ ] **AGT-12**: Cost ticker during agent runs — live counter `Xm Ys · $Z.ZZ · N steps` in header. Driven by `AgentEvent::TokenUsed { usage, model, phase }`. Context window percentage for amber/red threshold states.
- [ ] **AGT-13**: Hard spend cap in settings with graceful fallback to cheaper model (TwoTierModel executor downgrade).
- [ ] **AGT-14**: Phase-grouped tool-call rendering — group related tools into named phases ("Research · 5 searches", "Implementation · 12 edits"). Each phase collapsed to single row with count, expand-all at phase level. Errors auto-expand.
- [ ] **AGT-16**: Tool-call errors auto-expand in the transcript.

### Model Providers (BYOK)

`studio/src-tauri/src/services/model_service.rs` + `studio/src-ui/src/components/settings/ModelConfig.tsx`

- [ ] **MDL-01**: BYOK support for Anthropic, OpenAI, Gemini, Azure OpenAI, AWS Bedrock. Keys stored in OS keychain via `tauri-plugin-keychain`.
- [ ] **MDL-02**: BYOK for local providers — Ollama, vLLM, LM Studio (OpenAI-compatible endpoint).
- [ ] **MDL-04**: Per-session default model; per-message override via dropdown.
- [ ] **MDL-05**: "Auto" default model — picks Sonnet for most tasks, Haiku for light, Opus for heavy. Actually-used model labeled as subtle badge under each response.
- [ ] **MDL-06**: Model picker pill — name + descriptor + cost tier indicator (○◐●).
- [ ] **MDL-08**: BYOK key validation on entry — test API call, show success/failure inline.
- [ ] **MDL-09**: Per-provider rate limit detection with exponential backoff retry.
- [ ] **MDL-10**: Circuit breaker — 3 consecutive failures → 30s pause → probe; graceful fallback to secondary model.

### MCP Integration

`crates/helios-mcp/` (existing) + `crates/helios-artifact-mcp/` (new) + settings UI.

- [ ] **MCP-01**: MCP client supports stdio and Streamable HTTP transports. Exponential backoff reconnect (5 attempts, 1s → 30s). Only remote transports reconnect; stdio terminal failure is permanent.
- [ ] **MCP-02**: OAuth 2.1 PKCE flow for HTTP MCP servers — RFC 9728 PRM discovery, DCR, PKCE auth, token exchange. Tokens stored in OS keychain via `tauri-plugin-keychain`.
- [ ] **MCP-03**: MCP server config UI — add/remove/test in Settings. Connection state machine: Connected / Failed / NeedsAuth / Pending / Disabled. Status indicator per server.
- [ ] **MCP-04**: 3 in-process MCP servers — `helios-artifact`, `helios-session`, `helios-memory`. Implemented via tokio mpsc `InProcessTransportPair`. Tools registered in ToolRegistry under `mcp__helios_artifact__*`, `mcp__helios_session__*`, `mcp__helios_memory__*` namespaces.
- [ ] **MCP-05**: `helios-artifact` server verbs — `artifact_list`, `artifact_get`, `artifact_create` (w/ approval), `artifact_update` (w/ approval), `artifact_history`.
- [ ] **MCP-09**: Tool name namespacing — `mcp__<server>__<tool>` pattern. Deny rule prefix matching: `mcp__server1` blanket-denies all tools from that server. Capability gating: skip tool/resource/prompt fetch if capability absent.

### Settings & Polish

`studio/src-ui/src/components/settings/` + keybindings.

- [ ] **SET-01**: `⌘K` command palette — cmdk, scoped sections (Navigate · Actions · Recent Chats · Settings · Help).
- [ ] **SET-02**: `?` keyboard shortcut overlay showing all shortcuts (Linear pattern).
- [ ] **SET-03**: Settings panel with search (Linear pattern). Left-nav modal layout.
- [ ] **SET-04**: Dark and light themes per design brief — warm-dark default (#0F0E0D bg, #E8833A accent), light mode (#FAF8F4 bg, #C06020 accent). System-default detection.
- [ ] **SET-06**: Project creation/rename/archive/delete. Projects as folders with shared instructions + knowledge.
- [ ] **SET-07**: Session export as Markdown or JSON.
- [ ] **SET-08**: Accessibility — keyboard navigation complete for all primary flows; screen reader labels (ARIA) on every interactive element; reduced-motion respect.
- [ ] **SET-09**: Accessibility — colorblind-safe state indicators (shape encoding redundant with color).

### Session Management (ported from Claude Code with Helios DNA)

- [ ] **SESS-01**: Session sidebar — 280px wide, collapsible to 56px icon rail. Time groupings: Pinned · Today · Yesterday · Last 7 days · Last 30 days · Older (virtualized). Projects as folders.
- [ ] **SESS-02**: Session resume — `session_resume(session_id)` IPC → `LunarisPort::recall()` → reconstruct `Vec<Message>` in HLC order → `Session<Idle>::resume(messages)` → emit `session_resumed` event.
- [ ] **SESS-03**: Session fork — new `session_id` with HLC range query of parent. Fork creates a branch from any conversation turn via Lunaris.
- [ ] **SESS-04**: History search — `⌘F` searches scoped to folder or global. `⌘Shift+O` new chat.
- [ ] **SESS-05**: Onboarding — time-aware greeting + four suggestion chips calibrated to artifact strengths. No forced tour. First-artifact celebration toast. BYOK setup within first 60 seconds.

### Workspace Model (Codex-style)

Source: unified blueprint §4. `<project>/.helios/` is the unit of scope; "project = folder on disk". REQ prefix `WS-`.

- [ ] **WS-01**: On Studio launch, user is shown an Open-Project dialog (no chat surface yet); choices are (a) Open existing folder, (b) Create new project (parent dir + name → folder + `.helios/` scaffold), (c) Recent projects list persisted in `~/.helios/recents.json`.
- [ ] **WS-02**: When the user picks "scratch" or starts a chat without a folder argument, Studio auto-creates `~/Documents/Helios/scratch/<YYYY-MM-DD-HHMM>/` and treats it as a normal Project (satisfies "automatic create if miss").
- [ ] **WS-03**: On project open, Studio reads `<project>/.helios/settings.toml`, lists sessions in `<project>/.helios/sessions/`, restores the last active Session if any, and surfaces the chat composer.
- [ ] **WS-04**: `<project>/.helios/` scaffolding creates the full subtree on first use: `settings.toml`, `.local.toml`, `HELIOS.md`, `sessions/`, `scratchpads/`, `memory/`, `skills/`, `commands/`, `agents/`, `hooks/`, `plugins/`, `output-styles/`, `artifacts/`, `mcp/`, `.cache/` plus a `.gitignore` for `.local.toml`, `sessions/*.events.jsonl`, `memory/recall.cache.bin`, `artifacts/.git/`, `.cache/`.
- [ ] **WS-05**: Each Session belongs to exactly one Project; switching projects unloads the active Session and loads the target's session index. No global session pool.
- [ ] **WS-06**: `HELIOS.md` at `<project>/.helios/HELIOS.md` is always loaded into the Plan-phase prompt prefix (claude-code parity for CLAUDE.md); user-editable; participates in the existing 7-layer hierarchy (ENG-08).
- [ ] **WS-07**: Left sidebar exposes an IDE-style toggle between (a) Agent panel (sessions, agents, subagents, todos) and (b) File-tree panel (project files, artifact tree); single-pane, switchable; persisted per-project.
- [ ] **WS-08**: Recent projects list supports pin / unpin and remove-from-recents from the Open-Project dialog and from `Cmd+K`.

### Version Control & Sync

Source: unified blueprint §9 (artifact MVCC) and §17 (sync horizon). REQ prefix `VCS-`. ADR-0002 governs.

- [ ] **VCS-01**: New crate `crates/helios-vcs/` wraps `gix` (gitoxide) and exposes `ArtifactStoreApi` (`create`, `update`, `get`, `list_versions`, `diff`, `delete`); `VersionRef` is a `gix` commit oid; pure-Rust, no shell-out.
- [ ] **VCS-02**: Every artifact mutation creates a commit in `<project>/.helios/artifacts/.git/`; commit identity is a synthetic Helios author (configurable to user identity); commits never write to the user's `<project>/.git/`.
- [ ] **VCS-03**: `ArtifactStore::diff(id, from, to)` returns a structured `DiffPlan` consumable by ART-10 hunk UI; AST-aware mode (CI-04) wraps line diff for code kinds.
- [ ] **VCS-04**: `ArtifactStore::list_versions(id)` returns a `Vec<VersionMeta>` ordered by HLC, joined with `ArtifactHistory` recipe rows for semantic descriptions.
- [ ] **VCS-05**: gitoxide-managed `.helios/artifacts/.git/` is gitignored from the user's project repo by default (machine-local until v1.1 cloud sync).
- [ ] **VCS-06**: `helios-vcs` exposes a read-only `ProjectRepoIntel` API for the user's `<project>/.git/` (current branch, `HEAD` oid, dirty?, recent commits) so the agent can answer questions about user code without ever writing.

### Code Intelligence

Source: unified blueprint §10. REQ prefix `CI-`.

- [ ] **CI-01**: New crate `crates/helios-treesitter/` wraps `tree-sitter` and registers parsers for the v1.0 language set: Rust, TypeScript / JavaScript, Python, Go, Java, C / C++, Ruby, Swift, Kotlin (10 langs).
- [ ] **CI-02**: `helios-treesitter` ships a Markdown text-tree parser that yields an outline tree (heading → subheading → list / paragraph) for navigation and chunking.
- [ ] **CI-03**: Symbol outline API: `outline(file) → Vec<SymbolNode>` produces a hierarchical outline (functions, types, methods) consumable by the file-tree panel and the model context.
- [ ] **CI-04**: AST-aware diff: when the artifact kind is one of the 10 supported langs (or Markdown), the diff renderer (ART-10) augments line hunks with AST-block tags so per-hunk accept respects scope boundaries.
- [ ] **CI-05**: Semantic chunking: `chunks(file, target_tokens)` splits by AST nodes (function / class / heading) instead of line windows, used by `ProjectKnowledge` retrieval and `EpisodicLog` indexing.
- [ ] **CI-06**: In-file go-to-definition: `defn_at(file, position) → Option<Range>` resolves declarations within the same file (no cross-file LSP in v1).
- [ ] **CI-07**: Parsed AST cache lives at `<project>/.helios/.cache/treesitter/` keyed by file hash; invalidated on artifact write or external file mtime change.

### Extensibility Surface

Source: unified blueprint §11. Full claude-code parity. REQ prefix `EXT-`.

- [ ] **EXT-01**: New crate `crates/helios-skill/` loads skills from `<project>/.helios/skills/<name>/SKILL.md` (project-level) and `~/.helios/skills/<name>/SKILL.md` (user-level); project overrides user when names collide.
- [ ] **EXT-02**: `SKILL.md` schema (claude-code-shaped): YAML frontmatter (`name`, `description`, `triggers`, `inputs`, `outputs`, `model`?) + markdown body as system-prompt prefix; resources in the skill's directory addressable via `{{skill.dir}}`.
- [ ] **EXT-03**: Skill dispatcher is **model-invoked**: relevant skills are exposed to the planner; activation is recorded as a Skill Episode; skill activation is event-bus-visible (UI shows a chip with skill name + version).
- [ ] **EXT-04**: New crate `crates/helios-extensibility/` ships loaders for slash commands (`<scope>/.helios/commands/<name>.md`), named agents (`<scope>/.helios/agents/<name>.md`), hooks (`<scope>/.helios/hooks/hooks.json`), plugins (`<scope>/.helios/plugins/<name>/plugin.toml`), and output styles (`<scope>/.helios/output-styles/<name>.md`).
- [ ] **EXT-05**: Slash commands — markdown bodies become the user message; frontmatter configures `args`, `model`, `agent`, `description`; user-discovery via the cmdk slash-menu (CHAT-02) merges ours with the user's set.
- [ ] **EXT-06**: Named agents — frontmatter declares `name`, `description`, `model`, `default_recipes`, `system_prompt`; spawnable via `@<name>` (CHAT-03 mention) and `/agent <name>`; agent owns its own context window.
- [ ] **EXT-07**: Hook handler dispatch (command-only in v1.0): hooks fire on engine events `PreToolUse`, `PostToolUse`, `UserPromptSubmit`, `SessionStart`, `Stop`, `SubagentStart`, `SubagentStop`; handler is a shell command; stdin = JSON event payload; non-zero exit + stderr surface as a `HookFailed` engine event.
- [ ] **EXT-08**: Hook config matches claude-code shape: `{ "PreToolUse": [{ "matcher": "Bash:*", "hooks": [{ "type": "command", "command": "..." }] }] }`; matcher prefix-matches against tool name namespace.
- [ ] **EXT-09**: Plugins — `plugin.toml` declares bundled `skills/`, `commands/`, `agents/`, `hooks/`, `output-styles/` subdirs; loader registers every member through the existing per-kind loaders; one disable switch per plugin.
- [ ] **EXT-10**: Output styles — markdown defines a formatting profile applied to assistant responses (sections, tone, length contracts); user picks one per Project or per Session; activation is recorded.
- [ ] **EXT-11**: Marketplace registry hook — `helios-extensibility` exposes a remote-registry adapter (HTTP JSON) that lists installable plugins, fetches plugin tarballs, signs by sha256, and installs into `~/.helios/plugins/<name>/`; the public registry endpoint URL ships disabled by default.
- [ ] **EXT-12**: Settings cascade resolution for extensibility: user-level loaders run first, then project; `<project>/.helios/.local.toml` can disable individual plugins / skills / agents without editing the git-tracked files.

### Subagent Runtime

Source: unified blueprint §12. REQ prefix `SUB-`.

- [ ] **SUB-01**: Engine exposes `helios-engine::subagent::SubagentBrief` and `SubagentSummary` typed shapes (declared in `helios-core`); brief carries `name`, `task`, `inputs`, `allowed_recipes`, `allowed_tools`, optional `cancel_token`; summary carries `outcome`, `artifacts`, `key_facts`, `episode_refs`.
- [ ] **SUB-02**: Hybrid invocation: planner can spawn typed subagents during Plan/Act dispatch; the user can invoke explicitly via `@<agent-name>` or `/agent <agent-name> <task>`; both paths produce the same `SubagentPill` (AGT-04) UI.
- [ ] **SUB-03**: Each subagent runs as a child `Session<S>` on its own tokio task with its own event channel and its own scratchpad; parent does not see child token chunks (only the final `SubagentSummary`).
- [ ] **SUB-04**: Per-Session concurrency cap (default 4) and global cap (default 16) configured in `settings.toml`; cap-overflow spawn requests queue and emit `SubagentQueued` event; UI surfaces the queue depth.
- [ ] **SUB-05**: Memory recipe scoping per subagent type: a `researcher` agent gets `EpisodicLog` + `ProjectKnowledge`; a `code-reviewer` gets `ToolOutcomes` (v1.1) + `ArtifactHistory`; a `verifier` gets `ErrorPatterns` (v1.1) + last `VerifyReport`; default = parent recipes minus chat history.
- [ ] **SUB-06**: Cancellation: parent kill-switch cancels all child cancellation tokens; subagent partial state surfaces in the parent transcript as a `SubagentCancelled` summary with reason.

### Memory: Recipes & Compaction

Source: unified blueprint §7. REQ prefix `REC-` for new recipes (avoiding collision with existing `MEM-S*` surface reqs and validated `MEM-01..05` engine reqs — judgement call, ADR-0003 governs the schema migration tracked separately).

- [ ] **REC-01**: `helios-memory::recipes::EpisodicLog` — append-only log of every assistant turn, tool call, plan node, verifier report; auto-written from the event bus; RRF hybrid (BM25 + vector) recall; bounds: 1M episodes per project before compaction nudge.
- [ ] **REC-02**: `helios-memory::recipes::ConversationDigest` — auto-built when a Conversation crosses 80 % context budget; replaces oldest 50 % turns inline; `/compact` forces; `/unpack` restores the most recent compaction via `ConversationDigest::provenance`.
- [ ] **REC-03**: `helios-memory::recipes::ArtifactHistory` — indexed view over artifact MVCC commits; rows `{ artifact_id, version_id, hlc, gitoxide_oid, description, diff_stats }`; auto-written on artifact create/update; powers "show me what we changed in the pricing page".
- [ ] **REC-04**: `helios-memory::recipes::ProjectKnowledge` — distilled project-scoped facts `{ project_id, fact, evidence_episodes, confidence, decay }`; consolidated by Lunaris pipeline on idle; user `/remember <fact>` triggers explicit write; loaded as system-prompt prefix and surfaced in Settings → Memory.
- [ ] **REC-05**: HeliosScratchpad recipe (already exists in `lunaris/crates/lunaris/src/recipes/helios_scratchpad.rs`) keyed by `ConversationId` (re-keying tracked under CONV-02), max 4 KB pinned in context, persisted both to `<project>/.helios/scratchpads/<conversation-id>.md` and Moon, written by agent (auto on Plan/Reflect outputs) and user (`/scratch <text>`); HLC-versioned with `source: User | Agent`.
- [ ] **REC-06**: Compaction policy — Conversation: trigger > 80 % budget; summarize oldest 50 % into ConversationDigest; pinned no-matter-what = scratchpad + last 5 turns + last `VerifyReport` + active artifact references.
- [ ] **REC-07**: Compaction policy — Long-running Act: trigger Act phase context > 60 %; rolling window dropping oldest non-pinned turns; pinned = scratchpad + current plan node + last `VerifyReport` + last 3 tool outputs.
- [ ] **REC-08**: Compaction policy — Subagent: fresh window on spawn; parent passes typed `SubagentBrief`; subagent receives only its scoped recipes + brief; subagent has its own scratchpad separate from parent.
- [ ] **REC-09**: Citation chips with jump-to-source (extends MEM-S04): inline chips render as `[scratchpad:line 23]`, `[ep:2026-04-21T13:42Z]`, `[artifact:pricing-v3#hunk-2]`; click switches the right pane to the source; Episode chips open a memory-inspector overlay with surrounding context + "jump to that session"; artifact chips open the version diff at that hunk.
- [ ] **REC-10**: Performance — hybrid RRF recall p99 ≤ 200 ms for session-scoped query over 10 k-episode corpus; consolidation freshness ≤ 60 s ingest-to-recall; scratchpad load on session resume ≤ 50 ms p95.

### Conversation Primitive (ADR-0003 migration)

Source: unified blueprint §7 + ADR-0003. Re-keys `ScratchpadPort`, `MemoryPort`, `Episode` from `SessionId` to `ConversationId`. REQ prefix `CONV-`. Touches `helios-core`, `helios-memory`, `studio/src-tauri`.

- [ ] **CONV-01**: Add `pub struct ConversationId(uuid::Uuid)` newtype to `helios-core::id` via the `id_type!` macro; serde + display + parse + roundtrip tests.
- [ ] **CONV-02**: Re-key `ScratchpadPort`: `fn scratchpad(&self, conversation_id: ConversationId) -> Arc<dyn ScratchpadPort>`; update `LunarisPort` impl; deprecate the `SessionId`-keyed signature with `#[deprecated]`; migration test `test_scratchpad_persists_across_sessions_in_conversation`.
- [ ] **CONV-03**: `Episode` and `MemoryPort` carry `conversation_id` in addition to `session_id`; `MemoryPort::recall` gains a `by_conversation` filter; `EpisodicLog` recipe rows include both ids.
- [ ] **CONV-04**: `SessionMeta` gains `conversation_id: ConversationId`; `Session::new(conversation_id, ...)` accepts it; default helper `Session::new_solo()` mints a fresh `ConversationId` for single-Session conversations; `Session::resume(conversation_id, session_id)` and `Session::fork(parent_session_id) -> (new_session, conversation_id)` defined.

### Office Files

Source: unified blueprint §9 renderer matrix. REQ prefix `OFF-`. Adds depth to existing ART-04.

- [ ] **OFF-01**: DOCX read + structured edit via `docx-rs`: parse to a typed tree (headings, paragraphs, lists, tables, runs); UI renders as preview HTML + structured form; edits round-trip back to OOXML; structural diff reports paragraph / list / table-cell deltas (not raw bytes).
- [ ] **OFF-02**: XLSX read via `calamine`, write via `umya-spreadsheet`: cell-level edit grid (react-data-grid); row / column diff; preserves formulas, named ranges, simple formatting; charts read-only in v1.0.
- [ ] **OFF-03**: PPTX read + structured edit via `pptx-rs` (or pandoc-bridge fallback): slide thumbnail strip + per-slide preview; edit slide title / body / bullets; slide-level diff.
- [ ] **OFF-04**: PDF read + extract via `pdfium-render` (or `pdf-extract` fallback): embedded viewer; text + image extraction surfaced for citation; **no PDF authoring in v1.0** (read-only is a deliberate simplification).
- [ ] **OFF-05**: Jupyter `.ipynb` artifact: cell-by-cell view with code + output; per-cell run via Pyodide Worker; cell-level diff between versions; supports markdown cells + code cells (no R / Julia kernels in v1).
- [ ] **OFF-06**: Mermaid renderer (frontend mermaid-js): inline SVG preview; source-code edit; source diff; export PNG / SVG.
- [ ] **OFF-07**: SVG artifact: direct embed renderer; raw-XML editor; tree diff over the XML.
- [ ] **OFF-08**: Office-file content size limits: DOCX 10 MB, XLSX 25 MB, PPTX 50 MB, PDF 100 MB (read-only), `.ipynb` 5 MB. Exceeding limit shows banner + "open externally" action.

### Provider Routing

Source: unified blueprint §8. REQ prefix `MDL-` continued (existing v1 prefix; engine validated PROV-01..05 stays distinct).

- [ ] **MDL-11**: `crates/helios-provider` adds `OpenAICompatModel` covering vLLM, LM Studio, llama.cpp, and any OpenAI-compatible base URL; capability discovery via `/v1/models`; configurable optional API key.
- [ ] **MDL-12**: `ModelRouter` composes `TwoTierModel<Planner, Executor>` (default Opus 4.7 + Haiku 4.5) with `PhaseOverrides { plan, act, verify, reflect }`; per-phase overrides settable in `<project>/.helios/settings.toml` and per-Session via the chat composer's model picker.
- [ ] **MDL-13**: Capability gate: a Model that does not advertise `tool_use` cannot be assigned to Act; engine refuses configuration at startup with a clear error; UI shows a red badge on the model picker for incompatible Act assignments.
- [ ] **MDL-14**: `fallback_chain: Vec<Arc<dyn Model>>` consulted on 429 / 5xx in declared order, respecting capability requirements; on exhaustion engine emits `ModelExhausted` event; UI shows a toast with retry-now / change-model / cancel.
- [ ] **MDL-15**: `ProviderRateLimiter` (token-bucket per provider) configured in `settings.toml` (tokens / min, requests / min); circuit breaker opens after 3 consecutive failures for 30 s; lock is `Arc<Mutex<...>>` with no `.await` while held (clippy enforced).
- [ ] **MDL-16**: `CostTracker` aggregates `ModelChunk::usage` per Session and per day; surfaces in chat header as `$X today · $Y this session`; `cost_warn_threshold` raises a non-blocking toast; `cost_hard_cap` cancels the active run with `CostExceeded`.

### Streaming & Events

Source: unified blueprint §6 + §16. REQ prefix `EVT-`.

- [ ] **EVT-01**: Engine publishes a single `EngineEvent` enum on a `tokio::sync::broadcast::Sender<EngineEvent>` channel (bounded 1024); every tool call, model token, plan-node creation, hook firing, memory write, verifier signal, artifact snapshot is an event.
- [ ] **EVT-02**: Each `Session<S>` runs on its own dedicated `tokio::task` with its own event channel; subagents are spawned as child sessions on their own tasks; no global mutable engine state.
- [ ] **EVT-03**: Tauri backend projects `EngineEvent` → `StudioEvent` (filtered + UI-shaped) and streams to the frontend via `Channel<StudioEvent>` (claude-code wire taxonomy mirrored in SHL-03).
- [ ] **EVT-04**: Backpressure: when the broadcast channel is full, only `TokenChunk` events may be dropped (overflow counter exposed); `PhaseStart`, `PhaseComplete`, `ToolDispatch`, `ToolResult`, `ArtifactCreated`, `ArtifactUpdated`, `Recalled`, `ApprovalRequest`, `Error` are never dropped.
- [ ] **EVT-05**: Streaming smoothness target: ≥ 40 fps chunk-to-UI; chunks below one frame coalesce in the 24 ms batch already used in CHAT-06.
- [ ] **EVT-06**: Smart-prompt assembly: each Plan / Act / Reflect call composes its prompt from `[HELIOS.md, scratchpad, scoped recipes, conversation digest, last N turns]` according to the active compaction policy (REC-06..08); composition is itself an `EngineEvent::PromptComposed { sources, sizes }` for audit.

---

## Future Requirements (v1.1+)

- [ ] **SHL-WEB**: Next.js 15+ web app at helios.app with Partial Prerendering + edge streaming
- [ ] **AUTH-01..06**: Sign in (Google/Microsoft/Apple/email), account management, GDPR deletion
- [ ] **BIL-01..06**: Free/Pro tiers, Stripe checkout, usage dashboard
- [ ] **ART-11**: Rendered-diff toggle (visual crossfade between old/new renderings)
- [ ] **ART-14**: Share read-only artifact URL with expiring signed token
- [ ] **ART-16**: Artifact gallery on home — Netflix-row for recent + grid for all
- [ ] **CHAT-11**: Per-message model selector dropdown
- [ ] **CHAT-13**: Message footer — copy, regenerate, branch, fork-from-here
- [ ] **CHAT-16**: Reasoning tokens in collapsed "Thought for Xs" block
- [ ] **AGT-03**: Plan approval options (already subsumed by AGT-02 in v1)
- [ ] **AGT-09**: Agents inbox in sidebar — running/awaiting-you/done
- [ ] **AGT-15**: Chronological ↔ Grouped toggle at top of agent run
- [ ] **AGT-17**: Queue input for next turn (Tab during streaming); inject instruction (Enter)
- [ ] **AGT-18**: Native OS notification on agent completion with actionable buttons
- [ ] **MCP-06**: `helios-session` server verbs — list, get, fork
- [ ] **MCP-07**: `helios-memory` server verbs — search, timeline
- [ ] **MEM-S10**: Dedicated Time Travel panel behind `⌘K → Time travel`
- [ ] **MEM-S11**: Resurfacing row on home — "A week ago you were working on X · Continue?"
- [ ] **MEM-S12**: Hard delete of memory entry triggers CRITICAL approval
- [ ] **SET-05**: Font size slider (normal/cozy/comfortable)
- [ ] **SET-10**: String externalization for localization
- [ ] **SHL-06**: Global shortcut `⌘Shift+Space` for quick-capture HUD
- [ ] **SHL-08**: File associations for `.helios` files and `helios://` deep links
- [ ] **SKILL-01..18**: 18 built-in artifact-generation skills
- [ ] **MENTION-01..06**: 6 built-in `@agent-name` mentions
- [ ] **GHOST-01**: Ghost text in composer (500ms debounced, Haiku/Flash)

### v1.1 — Background Runtime & Sync

Source: unified blueprint §17. Sidecar daemon, schedules, Telegram, remaining 6 memory recipes, cloud sync via Git remote. All BYOK / local-first; no Helios-hosted backend.

- [ ] **DAEMON-01**: New crate `crates/helios-daemon/` — long-running Rust binary separate from Studio UI; auto-launch on user login (macOS LaunchAgent, Linux systemd user unit, Windows Task Scheduler entry); survives Studio close.
- [ ] **DAEMON-02**: Local IPC between Studio and daemon over Unix socket (macOS / Linux) and named pipe (Windows); shared protocol definition lives in `helios-core`; Studio can attach / detach without restarting the daemon.
- [ ] **DAEMON-03**: Daemon owns its own engine instance, ProviderRouter, and ToolRegistry; reads the same `<project>/.helios/` files as Studio; respects the same settings cascade.
- [ ] **SCHED-01**: User can create scheduled tasks from chat: `/schedule "summarize the inbox" every weekday at 09:00 in project ~/work/inbox-bot`; cron + once-at-time forms supported.
- [ ] **SCHED-02**: Scheduled tasks run inside the daemon under the Schedule compaction policy (REC-08-equivalent for v1.1: load only task spec + relevant recipes + read-only scratchpad of the owner Conversation); no chat history loaded.
- [ ] **SCHED-03**: Schedule UI panel in Studio lists upcoming runs, last-run status, manual-fire button, edit / delete; failures surface as `ScheduleFailed` event with retry / disable actions.
- [ ] **TG-01**: Telegram bridge — user pastes a Telegram bot token into Settings (stored in OS keychain); daemon polls Telegram updates and routes incoming messages to a configured Project / Conversation.
- [ ] **TG-02**: Outgoing: agent responses stream back to Telegram with truncation + "open in Studio" deep link for full context; artifacts are surfaced as Telegram document attachments with diff summaries.
- [ ] **TG-03**: Telegram chat-to-conversation mapping is per-user-configurable; default = one Telegram chat ↔ one Helios Conversation; user can pin / route specific commands.
- [ ] **REC-11**: SemanticFacts recipe — cross-project distilled facts ("Tin prefers TOML for project config") with explicit + inferred sources; user accept / reject gestures train confidence.
- [ ] **REC-12**: SkillMemory recipe — per-skill state (cached results, learned heuristics, last-used parameters) keyed by `skill_id`; TTL-based eviction.
- [ ] **REC-13**: ToolOutcomes recipe — index of every tool call and result, queryable by `tool_id` + path + outcome; auto-written from PostToolUse event.
- [ ] **REC-14**: ErrorPatterns recipe — recurring error signatures + fixes that worked; consolidated when same-error → same-fix happens ≥ 3×; loaded into Reflect when verifier fails with matching signature.
- [ ] **REC-15**: UserPreferences recipe — explicit + inferred preferences keyed by `user_id`; loaded at session start.
- [ ] **REC-16**: CrossSessionRecall recipe — surfaced retrieval candidates from past sessions of any conversation in this project; computed on Plan-phase entry; powers auto-citation.
- [ ] **SYNC-01**: User can configure a Git remote (their GitHub / Gitea / self-hosted) on `<project>/.helios/`; sync uses gitoxide; pushes exclude `.local.toml` and `.cache/` (already gitignored locally).
- [ ] **SYNC-02**: Sync UI shows last-pushed timestamp, divergence count, manual push / pull buttons; conflicts surface a structured resolver per file (settings.toml is JSON-mergeable, sessions are pick-one).
- [ ] **SYNC-03**: Per-machine identity — `.local.toml` carries a stable machine-id used to disambiguate per-machine settings during cross-machine recall.
- [ ] **SHL-WEB**: Next.js 15+ web shell at `helios.app` — read-only viewer for projects synced to a Git remote; Partial Prerendering + edge streaming.

### v1.2 — Computer Use

Source: unified blueprint §18. Full screen capture + input synthesis automation; macOS first.

- [ ] **CU-01**: New crate `crates/helios-computer-use/` — screen capture (macOS CoreGraphics first), input synthesis (mouse, keyboard, app focus); Tauri permissions wired.
- [ ] **CU-02**: Capture-zone restrictions — user picks rectangular regions or specific apps the agent is allowed to see; out-of-zone pixels are masked before reaching the model.
- [ ] **CU-03**: Hardware-bound kill switch — global hotkey (default `⌘⇧Esc`) cancels all active computer-use actions and locks new actions until user re-arms.
- [ ] **CU-04**: Per-app permission cascade — every targeted app starts CRITICAL (blocking modal); user can promote to DEFAULT (inline approval) or AUTO per app for the session.
- [ ] **CU-05**: Action log — every input synthesis call recorded as Episode with screenshot before / after; reversible actions (text input, app focus) get an undo button in the transcript.
- [ ] **CU-06**: Cross-platform fast-follow — Windows (UI Automation API) and Linux (AT-SPI) drivers; macOS-only at v1.2 ship.

## Out of Scope (v1.0)

| Feature | Reason |
|---------|--------|
| Next.js web app shell | Desktop alpha ships first; web deferred to v1.1 |
| Auth & billing (Clerk, Stripe) | Desktop alpha is local-first BYOK; hosted inference requires backend |
| Real-time collaboration (Yjs) | Single-user per session; v2 |
| Mobile apps | Desktop-first; v2+ |
| Enterprise (SSO, SCIM, RBAC) | Different product motion; v2 |
| ~~Skills catalog & marketplace~~ | **Promoted to v1.0** (2026-04-28) per unified blueprint — see EXT-01..12 |
| Ghost text in composer | v1.1; scope without defining product |
| ~~Agent mentions~~ | **Promoted to v1.0** (2026-04-28) — see EXT-06 (named agents via `@<name>`) |
| Computer use | Deferred to v1.2 — see CU-01..06 (cross-platform polish + safety surface) |
| Video artifacts | Expensive, slow, not prosumer pattern |
| IDE extensions | Community post-v1; MCP covers IDE integration |
| Artifact share URLs | v1.1; requires backend |
| Plugin SDK | MCP is interop; plugin SDK is v2 |
| Python SDK (helios-sdk-py) | Deferred from v0.1.0-alpha to v0.2.0 |
| TypeScript SDK | Deferred to v0.2.0 |

## Traceability

| Requirement | Phase | Status |
|-------------|-------|--------|
| ENG-02 | Phase 1: Engine Completion | Pending |
| ENG-05 | Phase 1: Engine Completion | Pending |
| ENG-08 | Phase 1: Engine Completion | Complete |
| SHL-01 | Phase 2: Tauri Foundation & Shell | Complete |
| SHL-02 | Phase 2: Tauri Foundation & Shell | Complete |
| SHL-03 | Phase 2: Tauri Foundation & Shell | Complete |
| SHL-04 | Phase 2: Tauri Foundation & Shell | Complete |
| SHL-05 | Phase 2: Tauri Foundation & Shell | Pending |
| CHAT-01 | Phase 3: Chat Composer & Streaming | Complete |
| CHAT-02 | Phase 3: Chat Composer & Streaming | Pending |
| CHAT-03 | Phase 3: Chat Composer & Streaming | Pending |
| CHAT-04 | Phase 3: Chat Composer & Streaming | Pending |
| CHAT-05 | Phase 3: Chat Composer & Streaming | Pending |
| CHAT-06 | Phase 3: Chat Composer & Streaming | Complete |
| CHAT-07 | Phase 3: Chat Composer & Streaming | Complete |
| CHAT-12 | Phase 3: Chat Composer & Streaming | Complete |
| SESS-01 | Phase 4: Session Management & Conversation | Pending |
| SESS-02 | Phase 4: Session Management & Conversation | Pending |
| SESS-03 | Phase 4: Session Management & Conversation | Pending |
| SESS-04 | Phase 4: Session Management & Conversation | Pending |
| CHAT-08 | Phase 4: Session Management & Conversation | Pending |
| CHAT-09 | Phase 4: Session Management & Conversation | Pending |
| CHAT-10 | Phase 4: Session Management & Conversation | Pending |
| CHAT-14 | Phase 4: Session Management & Conversation | Pending |
| CHAT-15 | Phase 4: Session Management & Conversation | Pending |
| CHAT-17 | Phase 4: Session Management & Conversation | Pending |
| MDL-01 | Phase 5: Model Providers (BYOK) | Pending |
| MDL-02 | Phase 5: Model Providers (BYOK) | Pending |
| MDL-04 | Phase 5: Model Providers (BYOK) | Pending |
| MDL-05 | Phase 5: Model Providers (BYOK) | Pending |
| MDL-06 | Phase 5: Model Providers (BYOK) | Pending |
| MDL-08 | Phase 5: Model Providers (BYOK) | Pending |
| MDL-09 | Phase 5: Model Providers (BYOK) | Pending |
| MDL-10 | Phase 5: Model Providers (BYOK) | Pending |
| ATOOL-01 | Phase 6: Artifact Tools | Pending |
| ATOOL-02 | Phase 6: Artifact Tools | Pending |
| ATOOL-03 | Phase 6: Artifact Tools | Pending |
| ATOOL-04 | Phase 6: Artifact Tools | Pending |
| ATOOL-05 | Phase 6: Artifact Tools | Pending |
| ART-01 | Phase 7: Artifact Pane & Renderers | Pending |
| ART-02 | Phase 7: Artifact Pane & Renderers | Pending |
| ART-03 | Phase 7: Artifact Pane & Renderers | Pending |
| ART-04 | Phase 7: Artifact Pane & Renderers | Pending |
| ART-05 | Phase 7: Artifact Pane & Renderers | Pending |
| ART-13 | Phase 7: Artifact Pane & Renderers | Pending |
| ART-17 | Phase 7: Artifact Pane & Renderers | Pending |
| ART-18 | Phase 7: Artifact Pane & Renderers | Pending |
| ART-19 | Phase 7: Artifact Pane & Renderers | Pending |
| ART-06 | Phase 8: Artifact Editing & Diff | Pending |
| ART-07 | Phase 8: Artifact Editing & Diff | Pending |
| ART-08 | Phase 8: Artifact Editing & Diff | Pending |
| ART-09 | Phase 8: Artifact Editing & Diff | Pending |
| ART-10 | Phase 8: Artifact Editing & Diff | Pending |
| ART-12 | Phase 8: Artifact Editing & Diff | Pending |
| ART-15 | Phase 8: Artifact Editing & Diff | Pending |
| MEM-S01 | Phase 9: Memory Surface | Pending |
| MEM-S02 | Phase 9: Memory Surface | Pending |
| MEM-S03 | Phase 9: Memory Surface | Pending |
| MEM-S04 | Phase 9: Memory Surface | Pending |
| MEM-S05 | Phase 9: Memory Surface | Pending |
| MEM-S06 | Phase 9: Memory Surface | Pending |
| MEM-S07 | Phase 9: Memory Surface | Pending |
| MEM-S08 | Phase 9: Memory Surface | Pending |
| MEM-S09 | Phase 9: Memory Surface | Pending |
| AGT-01 | Phase 10: Agent Surface | Pending |
| AGT-02 | Phase 10: Agent Surface | Pending |
| AGT-04 | Phase 10: Agent Surface | Pending |
| AGT-05 | Phase 10: Agent Surface | Pending |
| AGT-06 | Phase 10: Agent Surface | Pending |
| AGT-07 | Phase 10: Agent Surface | Pending |
| AGT-08 | Phase 10: Agent Surface | Pending |
| AGT-10 | Phase 10: Agent Surface | Pending |
| AGT-11 | Phase 10: Agent Surface | Pending |
| AGT-12 | Phase 10: Agent Surface | Pending |
| AGT-13 | Phase 10: Agent Surface | Pending |
| AGT-14 | Phase 10: Agent Surface | Pending |
| AGT-16 | Phase 10: Agent Surface | Pending |
| MCP-01 | Phase 11: MCP Integration | Pending |
| MCP-02 | Phase 11: MCP Integration | Pending |
| MCP-03 | Phase 11: MCP Integration | Pending |
| MCP-04 | Phase 11: MCP Integration | Pending |
| MCP-05 | Phase 11: MCP Integration | Pending |
| MCP-09 | Phase 11: MCP Integration | Pending |
| SET-01 | Phase 12: Settings & System | Pending |
| SET-02 | Phase 12: Settings & System | Pending |
| SET-03 | Phase 12: Settings & System | Pending |
| SET-04 | Phase 12: Settings & System | Pending |
| SET-06 | Phase 12: Settings & System | Pending |
| SET-07 | Phase 12: Settings & System | Pending |
| SHL-06 | Phase 12: Settings & System | Pending |
| SET-08 | Phase 13: Accessibility & Onboarding | Pending |
| SET-09 | Phase 13: Accessibility & Onboarding | Pending |
| SHL-07 | Phase 13: Accessibility & Onboarding | Pending |
| SESS-05 | Phase 13: Accessibility & Onboarding | Pending |
