# Helios

## What This Is

**Helios is the first agent harness where long-term memory is the loop, not an afterthought.** Built in Rust on top of Lunaris (bi-temporal memory) and Moon (Redis-compatible MVCC data substrate), Helios runs a four-phase Plan → Act → Verify → Reflect loop where every thought, tool call, test result, and decision is a durable, time-stamped, cross-session-recallable Episode.

**Helios Studio** is the product layer: a chat-first Tauri 2 desktop application that turns agent conversations into durable, editable, versioned artifacts — code, React components, HTML pages, SVG illustrations, Markdown documents, Mermaid diagrams, and Python notebooks — with the Helios engine embedded directly (no sidecar), a React 19 + Zustand + Vite frontend, and a warm-dark design system that signals "collaborator" not "tool."

The engine foundation (v0.1.0-alpha) shipped 11 Rust crates with the four-phase loop, `Session<S>` typestate, memory-first tools, microsandbox isolation, MCP client, benchmark harness, CLI, and ratatui TUI. v1.0 builds the Studio on top: Tauri IPC bridge, ChatView, multi-artifact pane with 9 renderers, real diff with per-hunk accept, inline editing, agent surface with progressive disclosure, project-scoped memory with inline citations, BYOK model providers, and in-process MCP servers. Three wedges where shipped tools underperform: **surgical artifact editing with real diff**, **inline auditable memory with jump-to-source**, and **phase-grouped agent progress that never feels runaway**.

## Core Value

**A memory-first Rust agent harness that treats retrieval, verification, and consolidation as loop primitives — realized as a chat-first desktop Studio where prosumers converse ideas into durable artifacts, backed by Lunaris bi-temporal storage (every artifact version is MVCC-stored and retrievable at any past timestamp), real diff and inline editing (the category gap no competitor has closed), and confident agent UX with progressive disclosure (Plan → Act → Verify → Reflect, checkpoints, cost transparency, always-visible kill switch).**

If everything else fails, this must work: (1) the Plan → Act → Verify → Reflect loop runs end-to-end with real Verifier feeding Reflect, every episode persisted to Lunaris; (2) a user types a message in the chat composer, the agent generates an artifact that appears in the right-side artifact pane, the user iterates through conversation, the agent updates the artifact creating a new MVCC version, and the user can diff any two versions with per-hunk accept/reject — all with cross-session memory that surfaces past artifacts when relevant.

## Current Milestone: v1.0 Helios Studio

**Goal:** Ship the Helios Studio desktop alpha — a Tauri 2 application with chat-first interface, multi-artifact generation with 9 renderers, real diff, inline editing, project-scoped auditable memory, agent surface with progressive disclosure, BYOK model providers, and MCP integration.

**Target features:**
- Tauri 2 desktop shell with Helios engine embedded as library (no sidecar — see ADR-0001)
- Codex-style workspace primitive: project = folder on disk; `.helios/` lives inside the project root with sessions, scratchpads, memory pointers, skills, commands, agents, hooks, plugins, output-styles, artifacts, mcp config; project memory file `HELIOS.md` (claude-code parity)
- Chat-first interface (ChatView, composer, slash commands, @mentions, streaming, model selection)
- Multi-artifact surface (tab strip, drag gutter, 9 renderers, Preview/Code, version timeline)
- Real diff & inline editing (side-by-side diff, per-hunk accept, element picker, surgical regeneration)
- gitoxide-native artifact MVCC at `.helios/artifacts/.git/`, distinct from the user's project repo (see ADR-0002); `VersionRef` is a gitoxide commit oid
- Office files (read/edit): DOCX (docx-rs structured edit), XLSX (calamine + umya-spreadsheet), PPTX (pptx-rs/pandoc-bridge), PDF (pdfium read+extract), Jupyter `.ipynb` with Pyodide cell execution, plus Mermaid + SVG (already in scope)
- Code intelligence: tree-sitter facade for top 10 languages (Rust, TypeScript/JavaScript, Python, Go, Java, C/C++, Ruby, Swift, Kotlin) + Markdown text-tree; symbol outline, in-file go-to-def, semantic chunking for retrieval, AST-aware diff
- Memory: 5 of 11 recipes shipped in v1.0 (HeliosScratchpad, EpisodicLog, ConversationDigest, ArtifactHistory, ProjectKnowledge); 4 task-type compaction policies (Conversation / Schedule / Subagent / Long-running Act) with `/compact` and `/unpack`; citation chips with jump-to-source
- Conversation as supra-Session primitive: new `ConversationId` newtype, `ScratchpadPort` re-keyed off `SessionId`, `Episode`/`SessionMeta` carry conversation_id (see ADR-0003)
- Memory surface (project-scoped, citation chips, toast-with-undo, cross-session recall, incognito)
- Agent surface (plan mode, 4-option approval, todo panel, subagent pills, checkpoints, rewind, permissions, kill switch, cost ticker)
- Subagent runtime: typed `SubagentBrief` in / `SubagentSummary` out, hybrid invocation (planner-auto + user `@<name>` / `/agent <name>`), scoped memory recipes, per-session concurrency cap
- Full Claude Code extensibility surface: project + user-level **skills** (markdown SKILL.md, model-invoked), **slash commands**, named **agents**, **hooks** (PreToolUse / PostToolUse / UserPromptSubmit / SessionStart / Stop, command-handler only — Wasm deferred), **plugins** (bundled skills+commands+agents+hooks), **output styles**, community **marketplace** registry hooks
- BYOK model providers (Anthropic, OpenAI, Gemini, Ollama, vLLM / OpenAI-compat for LM Studio / llama.cpp / any OpenAI-compatible base URL, OS keychain via tauri-plugin-keychain)
- Provider routing: TwoTierModel default + per-phase overrides (Plan / Act / Verify / Reflect) + `fallback_chain` on 429/5xx + per-provider `ProviderRateLimiter` (token-bucket) + circuit breaker (3-fail / 30s open) + `CostTracker` with `cost_warn_threshold` and `cost_hard_cap`
- Streaming & events: engine event bus is single source of truth; agent-per-thread (each `Session<S>` on its own tokio task with its own event channel); `Channel<StudioEvent>` projection to UI; bounded broadcast (1024 events) with `TokenChunk`-only drop on overflow; ≥40 fps chunk-to-UI
- Settings cascade: `~/.helios/settings.json` (user, JSON) → `<project>/.helios/settings.toml` (project, TOML, git-tracked) → `<project>/.helios/.local.toml` (machine-local, gitignored) → in-Session overrides
- MCP integration (external client stdio+HTTP+OAuth, 3 in-process servers: artifact, session, memory)
- Settings & polish (Cmd+K palette, shortcuts, warm dark + light themes, design system)

## Next Milestones (preview)

The unified blueprint at `.planning/Helios_blueprint_v1.0_unified.md` defines a v1.0 → v1.1 → v1.2 ladder. v1.0 ships the in-Studio loop end-to-end; the next two milestones extend off-Studio reach.

### v1.1 — Background Runtime & Sync

**Goal:** Helios keeps working when Studio is closed, syncs across machines, and surfaces deeper memory.

**Target features:**
- Local Tauri **sidecar daemon** (`helios-daemon`) — long-running Rust binary separate from the UI process; communicates over local IPC (Unix socket / named pipe); auto-launches on user login; survives Studio close
- **Scheduled tasks** triggered from chat (`/schedule run X every weekday at 09:00`); run inside daemon with task-type compaction policy (no chat history, only task spec + relevant recipes)
- **Telegram bridge** — BYO Telegram bot token in keychain; user can converse with their daemon over Telegram (chat in / artifacts + summaries out); polling worker inside daemon
- Remaining 6 of 11 memory recipes: SemanticFacts, SkillMemory, ToolOutcomes, ErrorPatterns, UserPreferences, CrossSessionRecall
- **Cloud sync** = optional user-configured Git remote on `<project>/.helios/` (excluding `.local.toml` and `.cache/`); no Helios-hosted backend
- Web app shell (Next.js 15+) deferred from v1.0 — read-only viewer for projects synced to a Git remote

### v1.2 — Computer Use

**Goal:** The agent can drive the user's machine for end-to-end automations.

**Target features:**
- Full **screen capture + input synthesis** automation (mouse, keyboard, app focus); macOS first, Windows + Linux fast-follow
- Dedicated **safety surface**: capture-zone restrictions, kill switch with hardware-bind, per-app permission cascade (CRITICAL by default), action log with undo where reversible
- Cross-platform polish (Tauri permissions, accessibility APIs, OS-specific input drivers)

## Requirements

### Validated (from v0.1.0-alpha engine)

Engine crates shipped and tested — the Studio builds on top:

- [x] **CORE-01..04**: helios-core domain types, Session<S> typestate, trait contracts
- [x] **MEM-01..05**: helios-memory LunarisPort + InMemoryPort dev fallback
- [x] **PROV-01..05**: helios-provider Model trait + Anthropic + OpenAI + TwoTierModel
- [x] **TOOL-01..06**: helios-tools memory-first builtins + Verifier trait
- [x] **ENG-01,03,04,06,07**: helios-engine core loop, watchdog, dispatch, subagents, policy, hooks
- [x] **SAND-01..05**: helios-sandbox microsandbox + HostExecSandbox + SandboxFactory
- [x] **MCP-W2**: helios-mcp stdio client + ToolRegistry + CLI management

### Active (v1.0 Studio)

Authoritative per-requirement list lives in `.planning/REQUIREMENTS.md`.

*(Requirements will be defined in the next workflow step after Claude Code research.)*

### Out of Scope (v1.0)

| Feature | Reason |
|---------|--------|
| Next.js web app shell | Desktop alpha ships first; web deferred to v1.1 to reduce surface area |
| Auth & billing (Clerk, Stripe) | Desktop alpha is local-first BYOK; hosted inference requires backend infra deferred to v1.1 |
| Real-time collaboration (Yjs CRDT) | Single-user per session in v1; collaboration is v2 (8+ weeks scope) |
| Mobile apps (iOS/Android) | Desktop-first; responsive web covers mobile access in v1.1 |
| Enterprise features (SSO, SCIM, RBAC, audit) | Different product motion; v2 |
| Skills catalog & marketplace | v1.1; core artifact flow must stabilize first |
| Office-file artifacts (DOCX / XLSX / PPTX / PDF / .ipynb) | **Demoted to v1.1 on 2026-04-29** — 5 multi-day Rust-lib integrations (~15 engineer-days). Alpha + beta ship 4 renderers (Markdown / code / Mermaid / SVG); office is breadth, not the wedge. |
| Tree-sitter code intelligence (10 langs + Markdown text-tree, AST-aware diff) | **Demoted to v1.1 on 2026-04-29** — 10 parsers + AST diff + semantic chunking are fidelity upgrades; alpha + beta ship line-based diff. |
| Ghost text in composer | v1.1; adds scope without defining the product |
| Agent mentions (@component-builder, etc.) | v1.1; requires skills engine |
| Community skill registry | v2 |
| Computer use (screen capture + input synthesis) | v1.1+; cross-platform polish risk |
| Video artifact generation | Expensive, slow, not a prosumer pattern |
| IDE extensions | Community post-v1; MCP server covers IDE integration |
| Artifact share URLs | v1.1; requires backend |
| Plugin SDK | MCP is the interop story; dedicated plugin SDK is v2 |

## Context

**Helios engine crates** (this repo, validated in v0.1.0-alpha):
- `crates/helios-core` — domain types, Session<S> typestate, trait contracts (pure, no I/O)
- `crates/helios-memory` — LunarisPort + InMemoryPort dev fallback
- `crates/helios-provider` — Anthropic + OpenAI + MockModel + TwoTierModel + ProviderRegistry
- `crates/helios-tools` — Read/Write/Edit/Grep/Bash + ToolRegistry + TestRunnerVerifier
- `crates/helios-engine` — Plan → Act → Verify → Reflect loop + watchdog + dispatch + policy + hooks
- `crates/helios-sandbox` — MicrosandboxSandbox + HostExecSandbox + SandboxFactory
- `crates/helios-mcp` — MCP stdio client + ToolRegistry integration
- `crates/helios-eval` — Benchmark harness (SWE-Pro, τ-Bench, GAIA, Terminal-Bench 2.0)
- `crates/helios-cli` — Headless CLI binary
- `crates/helios-tui` — ratatui interactive TUI
- `xtask` — Layer-check, build tasks

**New Studio crates** (to be added in v1.0):
- `studio/src-tauri/` — Tauri 2 backend: AppState, IPC commands, service layer, event bridge
- `studio/src-ui/` — React 19 + Zustand + Vite frontend: ChatView, ArtifactPane, MemoryPanel, etc.
- `crates/helios-tools-artifact/` — Artifact CRUD tools (ArtifactCreate, ArtifactUpdate, ArtifactGet, etc.)
- `crates/helios-artifact-mcp/` — In-process MCP server for artifacts

**Reference codebases** (sibling checkouts, read-only):
- `/Users/tindang/workspaces/tind-repo/moon` — Redis-compatible MVCC data substrate
- `/Users/tindang/workspaces/tind-repo/lunaris` — Bi-temporal memory layer
- `/Users/tindang/workspaces/tind-repo/claude-code` — Reference TypeScript harness (session lifecycle, tool dispatch, MCP hub, memory patterns — adapted with Helios DNA)

**Design documents** (in `.planning/`):
- `Helios_blueprint_v1.0.md` — Studio technical architecture (Tauri 2, workspace layout, IPC, artifact system)
- `Helios_design_v1.0.md` — Design brief (competitive analysis, design system, artifact/agent/memory UX)
- `Helios_PRD_v1.0.md` — Product requirements (150+ requirements across 10 categories, personas, flows, metrics)

**PilotSpace UX inheritance** (pattern reuse, not fork):
- ChatView event taxonomy (14 SSE types + 3 artifact events)
- Approval overlay (3-tier HITL: AUTO/DEFAULT/CRITICAL)
- Slash commands registry, @agent mentions
- Task decomposition panel, session resume/fork

## Constraints

### Engine constraints (inherited from v0.1.0-alpha)
- **Rust 1.94 MSRV**, edition 2024, Tokio async runtime
- **Lunaris first-class**: LunarisPort is default MemoryPort
- **Four-phase loop**: Plan → Act → Verify → Reflect (opinionated, mandatory Verifier)
- **Two-tier default**: TwoTierModel<Planner, Executor>
- Every trait `Send + Sync + 'static`, `#[async_trait]`
- No `.unwrap()` in library code, `#![forbid(unsafe_code)]` default

### Studio constraints (new for v1.0)
- **Tauri 2** for desktop shell — Channel<T> streaming IPC, capability-based permissions, separate WebView for artifact sandbox
- **React 19 + Zustand + Vite** frontend — no Next.js (no SSR needed in Tauri)
- **shadcn/ui + Tailwind v4** — OKLCH token architecture via @theme directive
- **Design system**: Geist Sans (UI) + Geist Mono (code) + Fraunces (editorial moments); warm-dark default (#0F0E0D bg, #E8833A accent); 4px grid
- **Specta v2** for TypeScript binding generation from Rust types
- **Monaco** for code artifacts, **TipTap** for Markdown, **Pyodide** for Python execution, **mermaid-js** for diagrams
- **OS keychain** for BYOK key storage (tauri-plugin-keychain)
- **Performance**: time-to-first-token p50 ≤ 800ms, artifact pane open p50 ≤ 150ms, streaming ≥ 40fps, desktop binary ≤ 100MB, cold start p50 ≤ 1.5s
- **Accessibility**: WCAG 2.1 AA, keyboard navigation complete, screen reader labels, reduced-motion respect
- **Binary size**: ≤ 100MB including Helios engine + Lunaris + embedded webview

## Key Decisions

| Decision | Rationale | Outcome |
|----------|-----------|---------|
| **Pivot: memory-first loop, not Claude Code clone** (2026-04-21) | Lunaris + Moon ship more memory/retrieval capability than any competing harness. | ✓ Locked |
| **Claude Code is a reference, not a DNA contract** | Inherit correctness invariants; design our own wire/hooks/settings. | ✓ Locked |
| **Four-phase explicit loop** | Plan → Act → Verify → Reflect — opinionated, top SEAL pattern. | ✓ Locked |
| **Two-tier model orchestration default** | TwoTierModel<Planner, Executor> ships as opt-out default. | ✓ Locked |
| **Helios Studio as same-repo extension** (2026-04-25) | studio/ directory in helios repo, src-tauri/ as Cargo workspace member, src-ui/ as pnpm workspace. Solo-dev friendly, atomic engine+studio changes. | ✓ Locked |
| **Desktop-first, web deferred** (2026-04-25) | Ship Tauri desktop alpha first; Next.js web shell in v1.1. Reduces surface area for solo developer. | ✓ Locked |
| **Chat-first, artifact-equal** | Chat composer is primary surface; artifact pane is equal-weight right side. Memory is inline contextual. | ✓ Locked |
| **Warm-dark design system** | Diverges from cool-monochrome cluster (Linear/Vercel/Cursor); signals "warm collaborator." Burnt-amber #E8833A accent. | ✓ Locked |
| **PilotSpace UX patterns, not backend** | Port ChatView, approval overlay, skills, slash commands (user-facing patterns). Reject Python backend (Helios supersedes). | ✓ Locked |
| **Helios engine embedded, not sidecar** | Direct Rust library import in Tauri backend. No JSON IPC boundary on tool calls. One binary. | ✓ Locked |
| **ADR-0001: Embedded engine, no sidecar in v1.0** (2026-04-28) | Tauri backend imports Helios crates as path deps; only IPC is the UI ↔ backend `Channel<StudioEvent>` projection. Sidecar daemon arrives in v1.1 for schedules/Telegram/computer-use, not for the in-Studio loop. See `.planning/adr/0001-embedded-engine-no-sidecar.md`. | ✓ Locked |
| **ADR-0002: gitoxide-native artifact MVCC** (2026-04-28) | Every artifact is versioned in a dedicated gitoxide repo at `<project>/.helios/artifacts/.git/`, distinct from the user's project repo. `VersionRef` is a gitoxide commit oid. Pure-Rust, no shell-out to `git` CLI, user history stays clean. See `.planning/adr/0002-gitoxide-artifact-mvcc.md`. | ✓ Locked |
| **ADR-0003: Conversation as supra-Session primitive** (2026-04-28) | New `ConversationId` newtype; `ScratchpadPort` re-keyed off `SessionId`; `Episode` and `SessionMeta` carry `conversation_id`; resuming chat days later in a fresh Session loads the same Scratchpad. v1.0 migration of `helios-core` traits + `LunarisPort`. See `.planning/adr/0003-conversation-supra-session.md`. | ✓ Locked |
| **ADR-0003a: ConversationId migration — bridge in alpha, clean cutover in beta** (2026-04-29) | Phase 17a (alpha) ships ConversationId via `#[deprecated]` bridges over the 51-file caller surface; Phase 17b (beta) drops bridges in atomic per-crate cutover. Resolves ADR-0003 §"Breaking changes" vs alpha ship-date conflict. See `.planning/adr/0003a-conversation-id-bridge-strategy.md`. | ✓ Locked |
| **v1.0 re-ladder: alpha / beta / v1.1** (2026-04-29) | The 2026-04-28 unified-blueprint expansion doubled v1.0 scope (13 → 18 phases) without changing the ship gate. Re-ladder splits Phase 14 → 14a (alpha) + 14b (beta), Phase 17 → 17a (alpha) + 17b (beta); demotes Phase 15 (tree-sitter) and Phase 18 (office files) to v1.1. Alpha target 2026-05-27 (base) / 2026-05-20 (aggressive). gix v0.83 spike confirmed minimal `helios-vcs` viable in alpha — ADR-0002 unchanged. See `.planning/reports/MILESTONE_SUMMARY-v1.0.md`. | ✓ Locked |
| **UI-SPEC.md is binding for every UI-touching plan** (2026-04-29) | Every phase plan with `**UI hint**: yes` MUST add a `**UI-SPEC**:` line listing the bound CL-X / WF-XX / §-numbers from `.planning/UI-SPEC.md`. Visual deviations require a §8 Reconciliation entry. PRs with hardcoded hex literals or non-canonical token names are rejected by code review. Enforcement is code-review-only initially; xtask hex-lint deferred to v1.0-beta polish. See `.planning/conventions/UI-SPEC-enforcement.md`. | ✓ Locked |

## Evolution

This document evolves at phase transitions and milestone boundaries.

**After each phase transition** (via `/gsd-transition`):
1. Requirements invalidated? → Move to Out of Scope with reason
2. Requirements validated? → Move to Validated with phase reference
3. New requirements emerged? → Add to Active
4. Decisions to log? → Add to Key Decisions
5. "What This Is" still accurate? → Update if drifted

**After each milestone** (via `/gsd-complete-milestone`):
1. Full review of all sections
2. Core Value check — still the right priority?
3. Audit Out of Scope — reasons still valid?
4. Update Context with current state

---
*Last updated: 2026-04-29 — v1.0 scope expanded with unified blueprint (CC parity: skills/commands/agents/subagents/hooks/plugins/output-styles/marketplace; gitoxide artifact MVCC; tree-sitter code intel for 10 langs + Markdown text-tree; office files DOCX/XLSX/PPTX/PDF/.ipynb; ConversationId primitive; 5 of 11 memory recipes; 4 task-type compaction; provider routing with per-phase override + fallback + rate limiter + cost tracker). v1.1 (sidecar daemon + schedules + Telegram + remaining 6 recipes + cloud sync) and v1.2 (computer use) horizon added under Next Milestones. ADRs 0001–0003 logged. Phases 1–9 shipped; Phase 10 in progress; phases 14–18 appended for new scope.*
