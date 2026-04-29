# Helios Studio v1.0 — Unified Blueprint

## 0. Document Status

| Field | Value |
|-------|-------|
| Document | `Helios_blueprint_v1.0_unified.md` |
| Version | 1.0.0-unified |
| Last updated | 2026-04-28 |
| Author | Tin Dang (project lead) |
| Status | DRAFT — pending Codex review |
| Supersedes | `Helios_blueprint_v1.0.md`, `Helios_design_v1.0.md`, `Helios_PRD_v1.0.md` (treat those as historical detail; this document is canonical for v1.0 scope, architecture, and roadmap) |
| Companions | `PROJECT.md` (thesis + scope envelope), `REQUIREMENTS.md` (per-requirement IDs), `ROADMAP.md` (phase execution), `architect/REFERENCES.md` (primary-source map for Lunaris, Moon, Claude Code, CubeSandbox) |
| Decision input | 12 locked decisions from 3 rounds of project-lead interview (2026-04-28) — see §21 decision-log delta |

This blueprint redraws v1.0 as a re-laddered milestone (v1.0 / v1.1 / v1.2) absorbing 16 product expectations that the previous v1.0 trio either deferred or under-specified. Where the trio conflicts with this document, this document wins.

---

## Table of Contents

- [0. Document Status](#0-document-status)
- [1. Executive Summary](#1-executive-summary)
- [2. Product Pillars (the 16 expectations mapped)](#2-product-pillars-the-16-expectations-mapped)
- [3. Roadmap Ladder (v1.0 / v1.1 / v1.2)](#3-roadmap-ladder-v10--v11--v12)
- [4. Workspace Model (Codex-style)](#4-workspace-model-codex-style)
- [5. The Loop (Plan → Act → Verify → Reflect)](#5-the-loop-plan--act--verify--reflect)
- [6. Architecture (crates, deps, embed, event bus, agent-per-thread)](#6-architecture-crates-deps-embed-event-bus-agent-per-thread)
- [7. Memory System (Lunaris + Moon, 11 recipes, scratchpad, compaction)](#7-memory-system-lunaris--moon-11-recipes-scratchpad-compaction)
- [8. Provider & Model Layer](#8-provider--model-layer)
- [9. Artifact System (renderers, MVCC, diff, office files matrix)](#9-artifact-system-renderers-mvcc-diff-office-files-matrix)
- [10. Code Intelligence (tree-sitter, top 10 languages)](#10-code-intelligence-tree-sitter-top-10-languages)
- [11. Extensibility Surface (skills / commands / agents / subagents / hooks / plugins / output styles)](#11-extensibility-surface-skills--commands--agents--subagents--hooks--plugins--output-styles)
- [12. Subagent Runtime](#12-subagent-runtime)
- [13. MCP Integration](#13-mcp-integration)
- [14. Settings & Persistence](#14-settings--persistence)
- [15. UI Architecture](#15-ui-architecture)
- [16. Streaming & Event Model](#16-streaming--event-model)
- [17. Background Runtime (v1.1 preview)](#17-background-runtime-v11-preview)
- [18. Computer Use (v1.2 preview)](#18-computer-use-v12-preview)
- [19. Reconciliation (drift vs existing trio)](#19-reconciliation-drift-vs-existing-trio)
- [20. Open Questions](#20-open-questions)
- [21. Appendix](#21-appendix)

---

## 1. Executive Summary

**Helios is the first agent harness where long-term memory is the loop, not an afterthought.** v1.0 ships **Helios Studio** — a Tauri 2 desktop application that turns chat conversations into durable, versioned, project-scoped artifacts on top of the Helios engine (Plan → Act → Verify → Reflect), Lunaris bi-temporal memory, and Moon MVCC storage. v1.0 absorbs the full extensibility surface of modern AI harnesses (skills, slash commands, named agents, subagents, hooks, plugins, output styles, marketplace), native git-backed artifact versioning via gitoxide, tree-sitter code intelligence across 10 languages plus a Markdown text-tree, and structured office-file editing (DOCX/XLSX/PPTX) — all anchored in a Codex-style workspace primitive (`project = folder on disk`, `.helios/` lives inside).

### Three category wedges (where Helios beats shipped tools)

1. **Surgical artifact editing with real diff.** Per-hunk accept/reject against gitoxide-backed MVCC versions. Inline element picker for surgical regeneration. No competitor has closed this gap (Claude artifacts is whole-file regen; Cursor is in-IDE only; Codex Desktop is line-level only).

2. **Inline auditable memory with jump-to-source.** Every retrieved fact is a citation chip the user can click to jump to the originating Episode in the source session. Eleven typed Lunaris recipes (4–5 ship in v1.0, rest in v1.1) — including a per-conversation `HeliosScratchpad` that persists AI notes across every session of that conversation. This is the signature feature.

3. **Phase-grouped agent progress that never feels runaway.** The four-phase loop is surfaced in the UI (Plan → Act → Verify → Reflect), each phase event-streamed; subagents render as collapsible pills; cost ticker, kill switch, and `/compact` are always-visible. Progressive disclosure — not first-class autonomy framing.

### Success criteria (v1.0 ship gate)

If everything else fails, this must work end-to-end on a clean macOS 13+ install:

1. User opens Helios Studio, picks/creates a project folder, configures one BYOK provider (Anthropic, OpenAI, Gemini, Ollama, vLLM, or any OpenAI-compatible base URL), and chats.
2. Agent generates a Markdown / code / DOCX / Mermaid / Pyodide-runnable artifact in the right pane; the artifact is committed to gitoxide-backed MVCC inside `.helios/artifacts/`.
3. User iterates via chat; agent updates the artifact via surgical edit; user diffs any two versions with per-hunk accept.
4. Cross-session recall: in a new session, user asks about prior work; the `CrossSessionRecall` recipe surfaces the past artifact with a citation chip; click jumps to source.
5. Plan → Act → Verify → Reflect runs end-to-end, every Episode persisted to Lunaris (Moon-backed), `Verifier` mandatory, `--skip-verify` not allowed in Studio mode.
6. Skills, slash commands, named agents, subagents, hooks, plugins, output styles all loadable from `~/.helios/` (user) and `<proj>/.helios/` (project) — same hierarchy as Claude Code.
7. Performance: time-to-first-token p50 ≤ 800 ms, artifact pane open p50 ≤ 150 ms, streaming ≥ 40 fps, cold start p50 ≤ 1.5 s, binary ≤ 100 MB.



---

## 2. Product Pillars (the 16 expectations mapped)

This section maps the 16 product expectations to concrete features and the locked decisions that govern them. Every row resolves to a section in this blueprint where the implementation is specified.

| # | Expectation | Resolved as | Locked decision | Detail § |
|---|-------------|-------------|------------------|----------|
| 1 | Project as workspace, persists files/settings | **Codex-style project = folder on disk.** App-open flow: pick existing folder OR auto-create new. `.helios/` written into project root with sessions, scratchpads, memory pointers, settings, skills, commands, agents, hooks, artifacts. | D2 | §4 |
| 2 | Configure LLM provider + model, then chat | **BYOK provider registry** with Anthropic, OpenAI, Gemini, Ollama, vLLM, OpenAI-compatible. OS keychain for keys. First-run wizard surfaces provider config before first chat. | D7 | §8 |
| 3 | Artifact CRUD + preview + diff | **9 renderers** (Markdown, code, DOCX, XLSX, PPTX, PDF read-only, Mermaid, SVG, Jupyter+Pyodide). gitoxide-backed MVCC. Per-hunk accept/reject diff. Inline element picker. | D8, D10 | §9 |
| 4 | MCP + builtin tools for office files + coding | **MCP external clients** (stdio, HTTP, OAuth) + **3 in-process MCP servers** (artifact, session, memory). Builtin tools: Read/Write/Edit/Grep/Bash + ArtifactCreate/Update/Get + DocxRead/Write, XlsxRead/Write, PptxRead/Write, PdfExtract, IpynbRun. | D4, D10 | §13, §11 |
| 5 | Full Claude Code feature parity | **All 7 surfaces in v1.0:** skills (project + user), slash commands, named agents, subagents (Task-style), hooks (PreToolUse / PostToolUse / UserPromptSubmit / SessionStart / SessionEnd / Stop / Notification — command handler only, Wasm deferred), plugins, output styles + community marketplace. | D4 | §11 |
| 6 | Modern AI-harness patterns; keep Plan→Act→Verify→Reflect core | **Loop is mandatory and central.** Each phase emits typed events; UI groups them. Modern patterns absorbed: typed event bus, agent-per-thread tokio task model, structured tool-use blocks, `:ping` keepalive, watchdog, typestate `Session<S>`. | (carry-over from engine) | §5, §6 |
| 7 | Schedule tasks + background worker + Telegram + computer use | **v1.1 sidecar daemon** (`helios-daemon`, separate Tauri sidecar process, survives Studio close). BYO Telegram bot tokens. **Computer use deferred to v1.2.** | D1, D3 | §17, §18 |
| 8 | IDE-style left sidebar (agent / file tree toggle) | **Single sidebar, toggle button** flips between Agent panel (sessions, agents, subagents, todos, phase progress) and Project panel (file tree + artifact tree). Cmd+\\ keyboard shortcut. | D12 | §15 |
| 9 | Subagent runtime | **Hybrid invocation:** planner can auto-delegate typed subagents (researcher, code-reviewer, verifier, doc-writer); user can `@mention` or `/agent <name>` to spawn explicitly. Each subagent = its own `Session<S>` on its own tokio task with isolated context. Concurrency cap per session (default 4) + global cap (default 8). | D9 | §12 |
| 10 | Lunaris+Moon memory + 11 recipes + scratchpad signature | **11 recipes designed.** v1.0 ships 5: HeliosScratchpad, EpisodicLog, ConversationDigest, ArtifactHistory, ProjectKnowledge. v1.1 adds 6: SemanticFacts, SkillMemory, ToolOutcomes, ErrorPatterns, UserPreferences, CrossSessionRecall. **Scratchpad** is per-conversation AI notes, persistent across all sessions of that conversation. | D5 | §7 |
| 11 | Conversations stored in Moon for fast retrieval | **Lunaris is the API surface; Moon is the storage.** All Episodes (assistant turns, tool calls, verifier reports, plan nodes, artifact snapshots) write through `lunaris-storage-moon`. Hybrid RRF recall p99 ≤ 200 ms. | (carry-over) | §7 |
| 12 | 2-level settings persistence (user + project) + cloud sync | **3-level cascade:** `~/.helios/settings.json` (user) → `<proj>/.helios/settings.toml` (project, git-tracked) → `<proj>/.helios/.local.toml` (machine-local, gitignored) → session overrides. Cloud sync = user-configured Git remote on `.helios/`. | D11 | §14 |
| 13 | Native git / file version control | **gitoxide native** for in-process commits/branches/diffs/log. Every artifact change auto-commits to a per-project `.helios/artifacts/.git/` working copy. Project root may be a separate user-owned git repo. | D8 | §9, §14 |
| 14 | Smooth streaming, smart prompt, runtime memory compaction per task type | **4 task-type compaction policies:** Conversation (full → summarize at 80%), Schedule (task-spec only), Subagent (typed brief, fresh window), Long-running Act (rolling window + scratchpad pin + verifier-results pin). User commands: `/compact`, `/unpack`. | D6 | §16, §7 |
| 15 | Event-based core, agent-per-thread | **Each `Session<S>` runs on its own tokio task** with its own `tokio::sync::broadcast` event channel. Engine event bus = single source of truth. UI subscribes via Tauri `Channel<StudioEvent>`. Persistent log → Moon. | D12 | §6, §16 |
| 16 | AST for top 10 programming languages + Markdown text-tree | **tree-sitter** (no LSP in v1). Languages: Rust, TypeScript/JavaScript, Python, Go, Java, C/C++, Ruby, Swift, Kotlin + Markdown text-tree. Features: symbol outline, in-file go-to-def, semantic chunking for retrieval, AST-aware diff. | D10 | §10 |



---

## 3. Roadmap Ladder (v1.0 / v1.1 / v1.2)

The previous v1.0 trio compressed too many features into a single milestone, then deferred a long tail (skills, computer use, scheduled tasks, cloud sync, Telegram, plugins, AST tooling) to "v1.1+" with no concrete shape. This unified blueprint redraws the ladder so each rung is shippable on its own and de-risks the next.

### v1.0 — Helios Studio Desktop Alpha (this blueprint's primary target)

**Theme:** the chat → artifact → memory loop, end-to-end, on a single machine.

| Pillar | v1.0 deliverable |
|--------|------------------|
| Engine | Plan→Act→Verify→Reflect end-to-end, real Verifier, two-tier model, watchdog, structured events. ENG-02/05/08 carried forward. |
| Shell | Tauri 2 desktop, embedded engine (no sidecar), system tray, auto-updater, macOS 13+ + Linux x86_64/arm64. |
| Workspace | Codex-style: pick/create folder, `.helios/` written into it, sessions live inside project. |
| Chat | Composer (slash commands, `@` mentions, file/image attach), 14 SSE event types + 3 artifact events, model selection, streaming ≥ 40 fps. |
| Artifacts | 9 renderers (Markdown, code, DOCX, XLSX, PPTX, PDF read, Mermaid, SVG, Jupyter+Pyodide). gitoxide MVCC. Per-hunk diff. Inline element picker. Surgical regen. |
| Memory | Lunaris+Moon. **5 of 11 recipes ship:** HeliosScratchpad, EpisodicLog, ConversationDigest, ArtifactHistory, ProjectKnowledge. Citations with jump-to-source. Toast-with-undo on writes. |
| Compaction | 4 task-type policies (conversation/subagent/long-Act all in v1.0; schedule policy lands when v1.1 schedules ship). `/compact`, `/unpack`. |
| Providers | TwoTierModel default + per-phase override + 6 providers + fallback + BYOK keychain + cost ticker. |
| Code intel | tree-sitter, 10 languages + Markdown text-tree. Outline, in-file go-to-def, semantic chunking, AST-aware diff. |
| Extensibility | Skills, slash commands, named agents, subagents, hooks (cmd handler), plugins, output styles, marketplace browse-only (no publishing). |
| MCP | External clients (stdio + HTTP + OAuth) + 3 in-process servers (artifact, session, memory). |
| Settings | 3-level cascade (user JSON / project TOML / local TOML). Project sync via user-owned Git remote on `.helios/`. |

### v1.1 — Background Runtime, Cloud Sync, Memory Completion

**Theme:** Helios works while Studio is closed, and across machines.

- **Sidecar daemon (`helios-daemon`).** Long-running Tauri sidecar process. Survives Studio close. Hosts schedules + Telegram bridge + memory consolidation passes.
- **Scheduled tasks.** User-defined cron jobs that run agent prompts in partial-context (schedule compaction policy). Examples: nightly artifact digest, weekly project summary, on-push hook.
- **Telegram bridge.** BYO bot token. User chats with their Helios from Telegram; Studio relays via daemon. Approval-gated per-tool.
- **Remaining 6 memory recipes:** SemanticFacts, SkillMemory, ToolOutcomes, ErrorPatterns, UserPreferences, CrossSessionRecall.
- **Cloud sync.** Optional encrypted sync of `~/.helios/` (user settings, skills, agents) via user-configured Git remote. Project sync is already covered by the project's own git remote.
- **Marketplace publishing.** Sign + push skills/plugins to a community registry (registry itself stays out of v1.x and is community-governed).
- **Plugin Wasm runtime.** Hooks gain a Wasm handler in addition to command handler.

### v1.2 — Computer Use Automation

**Theme:** Helios drives the user's computer.

- **Computer-use tool.** Screen capture + mouse/keyboard synthesis. macOS Accessibility + Screen Recording perms; Linux X11/Wayland support best-effort.
- **Browser automation track.** Playwright/CDP backend for web tasks; preferred over screen-pixel automation when target is a webpage.
- **Native-app control catalog.** Curated tier-list of safe-by-default apps (Finder, Notes, Calendar) and tier-restricted apps (Terminal, IDE, browsers — read-only at default).
- **Recording + replay.** User can record an action sequence; agent replays with parameters.

### Out of v1.x scope (preserved for v2)

Real-time multi-user collaboration (Yjs CRDT), enterprise SSO/SCIM/RBAC/audit, mobile apps (iOS/Android), video artifact generation, IDE extensions, hosted Helios cloud (auth + billing + queue + multi-tenant), full plugin SDK separate from MCP, share-URLs.



---

## 4. Workspace Model (Codex-style)

**Workspace primitive: a project IS a folder on disk.** This matches Codex Desktop and Cursor; it diverges from Claude Desktop's "chats with attached folders" model. Every Helios session, scratchpad, memory pointer, skill, agent, hook, and artifact lives **inside** the project folder, in a `.helios/` directory. The project may also be a git repo owned by the user; Helios respects and uses the user's `.git/` if present.

### App-open flow

1. Studio launches → "Open Project" dialog (no chat surface yet).
2. Choices: **(a) Open existing folder**, **(b) Create new project** (pick parent dir + name → folder + `.helios/` scaffold are created), **(c) Recent projects** list (persisted in `~/.helios/recents.json`).
3. On open, Studio reads `<proj>/.helios/settings.toml`, lists sessions in `<proj>/.helios/sessions/`, restores last active session if any, and surfaces the chat composer.
4. No chat without a project. (Empty `helios:scratch` projects auto-created in `~/Documents/Helios/scratch/<timestamp>/` for ad-hoc chats.)

### `.helios/` directory layout

```
<project-root>/
├── .git/                     # user's repo (optional, owned by user)
├── .gitignore
├── ...source files...
└── .helios/
    ├── settings.toml         # project-level settings (git-tracked)
    ├── .local.toml           # machine-local overrides (gitignored)
    ├── HELIOS.md             # project memory file (claude-code parity)
    ├── sessions/
    │   ├── 2026-04-28-design-pricing.json   # session manifest
    │   ├── 2026-04-28-design-pricing.events.jsonl  # event log (mirror of Moon)
    │   └── ...
    ├── scratchpads/
    │   ├── <conversation-id>.md             # HeliosScratchpad recipe persists here + Moon
    │   └── ...
    ├── memory/
    │   ├── episodic.idx      # local index pointer (truth lives in Moon)
    │   ├── digest.idx
    │   └── recall.cache.bin  # gitignored
    ├── skills/
    │   └── <skill-name>/
    │       ├── SKILL.md
    │       └── ...resources...
    ├── commands/
    │   └── <command-name>.md
    ├── agents/
    │   └── <agent-name>.md
    ├── hooks/
    │   └── hooks.json        # claude-code-shaped hook config
    ├── plugins/
    │   └── <plugin-name>/
    │       └── plugin.toml
    ├── output-styles/
    │   └── <style-name>.md
    ├── artifacts/
    │   ├── .git/             # gitoxide-managed, separate from user's project repo
    │   ├── <artifact-id>/    # one folder per artifact
    │   │   ├── current.<ext>
    │   │   ├── meta.toml
    │   │   └── versions/     # gitoxide refs are the truth; this is a hint dir
    │   └── ...
    ├── mcp/
    │   └── servers.json      # external MCP server configs
    └── .cache/
        ├── treesitter/       # parsed AST cache
        ├── thumbnails/       # artifact preview thumbs
        └── recall/           # gitignored
```

### What's git-tracked vs gitignored

| Tracked (project repo, if user has one) | Gitignored (`.helios/.gitignore` shipped) |
|------------------------------------------|--------------------------------------------|
| `settings.toml`, `HELIOS.md`, `skills/`, `commands/`, `agents/`, `hooks/hooks.json`, `plugins/*/plugin.toml`, `output-styles/`, `mcp/servers.json` | `.local.toml`, `sessions/*.events.jsonl` (large, derivable from Moon), `memory/recall.cache.bin`, `artifacts/.git/` (gitoxide-managed sub-repo), `.cache/` |

### Auto-create rationale

If the user opens Helios with no folder argument and picks "scratch", Studio creates `~/Documents/Helios/scratch/<YYYY-MM-DD-HHMM>/`. This satisfies expectation #1's "automatic create if miss" while keeping the workspace primitive uniform: there is always a folder; it just may be auto-named.

### Multi-project sessions

A session belongs to exactly one project. The Studio sidebar lists recent projects; switching projects unloads the active session and loads the target's sessions index. No "global session pool" — scope discipline matches the memory recipes' project scoping.



---

## 5. The Loop (Plan → Act → Verify → Reflect)

**The four-phase loop is mandatory and central.** It is not a feature competing for screen real-estate with chat — it is the runtime substrate every other feature in this blueprint stands on. v1.0 surfaces it with progressive disclosure (default: just chat; a phase ribbon appears under the message when an Act subagent or Verify gate runs).

### Phase contracts

| Phase | Input | Output | Routed to | Persists | Default model (TwoTierModel) |
|-------|-------|--------|-----------|----------|-------------------------------|
| **Plan** | `UserPrompt` + recalled memory + active scratchpad + project HELIOS.md | `Plan { tree: Vec<PlanNode> }` | Planner | All `PlanNode`s as Episodes (HLC-versioned) | Opus 4.7 |
| **Act** | One `PlanNode` + tool registry + sandbox handle | `ActResult { tool_calls: Vec<ToolCall>, artifacts: Vec<ArtifactSnapshot> }` | Executor | Tool calls + artifact MVCC versions | Haiku 4.5 |
| **Verify** | Last `ActResult` + planned acceptance criteria | `VerifyReport { passed: bool, signals: Vec<Signal>, repro: ReproSpec }` | `Verifier` impl (default `TestRunnerVerifier`) | `VerifyReport` as Episode | (no model — runs tests) |
| **Reflect** | Conversation digest + last `VerifyReport` + plan tree state | `Reflection { revise_plan: Option<PlanRevision>, exit: bool }` | Planner | `Reflection` as Episode | Opus 4.7 |

Phases run sequentially per logical step; Act phases of independent plan nodes can run in parallel (subagent dispatch — see §12).

### Event flow

Each phase boundary emits a typed event onto the engine event bus. UI subscribes and groups them under a "PhaseGroup" component (see §15). Cancellation propagates via a `CancellationToken` tree; child phases inherit parent tokens. No `.unwrap()` in the loop runner; cancellation cleanly unwinds and emits `Cancelled` events for partial state.

### Cancellation + watchdog

- **`StreamWatchdog`** (carry-over, `crates/helios-engine/src/watchdog.rs`): 45 s idle timeout per active stream. Emits `:ping` keepalive every 15 s. On miss, raises `StreamStalled` and routes to the engine's deadletter handler — Reflect can see the stall and revise.
- **User kill switch** is always-visible in the UI; one click cancels the root token; all subagents and tool calls unwind; no orphaned tokio tasks (verified by `tokio-console` in dev).

### Studio mode rule

`--skip-verify` (engine flag for ad-hoc CLI use) is **disallowed in Studio mode**. The engine's `RunMode` enum gains a `Studio` variant that asserts `verifier.is_some()`. If the user wants speed over verify, they configure a fast `Verifier` (e.g., `LintOnlyVerifier`), not skip the phase. This is a hard rule — the loop is the product.

### Verifier extensibility

`Verifier` trait stays as today (`Send + Sync + 'static`, `#[async_trait]`). v1.0 ships:
- `TestRunnerVerifier` (default) — runs project tests in sandbox, parses junit/cargo/jest output.
- `LintOnlyVerifier` — runs configured linter (clippy, eslint, ruff) only; faster.
- `ChainVerifier(Vec<Box<dyn Verifier>>)` — runs verifiers in order, fails fast.

Skills can register custom verifiers via the plugin layer (see §11). All verifier work runs **inside the sandbox** (microsandbox in v1.0; `LocalPtySandbox` fallback for macOS dev only, WARN-logged).



---

## 6. Architecture (crates, deps, embed, event bus, agent-per-thread)

### Workspace layout

Helios remains a single Cargo workspace. Studio is **embedded** — Tauri backend imports Helios crates directly as path deps. **No JSON IPC for tool calls** between Studio and engine; only the UI ↔ Tauri-backend boundary uses Channel<T>.

```
helios/
├── Cargo.toml                 # workspace root
├── crates/
│   ├── helios-core/           # pure: domain types, Session<S>, traits, no I/O
│   ├── helios-memory/         # LunarisPort + InMemoryPort (test-only)
│   ├── helios-provider/       # Model trait + Anthropic + OpenAI + Gemini + Ollama + vLLM + OpenAI-compat + TwoTierModel
│   ├── helios-tools/          # Read/Write/Edit/Grep/Bash + ArtifactCreate/Update/Get + DocxRead/Write + XlsxRead/Write + PptxRead/Write + PdfExtract + IpynbRun + Verifier
│   ├── helios-engine/         # loop + dispatch + watchdog + subagent + hooks(mod) + policy(mod) + helios_md + verify_phase
│   ├── helios-sandbox/        # microsandbox + LocalPtySandbox + SandboxFactory
│   ├── helios-mcp/            # external MCP clients (stdio + HTTP + OAuth) + ToolRegistry adapter
│   ├── helios-mcp-servers/    # NEW v1.0: in-process MCP servers (artifact, session, memory)
│   ├── helios-treesitter/     # NEW v1.0: tree-sitter facade for 10 langs + Markdown text-tree, AST diff, semantic chunks
│   ├── helios-vcs/            # NEW v1.0: gitoxide facade — artifact MVCC, project repo introspection
│   ├── helios-skill/          # NEW v1.0: skill loader, frontmatter parser, model-invoked dispatcher
│   ├── helios-extensibility/  # NEW v1.0: slash commands + agents + hooks + plugins + output-styles loader
│   ├── helios-eval/           # benchmark harness (existing)
│   ├── helios-cli/            # headless CLI (existing)
│   ├── helios-tui/            # ratatui TUI (existing)
│   └── helios-sdk-py/         # PyO3 bindings (existing)
├── studio/
│   ├── src-tauri/             # Tauri backend (Cargo workspace member)
│   │   └── src/
│   │       ├── main.rs
│   │       ├── lib.rs
│   │       ├── app_state.rs
│   │       ├── ipc/           # Tauri commands + event Channel<T>
│   │       └── services/      # workspace, model, mcp, persistence, export, ...
│   └── src-ui/                # React 19 + Zustand + Vite (pnpm workspace member)
│       └── src/
│           ├── components/
│           ├── stores/
│           ├── hooks/
│           ├── ipc/bindings.ts   # Specta-generated
│           └── ...
└── xtask/                     # layer-check, build helpers
```

### Layered dependencies

Dependency arrows always point inward:

```
helios-core
   ↑
helios-memory     helios-provider     helios-vcs     helios-treesitter
   ↑                  ↑                   ↑                 ↑
helios-tools  ←  helios-engine  →  helios-sandbox  →  helios-mcp / helios-mcp-servers
                          ↑
                helios-skill / helios-extensibility
                          ↑
              helios-cli / helios-tui / studio/src-tauri / helios-sdk-py / helios-eval
```

`xtask check-layers` enforces this. `helios-core` keeps its purity rule (no async runtime, no I/O); the new `helios-treesitter` and `helios-vcs` are I/O-bearing leaves above the core.

### Embedded engine, no sidecar (v1.0)

`studio/src-tauri/Cargo.toml`:

```toml
[dependencies]
helios-core   = { path = "../../crates/helios-core" }
helios-engine = { path = "../../crates/helios-engine" }
helios-memory = { path = "../../crates/helios-memory" }
helios-provider = { path = "../../crates/helios-provider" }
helios-tools  = { path = "../../crates/helios-tools" }
helios-mcp    = { path = "../../crates/helios-mcp" }
helios-mcp-servers = { path = "../../crates/helios-mcp-servers" }
helios-skill  = { path = "../../crates/helios-skill" }
helios-extensibility = { path = "../../crates/helios-extensibility" }
helios-vcs    = { path = "../../crates/helios-vcs" }
helios-treesitter = { path = "../../crates/helios-treesitter" }
lunaris       = { path = "../../../lunaris/crates/lunaris" }
lunaris-storage-moon = { path = "../../../lunaris/crates/lunaris-storage-moon" }
tauri = "2"
specta = "2"
```

The Tauri backend is a thin orchestration layer: it owns `AppState` (managed Tauri state), wires `helios-engine::run(...)` to incoming chat prompts, multiplexes engine events onto Tauri `Channel<StudioEvent>`, and holds the `WorkspaceManager` that resolves the active project's `.helios/`.

### Event bus + agent-per-thread

The engine event bus is the **single source of truth**. Every tool call, model token, hook firing, memory write, verifier signal, plan-node creation, artifact snapshot is an `EngineEvent` published to a `tokio::sync::broadcast::Sender<EngineEvent>`. Subscribers:

1. **Studio UI** via Tauri `Channel<StudioEvent>` (filtered + projected for the frontend).
2. **Moon persistence writer** — every event becomes an Episode in Lunaris.
3. **TUI / CLI** subscribers when running outside Studio.
4. **Hook dispatcher** — runs `PostToolUse`, `Stop`, etc. configured handlers.
5. **Subagent supervisors** — listen for child events to compose return summaries.

Each `Session<S>` runs on its own `tokio::task` with its own dedicated event channel. Subagents are spawned as **child sessions on their own tasks**, with a typed `SubagentBrief` passed through and a typed `SubagentSummary` returned. There is no global mutable state inside the engine; cross-task sharing is via `Arc<dyn Trait>` for the few config-boundary objects (provider registry, tool registry, hook registry, sandbox factory).

### Hard rules honored

- Rust **1.94 MSRV**, edition **2024**.
- Every trait `Send + Sync + 'static`, `#[async_trait]`.
- `#![forbid(unsafe_code)]` on every Helios crate.
- No `.unwrap()` / `.expect()` in library code; tests may use `.expect("reason")`.
- No `.await` while holding locks; clippy `await_holding_lock = "deny"`.
- Static dispatch first; `Box<dyn Trait>` only at config boundary (provider registry, tool registry, hook registry, verifier chain).



---

## 7. Memory System (Lunaris + Moon, 11 recipes, scratchpad, compaction)

Memory is the signature feature. Lunaris is the API and bi-temporal model; Moon is the storage substrate; **recipes** are typed memory primitives layered on Lunaris that turn raw Episodes into useful, retrievable, scoped knowledge.

### Storage split

| Layer | Role | Where it lives |
|-------|------|----------------|
| **Moon** | Redis-compatible MVCC key/value substrate. Every Episode is an MVCC value, retrievable at any HLC timestamp. | Sibling repo `/Users/tindang/workspaces/tind-repo/moon`; consumed via `lunaris-storage-moon`. |
| **Lunaris** | Bi-temporal memory facade: `Lunaris` handle, `Episode`, `Recall`, `Consolidator`, `Forget`, `Verify`, `Snapshot`, `Audit`, `Recipes`. | Sibling repo at `crates/lunaris/`; consumed via `helios-memory`. |
| **`helios-memory::LunarisPort`** | Default `MemoryPort` impl. Wraps `Lunaris` + a `Recipe` registry. | This repo, `crates/helios-memory/`. |
| **Recipes** | Typed write/recall patterns over Lunaris. Today only `HeliosScratchpad` exists in `lunaris/crates/lunaris/src/recipes/helios_scratchpad.rs`. v1.0 designs 11 and implements 5. | New recipes live in `crates/helios-memory/src/recipes/` (Helios-side); the canonical `HeliosScratchpad` stays in Lunaris. |

`MockMemoryPort` exists only inside `helios-core` unit tests that must not pull Lunaris. Production path uses `LunarisPort` exclusively.

### The 11 recipes

| # | Recipe | Purpose | Schema (key fields) | Retrieval | Write trigger | v1.0? |
|---|--------|---------|---------------------|-----------|---------------|-------|
| 1 | **HeliosScratchpad** | Per-conversation AI notes; persistent across all sessions of that conversation. The "AI's notebook" — survives compaction. | `{ conversation_id, hlc, kind: ScratchKind, content, refs }` | Always loaded for active conversation; max 4 KB pinned in context. | Agent calls `MemoryWrite { kind: Scratch }`; auto on Plan/Reflect outputs. | **Yes** (already shipped in Lunaris) |
| 2 | **EpisodicLog** | Append-only log of every assistant turn, tool call, plan node, verifier report. The raw history. | `{ session_id, hlc, episode_kind, payload, parent_id }` | RRF hybrid (BM25 + vector) over content + metadata filters. | Auto on every event from event bus. | **Yes** |
| 3 | **ConversationDigest** | Summarized older turns when a conversation crosses 80% context. Replaces raw turns with structured summaries. | `{ conversation_id, range: [start_hlc, end_hlc], summary, key_decisions, citations }` | Loaded into prompt during compaction; surfaced in UI as "earlier in this chat". | Auto on compaction trigger; user `/compact`. | **Yes** |
| 4 | **ArtifactHistory** | Index over artifact MVCC versions with semantic descriptions. Powers "show me what we changed in the pricing page". | `{ artifact_id, version_id, hlc, gitoxide_oid, description, diff_stats }` | Filter by artifact_id; semantic search over description. | Auto on artifact write/update. | **Yes** |
| 5 | **ProjectKnowledge** | Project-scoped distilled facts: domain terms, file roles, conventions, decisions. Replaces ad-hoc HELIOS.md edits. | `{ project_id, fact, evidence_episodes: Vec<EpisodeId>, confidence, decay }` | Loaded as system prompt prefix; jump-to-source via `evidence_episodes`. | Consolidator pipeline (Lunaris built-in) on idle; user `/remember`. | **Yes** |
| 6 | **SemanticFacts** | Cross-project distilled facts ("Tin prefers TOML for project config"). Lower scope than ProjectKnowledge. | `{ user_id, fact, evidence, confidence }` | Loaded into Plan-phase context. | Consolidator on user gestures (accept/reject) and explicit `/remember`. | v1.1 |
| 7 | **SkillMemory** | Per-skill state: cached results, learned heuristics, last-used parameters. | `{ skill_id, key, value, hlc, ttl }` | Loaded when skill activates. | Skill writes via `MemoryWrite { kind: Skill }`. | v1.1 |
| 8 | **ToolOutcomes** | Index of tool calls and results, queryable by tool/path/exit-code. Powers "did `cargo test` pass yesterday?". | `{ session_id, tool_id, args, result, hlc, exit_code }` | Filter by tool_id + path + outcome; semantic over args. | Auto via PostToolUse event. | v1.1 |
| 9 | **ErrorPatterns** | Recurring error signatures + fixes that worked. Drives Reflect's revision quality over time. | `{ signature, fix_episodes, occurrences, last_seen_hlc }` | Loaded during Reflect when verifier fails with matching signature. | Consolidator: when same error → same fix happens ≥ 3×. | v1.1 |
| 10 | **UserPreferences** | Tin's preferences: editor flavor, default model per phase, kill-switch sensitivity. | `{ user_id, key, value, source: Explicit \| Inferred }` | Loaded at session start. | Explicit on settings change; inferred on repeated user gestures. | v1.1 |
| 11 | **CrossSessionRecall** | Surfaced retrieval candidates from past sessions of any conversation in this project. The "auto-citation" feature. | `{ project_id, candidate_episode, score, conversation_id, summary }` | Hybrid RRF over EpisodicLog with `project_id` filter; ranked + diversified. | Computed on Plan phase entry. | v1.1 |

v1.0 ships rows 1–5 (HeliosScratchpad, EpisodicLog, ConversationDigest, ArtifactHistory, ProjectKnowledge). The other six are designed (schema + retrieval + write trigger above) so v1.1 implementation is mechanical.

### Scratchpad lifecycle (signature feature)

- One scratchpad per **conversation** (a conversation = the lineage of sessions sharing a `conversation_id`; sessions can fork/resume but the scratchpad is shared).
- Stored in two places: `<proj>/.helios/scratchpads/<conversation-id>.md` (human-readable, git-tracked, source-of-truth on disk) **and** Moon (for fast HLC-versioned recall). Lunaris keeps them coherent (HeliosScratchpad recipe).
- Always loaded into prompt context; budget 4 KB. Pinned through every compaction.
- Written by: agent (auto on Plan/Reflect outputs, key decisions, "remember this" gestures) and user (`/scratch <text>` slash command, or direct file edit).
- Visible in UI as a collapsible side-panel; user can edit; edits HLC-version with `source: User`.
- v1.0 demo flow: user starts session A, agent writes scratchpad notes, user closes, opens session B 3 days later in same conversation → scratchpad already loaded; agent continues with full notes.

### Compaction policies (the four task types)

| Task type | Trigger | Strategy | Pinned-no-matter-what |
|-----------|---------|----------|------------------------|
| **Conversation** | Context > 80% budget | Summarize oldest 50% turns into `ConversationDigest`; replace inline. | Scratchpad, last 5 turns, last `VerifyReport`, active artifact references. |
| **Schedule** (v1.1) | Every schedule fire | Load only task-spec + project HELIOS.md + relevant recipes. **No prior chat history.** | Scratchpad of the schedule's "owner" conversation (read-only). |
| **Subagent** | Subagent spawn | Fresh window. Parent passes typed `SubagentBrief`. Subagent has access to scoped recipes (e.g., researcher gets EpisodicLog + ProjectKnowledge; code-reviewer gets ToolOutcomes + ErrorPatterns). | Subagent's own scratchpad (separate from parent's). |
| **Long-running Act** | Act phase context > 60% | Rolling window: drop oldest non-pinned turns; keep scratchpad + verifier-results + plan node + last 3 tool outputs. | Scratchpad, current plan node, last `VerifyReport`. |

User commands: `/compact` forces; `/unpack` restores the most recent compaction (pulls back from `ConversationDigest` provenance).

### Retrieval UX (citations)

Every retrieved fact surfaced in the agent's response carries an inline citation chip: `[scratchpad:line 23]`, `[ep:2026-04-21T13:42Z]`, `[artifact:pricing-v3#hunk-2]`. Clicking a chip:

1. Switches the right pane to the source.
2. For Episode citations, opens a "memory inspector" overlay showing the original turn + surrounding context, with a "jump to that session" action.
3. For artifact citations, opens the version diff at that hunk.

This is what "auditable memory" means. Toast-with-undo on every write: a 4 s toast at bottom-right ("Remembered: <fact summary>") with an Undo button that synchronously calls `Lunaris::forget(episode_id)`.

### Performance targets

- Hybrid RRF recall: **p99 ≤ 200 ms** for session-scoped query over 10 k-episode corpus.
- Consolidation freshness: **≤ 60 s** from Episode ingest to consolidated fact available in recall.
- Scratchpad load on session resume: **≤ 50 ms p95**.



---

## 8. Provider & Model Layer

### Provider registry

`crates/helios-provider` ships six concrete `Model` impls in v1.0; all behind a unified `Model` trait:

```rust
#[async_trait]
pub trait Model: Send + Sync + 'static {
    fn id(&self) -> ModelId;
    fn capabilities(&self) -> ModelCapabilities; // streaming, tool_use, vision, json_mode, max_tokens
    async fn stream(
        &self,
        request: ModelRequest,
        cancel: CancellationToken,
    ) -> HeliosResult<BoxStream<'static, HeliosResult<ModelChunk>>>;
}
```

| Provider | Crate impl | Auth | Notes |
|----------|------------|------|-------|
| Anthropic | `provider::anthropic::AnthropicModel` | API key (Authorization: x-api-key) | claude-opus-4-7, claude-sonnet-4-6, claude-haiku-4-5 |
| OpenAI | `provider::openai::OpenAIModel` | API key (Bearer) | GPT-4.x, GPT-5 family |
| Gemini | `provider::gemini::GeminiModel` | API key | Gemini 2.x family |
| Ollama | `provider::ollama::OllamaModel` | none (local HTTP, default `http://localhost:11434`) | Any pulled model; capability discovery via `/api/tags`. Already partially shipped (see `crates/helios-provider/src/ollama/mod.rs`). |
| vLLM / OpenAI-compat | `provider::openai_compat::OpenAICompatModel` | optional API key, configurable base URL | Covers any OpenAI-compatible server: vLLM, LM Studio, llama.cpp, custom |
| Mock | `provider::mock::MockModel` | n/a | Test-only, gated by `#[cfg(test)]` re-export |

Capability discovery is required: a model that doesn't advertise `tool_use` cannot run Act phase; the engine refuses configuration. The provider abstraction is intended to mirror the shape of forgecode's `forge_domain::provider` (`forgecode/crates/forge_domain/src/provider.rs`) plus its resolution layer (`forge_app::agent_provider_resolver`); a v1.0 task will read those modules end-to-end before locking the trait surface.

### TwoTierModel default + per-phase overrides

```rust
pub struct ModelRouter {
    default_two_tier: TwoTierModel<Arc<dyn Model>, Arc<dyn Model>>,
    overrides: PhaseOverrides,
    fallback_chain: Vec<Arc<dyn Model>>,
    rate_limiter: Arc<ProviderRateLimiter>,
}

pub struct PhaseOverrides {
    plan: Option<Arc<dyn Model>>,
    act: Option<Arc<dyn Model>>,
    verify: Option<Arc<dyn Model>>,   // rare; default is no-model verifier
    reflect: Option<Arc<dyn Model>>,
}
```

Default: TwoTierModel<Opus 4.7, Haiku 4.5>. Plan/Reflect → Opus; Act → Haiku. User can override any phase per-project in `<proj>/.helios/settings.toml` or per-session in the chat composer's model picker.

### Fallback chain

On `429` or `5xx` from the active model, the router consults `fallback_chain` in order, respecting capability requirements (must support tool_use for Act). Failure modes:

- All fallbacks exhausted → engine emits `ModelExhausted` event; UI shows actionable toast with retry-now / change-model / cancel options.
- Quota exceeded on user's primary key → fallback chain may degrade to a local Ollama model if configured.
- `MockModel` is never in fallback chains in production.

### Rate limiting + circuit breakers

Per-provider rate limiter (token-bucket) configured from `settings.toml` (tokens/min, requests/min). Circuit breaker: 3 consecutive failures opens for 30 s. All limiter state lives in `ProviderRateLimiter`, which is `Arc<Mutex<...>>` with **no `.await` while held** (clippy-enforced).

### BYOK + secrets

- All keys in OS keychain via `tauri-plugin-keychain`. Settings store only the keychain reference, never the secret.
- First-run wizard: provider list, "Add provider" → opens system keychain prompt; key never touches disk in plaintext.
- Per-project key override possible (project keychain entry); falls back to user-scope key.

### Cost ticker

`ModelChunk::usage` carries token counts; the engine's `CostTracker` aggregates per-session and per-day, surfaces in the chat header as `$0.42 today · $0.08 this session`. Crossing user-configured `cost_warn_threshold` raises a non-blocking warn toast; `cost_hard_cap` cancels the active run with `CostExceeded`.

### Streaming

All providers expose `stream` returning `BoxStream<ModelChunk>`. The engine multiplexes chunks onto the event bus (see §16). Streaming smoothness target: **≥ 40 fps** chunk-to-UI; chunks below 1 frame coalesced; backpressure via bounded broadcast channel (1024 events) — over-flow drops `TokenChunk` only (never plan / verify / artifact events).



---

## 9. Artifact System (renderers, MVCC, diff, office files matrix)

### Renderer matrix

Nine artifact kinds in v1.0, each with a typed `ArtifactRenderer` on the frontend and a typed pipeline on the backend.

| Kind | Backend lib (Rust) | Frontend renderer | Editable inline? | Diff strategy |
|------|--------------------|--------------------|-------------------|----------------|
| **Markdown** | `pulldown-cmark` (parse) + tree-sitter Markdown for AST | TipTap editor (Preview) + Monaco (Code) | Yes (TipTap) | line + AST-aware |
| **Code** (10 langs) | tree-sitter parser per lang | Monaco | Yes | line + AST-aware |
| **DOCX** | `docx-rs` (read/write) | rendered HTML preview + structured-edit form | Yes (structured: headings, paragraphs, lists, tables) | structural diff over OOXML tree |
| **XLSX** | `calamine` (read) + `umya-spreadsheet` (write) | grid view (react-data-grid) | Yes (cell-level) | row/col diff |
| **PPTX** | `pptx-rs` or pandoc-bridge | slide thumbnail strip + per-slide preview | Yes (slide title, body, bullets) | slide-level diff |
| **PDF** | `pdfium-render` or `pdf-extract` (read+extract only) | embedded viewer | No (read-only in v1.0) | n/a (extraction-based citation) |
| **Mermaid** | `mermaid-js` (frontend render) | inline SVG via mermaid renderer | Yes (source code) | source diff |
| **SVG** | direct embed | XML viewer + raw editor | Yes (raw XML) | tree diff over XML |
| **Jupyter notebook (.ipynb)** | `nbformat`-equivalent JSON parser + Pyodide for in-browser execution | cell-by-cell view, code + output, run-cell | Yes (per cell) | cell-level diff |

The trio's "9 renderers" line stands; this blueprint locks the libraries and the inline-edit boundaries (PDF read-only is a deliberate v1.0 simplification).

### MVCC versioning via gitoxide

Every artifact is a directory under `<proj>/.helios/artifacts/<artifact-id>/`. The `<proj>/.helios/artifacts/.git/` is a **gitoxide-managed bare-ish repo** (separate from the user's project repo) where every artifact mutation creates a commit. This is owned by `crates/helios-vcs`:

```rust
pub struct ArtifactStore {
    workspace: PathBuf,
    repo: gix::Repository, // gitoxide
    indexer: ArtifactIndexer, // updates ArtifactHistory recipe
}

#[async_trait]
pub trait ArtifactStoreApi: Send + Sync + 'static {
    async fn create(&self, draft: ArtifactDraft) -> HeliosResult<ArtifactSnapshot>;
    async fn update(&self, id: ArtifactId, edit: ArtifactEdit) -> HeliosResult<ArtifactSnapshot>;
    async fn get(&self, id: ArtifactId, version: VersionRef) -> HeliosResult<ArtifactSnapshot>;
    async fn list_versions(&self, id: ArtifactId) -> HeliosResult<Vec<VersionMeta>>;
    async fn diff(&self, id: ArtifactId, from: VersionRef, to: VersionRef) -> HeliosResult<DiffPlan>;
    async fn delete(&self, id: ArtifactId) -> HeliosResult<()>;
}
```

`VersionRef` is a gitoxide commit oid. `ArtifactSnapshot` is the materialized content + metadata. Commits are signed by Helios with a synthetic identity (configurable to user identity). Branching is reserved for experimental edits (skill: "branch this artifact").

### Real diff with per-hunk accept

Diff renders side-by-side (or inline at narrow widths) with **hunk-level controls**. Each hunk has:

- Accept button (applies the hunk to the working version, commits a new version).
- Reject button (drops the hunk; commits the rest).
- Surgical regen: "regen this hunk" sends the hunk + surrounding context + user instruction back to Act, which produces a replacement hunk only.

For DOCX/XLSX/PPTX, hunks are structural (paragraph, cell range, slide). The diff view auto-switches between text-diff and structural-diff based on artifact kind.

### Inline editing + element picker

Every artifact pane has an "edit mode" toggle. In edit mode:

- Text/code → Monaco / TipTap inline edit.
- Structured (DOCX/XLSX/PPTX) → form-style edit per element.
- The **element picker**: Cmd+click any rendered element to select it; the chat composer auto-prefixes "Edit this <selector>:". The agent receives the selector + element content and edits surgically.

User edits commit immediately to a new MVCC version with `source: User`; agent edits commit with `source: Agent`. ArtifactHistory recipe records both.

### Office files: read + structured edit boundaries

| Format | Read | Structured edit (v1.0) | Round-trip fidelity |
|--------|------|-------------------------|----------------------|
| DOCX | full | headings, paragraphs, lists, tables, basic styles | ≥ 95% (track-changes preserved) |
| XLSX | full incl. formulas | cell values, formulas, basic formatting | ≥ 90% (charts preserved as-is, not edited) |
| PPTX | full | slide titles, body text, bullet lists, slide order | ≥ 80% (animations/transitions preserved as-is) |
| PDF | full extract | none in v1.0 | n/a |

Builtin tools: `DocxRead`, `DocxWrite`, `XlsxRead`, `XlsxWrite`, `PptxRead`, `PptxWrite`, `PdfExtract`, `IpynbRun` (Pyodide-backed cell execution).

### Streaming artifact rendering

While the agent generates a Markdown / code artifact, the renderer streams chunks into the artifact pane in real-time (no "wait for whole document"). For binary formats (DOCX/XLSX/PPTX), the agent produces a structured plan (`{ section: ..., content: ... }` events) which the renderer assembles incrementally into the form editor; the binary file is materialized at the end.



---

## 10. Code Intelligence (tree-sitter, top 10 languages)

### Why tree-sitter, not LSP

LSP servers add 10× lifecycle and error-handling surface and bind us to per-language process management. tree-sitter is **in-process, deterministic, fast, and cross-language uniform**. v1.0 ships tree-sitter only; v1.x can layer LSP on top per-language as user demand surfaces.

### Languages (top 10 + Markdown text-tree)

| # | Language | Grammar crate | Used for |
|---|----------|----------------|----------|
| 1 | Rust | `tree-sitter-rust` | code artifacts, project file analysis |
| 2 | TypeScript / TSX | `tree-sitter-typescript` | code artifacts, frontend project analysis |
| 3 | JavaScript / JSX | `tree-sitter-javascript` | code artifacts |
| 4 | Python | `tree-sitter-python` | code artifacts, .ipynb cells |
| 5 | Go | `tree-sitter-go` | code artifacts |
| 6 | Java | `tree-sitter-java` | code artifacts |
| 7 | C / C++ | `tree-sitter-c`, `tree-sitter-cpp` | code artifacts |
| 8 | Ruby | `tree-sitter-ruby` | code artifacts |
| 9 | Swift | `tree-sitter-swift` | code artifacts |
| 10 | Kotlin | `tree-sitter-kotlin` | code artifacts |
| + | Markdown | `tree-sitter-markdown` | document text-tree, semantic chunking |

A language plugin trait isolates per-language symbol extraction:

```rust
pub trait LanguagePlugin: Send + Sync + 'static {
    fn id(&self) -> LanguageId;
    fn parse(&self, src: &str) -> Tree;
    fn outline(&self, tree: &Tree, src: &str) -> Outline;
    fn definitions_in_file(&self, tree: &Tree, src: &str) -> Vec<Definition>;
    fn semantic_chunks(&self, tree: &Tree, src: &str, target_size: usize) -> Vec<Chunk>;
    fn diff(&self, before: &Tree, after: &Tree, src_before: &str, src_after: &str) -> AstDiff;
}
```

### Features

- **Symbol outline.** Renders in the artifact pane (code) and project file panel: tree of modules → types → functions, with line ranges. Click jumps Monaco to the symbol.
- **In-file go-to-def.** Cmd+click identifier → if definition is in the same file, jump; else surface the candidate file from the project file index.
- **Semantic chunking** for retrieval. When agent calls `Grep` or `Read` on a code file, chunks are AST-aware (keep functions intact) rather than line-window. Reduces wasted tokens.
- **AST-aware diff.** When two artifact versions parse to ASTs in the same language, diff at AST node level instead of textual line — surfaces "renamed `foo` to `bar`" as one structural hunk vs N line hunks.

### Caching

Parsed `Tree`s cached in `<proj>/.helios/.cache/treesitter/` keyed by file content hash. Invalidation: file mtime + hash. Cache eviction: LRU at 100 MB.

### Plain-text fallback

For unsupported languages, falls back to line-window chunking + naive line diff. The agent receives a `language: "plaintext"` flag so it can adjust prompts (e.g., not assume function boundaries).

### Why Markdown gets a "text-tree"

Markdown documents have hierarchy (headings, lists, blockquotes, code fences). Treating Markdown as a text-tree (heading → section → subsection) lets the AST-aware diff and the surgical-edit element picker work uniformly across code and prose. This is **the** insight that makes the artifact system feel coherent across the 9 renderers.



---

## 11. Extensibility Surface (skills / commands / agents / subagents / hooks / plugins / output styles)

v1.0 ships **the full Claude Code extensibility surface**. The crate `helios-extensibility` plus `helios-skill` together implement seven primitives, each with a project + user scope, each loaded via a uniform discovery protocol.

### Surface table

| Primitive | Discovery path (project) | Discovery path (user) | Format | Activation |
|-----------|---------------------------|------------------------|--------|------------|
| **Skills** | `<proj>/.helios/skills/<name>/SKILL.md` (+ resources) | `~/.helios/skills/<name>/SKILL.md` | Markdown + frontmatter | Model-invoked: skill description fed to planner; agent decides when to load |
| **Slash commands** | `<proj>/.helios/commands/<name>.md` | `~/.helios/commands/<name>.md` | Markdown template with `{{args}}`, `!cmd`, `@file` placeholders | User typing `/<name>` in composer |
| **Named agents** | `<proj>/.helios/agents/<name>.md` | `~/.helios/agents/<name>.md` | Markdown + frontmatter (system prompt, allowed tools, model override) | User typing `@<name>` or `/agent <name>`; or planner auto-routing |
| **Subagents** | (engine-defined typed subagents: researcher, code-reviewer, verifier, doc-writer) + named agents above | same | Rust trait + agent files | Planner auto-delegate; user explicit |
| **Hooks** | `<proj>/.helios/hooks/hooks.json` | `~/.helios/hooks/hooks.json` | JSON config; matchers + command handlers | Engine event triggers (PreToolUse, etc.) |
| **Plugins** | `<proj>/.helios/plugins/<name>/plugin.toml` | `~/.helios/plugins/<name>/plugin.toml` | TOML manifest pointing to MCP server / skill bundle / output style | Loaded at session start |
| **Output styles** | `<proj>/.helios/output-styles/<name>.md` | `~/.helios/output-styles/<name>.md` | Markdown system-prompt addendum | User selects in chat header; project default |

### Skills

```
<proj>/.helios/skills/component-designer/
├── SKILL.md
├── examples/
│   ├── pricing-card.tsx
│   └── feature-grid.tsx
└── resources/
    └── tokens.json
```

`SKILL.md` frontmatter:
```yaml
---
name: component-designer
description: Designs production React components with shadcn/ui and Tailwind v4 tokens, following the warm-dark Helios design system.
allowed_tools: [Read, Write, Edit, Grep, ArtifactCreate, ArtifactUpdate]
model: claude-sonnet-4-6   # optional override
input: |
  - target: file path or new component name
  - constraints: any user constraints
output: |
  - one TSX artifact + one notes Markdown artifact
---
```

Skills are model-invoked: the planner sees a list of available skills (name + description) and decides whether to "activate" one, which loads `SKILL.md` body + selected resources into context. This matches Claude Code's `loadSkillsDir.ts` pattern (`/Users/tindang/workspaces/tind-repo/claude-code/loadSkillsDir.ts`).

### Slash commands

User-defined templates in `<proj>/.helios/commands/<name>.md`. Frontmatter declares args + permissions:

```markdown
---
description: Generate a new ADR
args:
  - name: title
    description: short title
allowed-tools: [ArtifactCreate]
---

Create a new ADR for the proposal: {{title}}.

Use the format:
- Context
- Decision
- Consequences
- Alternatives considered

Save as artifact named "ADR-<next>".
```

Engine resolves `{{args}}`, `!<bash>` (sandbox-executed), `@<file>` (file-content inclusion) placeholders before sending to model. Builtin slash commands: `/compact`, `/unpack`, `/scratch`, `/remember`, `/forget`, `/agent`, `/help`, `/model`, `/cost`.

### Named agents

```markdown
---
name: rust-reviewer
description: Strict Rust code reviewer for unsafe / async / lock-holding violations.
system-prompt: |
  You are a senior Rust engineer reviewing code...
allowed-tools: [Read, Grep, Bash]
model: claude-opus-4-7
---
```

Invocation: `@rust-reviewer review crates/helios-engine/src/run.rs`. The named agent gets its own `Session<S>` with its own scratchpad and the configured tool subset.

### Subagents (engine-typed)

In addition to user-defined named agents, four typed subagents ship in v1.0 (`crates/helios-engine/src/subagent.rs`):

- `Researcher` — Read/Grep/WebFetch for information gathering.
- `CodeReviewer` — read-only review with structured findings.
- `Verifier` — wraps `helios-tools::TestRunnerVerifier` as a callable subagent.
- `DocWriter` — generates Markdown artifacts from a brief.

See §12 for the full subagent runtime spec.

### Hooks

`hooks.json` shape (claude-code-shaped, see `/Users/tindang/workspaces/tind-repo/claude-code/schemas/hooks.ts`):

```json
{
  "hooks": {
    "PreToolUse": [
      { "matcher": "Bash", "hooks": [{ "type": "command", "command": "scripts/audit-bash.sh" }] }
    ],
    "PostToolUse": [
      { "matcher": "Edit|Write", "hooks": [{ "type": "command", "command": "scripts/format-on-write.sh" }] }
    ],
    "UserPromptSubmit": [],
    "SessionStart": [],
    "SessionEnd": [],
    "Stop": [],
    "Notification": []
  }
}
```

v1.0 supports **command handler only** (matches today's `crates/helios-engine/src/hooks/`). Wasm handler deferred to v1.1. Hook commands run in the sandbox; non-zero exit on `PreToolUse` blocks the tool call (stdout = block reason). Timeout per hook configurable, default 5 s.

### Plugins

A plugin is a bundle of (zero or more): MCP servers, skills, output styles, commands, agents, hooks. `plugin.toml`:

```toml
[plugin]
name = "design-system-pack"
version = "1.0.0"
author = "Tin Dang"
description = "Helios design system tokens, component library skills, and output style."

[provides]
skills = ["component-designer", "token-finder"]
output_styles = ["warm-dark-formal"]
commands = ["new-component", "audit-tokens"]
mcp_servers = []
hooks = []
```

Plugins discoverable in marketplace (browse-only in v1.0; publishing in v1.1). Install: `/plugin install <id>` downloads, verifies signature, copies into `~/.helios/plugins/<name>/` (or `<proj>/...` with `--project` flag), surfaces enable/disable toggle in settings.

### Output styles

A Markdown file with a system-prompt addendum that biases the agent's tone, formatting, depth, etc. Selectable per-session via chat header dropdown. Builtin styles: `default`, `concise`, `pedagogical`, `engineering-only`. Custom styles in `<proj>/.helios/output-styles/<name>.md`.

### Marketplace (v1.0 browse-only)

In-app browse view at `Settings → Plugins → Marketplace`. Lists community-published plugins from the Helios registry (registry deferred to v1.1; v1.0 marketplace pulls from a curated `helios-plugins` GitHub repo as static seed). Each plugin shows: name, author, description, install count, "verified by Helios" badge. One-click install. Publishing flow ships in v1.1.

### Permission cascade

For each primitive, **project scope shadows user scope**: a project-level `component-designer` skill replaces (does not merge with) the user-level one with the same name. This matches Claude Code's `~/.claude` → `<proj>/.claude` precedence (with our addition of project-tracked vs `.local.toml`).



---

## 12. Subagent Runtime

### Invocation model (hybrid)

Subagents are spawned in two ways:

1. **Planner-auto.** During Plan or Reflect, the planner emits a plan node of kind `Subagent { typed: SubagentKind, brief: SubagentBrief }`. The dispatch layer spawns the subagent.
2. **User-explicit.** User types `@<agent-name>` (named agent file) or `/agent <kind> <brief>` (typed subagent) in the composer. The dispatch layer spawns immediately, parent session continues.

Both paths converge on the same `SubagentDispatcher`.

### Isolation

Each subagent is a fresh `Session<S>` on its own tokio task with its own:

- Event channel (subset of events bubble to parent).
- Scratchpad (separate from parent's; `subagent_id`-keyed).
- Tool registry slice (intersection of subagent's `allowed_tools` with project policy).
- Model selection (per subagent kind override; falls back to TwoTierModel).
- Cancellation token (child of parent's; parent cancel propagates).

The parent session does **not** see the subagent's intermediate turns. The subagent returns a single `SubagentSummary` (typed) which the parent injects as a synthesized assistant message.

### Brief format

```rust
pub struct SubagentBrief {
    pub kind: SubagentKind,           // Researcher / CodeReviewer / Verifier / DocWriter / Custom
    pub goal: String,                 // single-sentence goal
    pub context: BriefContext,        // structured pointers, not raw text
    pub deliverable: DeliverableSpec, // shape of expected SubagentSummary
    pub budget: BudgetCaps,           // max tokens, max wall-clock, max tool calls
}

pub struct BriefContext {
    pub files: Vec<PathBuf>,          // not contents — let subagent Read
    pub episodes: Vec<EpisodeId>,     // memory pointers
    pub artifacts: Vec<ArtifactId>,
    pub user_intent: String,
}
```

The structured `BriefContext` (pointers, not contents) is the discipline that keeps the subagent's window fresh — it Reads what it needs.

### Return shape

```rust
pub struct SubagentSummary {
    pub kind: SubagentKind,
    pub status: SubagentStatus,       // Success / PartialSuccess / Failed
    pub message: String,              // single coherent message for the parent to display
    pub deliverables: Vec<Deliverable>, // typed: Findings, Artifact, Citations, etc.
    pub usage: UsageReport,           // tokens, wall-clock, tool calls
}
```

### Concurrency caps

- **Per-session cap**: default 4 simultaneous subagents per parent session (configurable in settings).
- **Global cap**: default 8 simultaneous subagents across all sessions in the workspace.
- Excess spawns queue with FIFO ordering; UI shows queued state.
- A subagent's tool calls do **not** count against the parent's quota; budgets are enforced inside the subagent.

### UI representation

Subagents render in chat as collapsible **pills**: `[Researcher · 12s · 8.4k tok · ✓]`. Click expands to show the subagent's intermediate turns (read-only). This matches Claude Code's task pill pattern (see `/Users/tindang/workspaces/tind-repo/claude-code/tasks/pillLabel.ts`) but adds a phase ribbon underneath.

### Failure isolation

Subagent failure (panic, model error, budget exceeded) does **not** crash the parent. The parent receives `SubagentSummary { status: Failed, message: "<error>" }` and Reflect can decide to retry or proceed.



---

## 13. MCP Integration

### External MCP clients (consume servers)

`crates/helios-mcp` ships clients for three transports in v1.0:

- **stdio** — process-spawned MCP servers (today's pattern). Already shipped in v0.1.0-alpha.
- **HTTP/SSE** — remote MCP servers over HTTP with SSE for streaming events.
- **OAuth-protected HTTP** — same as above but with OAuth 2.0 device flow for auth (browser-redirect handled by Tauri shell open).

Configuration in `<proj>/.helios/mcp/servers.json` (project-scoped) and `~/.helios/mcp/servers.json` (user-scoped):

```json
{
  "servers": [
    { "name": "github", "transport": "http", "url": "https://api.github.com/mcp", "auth": { "kind": "oauth", "scope": "repo" } },
    { "name": "filesystem", "transport": "stdio", "command": "npx", "args": ["@modelcontextprotocol/server-filesystem", "/path"] }
  ]
}
```

External MCP servers' tools are exposed in the engine's `ToolRegistry` with namespace `mcp:<server-name>:<tool-name>` so they don't collide with builtin tools.

### In-process MCP servers (Helios-side)

Three in-process MCP servers ship in v1.0 — exposed both internally (engine consumes them as tools) and externally (other MCP clients can connect to Helios). Crate: `crates/helios-mcp-servers`.

| Server | Tools | Purpose |
|--------|-------|---------|
| **artifact** | `artifact_create`, `artifact_update`, `artifact_get`, `artifact_list_versions`, `artifact_diff`, `artifact_delete` | Lets external IDEs/agents manipulate artifacts in a Helios project. |
| **session** | `session_list`, `session_resume`, `session_fork`, `session_export`, `session_search` | Lets external tools inspect and manage sessions. |
| **memory** | `memory_recall`, `memory_remember`, `memory_forget`, `memory_scratchpad_read`, `memory_scratchpad_write` | Lets external agents read/write Lunaris memory in this project. |

These servers expose Helios's primitives via the MCP protocol so the same tooling that powers the Studio can be driven from external IDEs (VS Code MCP plugin), CI bots, or other agents. **This is the IDE-extension story without writing IDE extensions.**

### Auth + permission

External MCP server actions go through the same approval/permission cascade as builtin tools: 3-tier HITL (AUTO / DEFAULT / CRITICAL). User can pin a server to AUTO per-project.

### Lifecycle

External servers spawn lazily on first tool call; idle for > 5 min → graceful shutdown. Health check via MCP `ping` per 30 s; on failure, emit `McpServerDown` event and route to in-app notifications.



---

## 14. Settings & Persistence

### Cascade

Lowest-precedence to highest:

1. **User** — `~/.helios/settings.json` (JSON, claude-code parity for the user-level file).
2. **Project tracked** — `<proj>/.helios/settings.toml` (TOML, git-tracked, the team's shared settings).
3. **Project local** — `<proj>/.helios/.local.toml` (TOML, gitignored, machine-local — different keychain refs per machine).
4. **Session** — in-memory overrides set via composer (`/model`, `/output-style <name>`).

Each layer is parsed and merged; later layers shallow-override earlier on a per-key basis.

### `~/.helios/settings.json`

```json
{
  "default_provider": "anthropic",
  "default_model": "claude-opus-4-7",
  "two_tier": { "planner": "claude-opus-4-7", "executor": "claude-haiku-4-5" },
  "phase_overrides": {},
  "fallback_chain": ["claude-haiku-4-5", "ollama:llama3.1"],
  "cost_warn_threshold_usd": 5.0,
  "cost_hard_cap_usd": 25.0,
  "watchdog_idle_secs": 45,
  "subagent_concurrency_per_session": 4,
  "subagent_concurrency_global": 8,
  "telemetry": { "enabled": true, "endpoint": "https://otel.helios.dev" },
  "ui": { "theme": "warm-dark", "font_size": "default", "reduced_motion": false }
}
```

### `<proj>/.helios/settings.toml`

```toml
[project]
name = "helios-studio"
default_branch = "main"

[providers]
default = "anthropic"
phase_overrides = { plan = "claude-opus-4-7", act = "claude-haiku-4-5" }

[memory]
enabled_recipes = ["scratchpad", "episodic", "digest", "artifact_history", "project_knowledge"]
recall_max_episodes = 12

[verifier]
default = "test_runner"
test_command = "cargo test --workspace"

[hooks]
pre_tool_use_blocking = true

[ui]
sidebar_default = "agent"   # or "files"
```

### `<proj>/.helios/.local.toml`

```toml
[providers]
anthropic_keychain_ref = "helios.proj.helios-studio.anthropic"
ollama_endpoint = "http://localhost:11434"

[paths]
sandbox_workdir = "/tmp/helios-sandbox-tin"
```

### Secrets in keychain

- All API keys via `tauri-plugin-keychain` (macOS Keychain, Linux Secret Service, Windows Credential Manager).
- Settings store only the `*_keychain_ref` string; never the secret.
- On settings export (e.g., for support), keychain refs are redacted.

### Sync

- **Project sync** is the user's existing git remote on the project. `<proj>/.helios/` is git-tracked except `.local.toml` and `.cache/`. Multi-machine sync is "git pull".
- **User sync** (v1.1) is optional: user configures a Git remote for `~/.helios/` (excluding keychain refs). Can be a private GitHub repo, a self-hosted Gitea, or any HTTPS+SSH git remote.
- **No Helios-hosted cloud in v1.x.** This preserves the local-first BYOK posture.

### HELIOS.md hierarchy (claude-code parity)

A separate concern from settings: `HELIOS.md` is loaded as system-prompt context. Composition order (last wins on duplicate keys):

1. `/etc/helios/HELIOS.md` (enterprise/global)
2. `~/.helios/HELIOS.md` (user)
3. `<proj>/HELIOS.md` (project root, git-tracked)
4. `<proj>/<subdir>/HELIOS.md` (subdirectory-conditional via tree walk + `paths:` frontmatter glob)
5. Lunaris consolidated facts (live consolidation pipeline output) — **the 7th layer**, dynamic.

This is preserved from existing engine work (`crates/helios-engine/src/helios_md.rs`); the unification adds layer (5) explicit acknowledgment as the live link to memory.



---

## 15. UI Architecture

> **Design Source**: This section summarizes the UI architecture; the full per-component contract, token system, accessibility gates, motion ladder, and Mermaid flow catalog for WF-01..WF-30 live in **`.planning/UI-SPEC.md`**.
>
> **Implementation stack (v1.0)**: shadcn/ui + Tailwind CSS, with CSS custom properties (`--helios-*`) as ground truth and Tailwind aliases consuming them. Radix primitives (Tooltip, Popover, ScrollArea, Command) where shadcn doesn't fit. lucide-react icons. Vaul for mobile sheets. See UI-SPEC.md §2 Design Tokens and §6 Component Matrix.
>
> **Conflict rule**: when this section and `.planning/UI-design.pen` (visual canon) disagree, `.pen` wins for visual decisions; this section wins for behavioral contracts (events, IPC, performance gates). Conflicts are logged in UI-SPEC.md §8 Reconciliation.

### Layout (three-pane + collapsible)

```
┌────────────┬───────────────────────────────┬────────────────────────────┐
│            │                               │                            │
│  Sidebar   │           ChatView            │      ArtifactPane          │
│  (toggle:  │  (composer + message stream)  │  (renderer + version       │
│   Agent or │                               │   timeline + diff)         │
│   Files)   │                               │                            │
│            │                               │                            │
└────────────┴───────────────────────────────┴────────────────────────────┘
                            ↑
                    Bottom: phase ribbon, cost ticker, kill switch (always visible)
```

Three resizable panes. ArtifactPane collapses to a tab strip when no artifact is open. Sidebar collapses to icon-only at narrow widths.

### Sidebar — toggle between Agent and Files

**Single sidebar, two modes** controlled by a tab strip at top. Cmd+\\ toggles. Default mode persisted per-project in `settings.toml`.

**Agent mode** (default for v1.0):
- Sessions list (current project) with last-active and unread indicators.
- Active subagents (live, with phase ribbons and budget bars).
- Active Plan tree (current session) — collapsible plan-node tree.
- Todos (from `TodoWrite` tool calls within sessions).
- Skill activations / output style.

**Files mode** (IDE-style):
- Project file tree (respects `.gitignore`, `.heliosignore`).
- Artifacts tree (under `<proj>/.helios/artifacts/`, grouped by kind).
- Search bar (filename + content via tree-sitter semantic chunks).
- Right-click → reveal in OS, copy path, open in editor, "Reference in chat" (drops `@<path>` into composer).

### ChatView

Component tree (React 19 + Zustand):

```
<ChatView>
  <SessionHeader>      // model picker, output style picker, cost, kill
  <PhaseRibbon>        // current phase indicator (sticky when active)
  <MessageList>
    <MessageBlock>     // per turn (assistant / user / subagent / tool)
      <ContentBlockRenderer>  // multi-kind: text | tool-card | thinking | artifact-ref | citation-chip
      <ToolCard>       // kind-aware: bash result, edit diff, mcp call, ...
      <SubagentPill>   // collapsible
      <ApprovalOverlay> // 3-tier HITL when triggered
    </MessageBlock>
  </MessageList>
  <Composer>           // textarea + slash menu + @-mention menu + attach + model picker
</ChatView>
```

14 SSE event types + 3 artifact events drive rendering (carry-over from existing v1.0 plan; see Helios_blueprint_v1.0.md §5). Streaming chunks coalesce per frame for ≥ 40 fps.

### ArtifactPane

```
<ArtifactPane>
  <TabStrip>           // open artifacts, drag to reorder, x to close
  <Toolbar>            // Preview | Code toggle, Edit-mode toggle, Diff button, Export menu, Detach window
  <RendererSwitch>     // by artifact.kind → Markdown / Code / DOCX / XLSX / PPTX / PDF / Mermaid / SVG / Notebook
  <VersionTimeline>    // horizontal scrubber: dots per MVCC version, hover for diff stats, click to load
  <DiffOverlay>        // when invoked: side-by-side or inline; per-hunk accept/reject; surgical-regen actions
</ArtifactPane>
```

### MemoryPanel (slide-in overlay)

Triggered by clicking a citation chip or via Cmd+M. Shows:

- Origin: which session / Episode / artifact version, with HLC timestamp.
- Surrounding context (3 turns before, 3 after).
- "Jump to source" button (opens the source session read-only).
- "Forget this" button (Lunaris `forget` with undo-toast).
- Recipe metadata (which recipe surfaced this, confidence, decay).

### Design system

Carry-over from existing design brief (preserves wedge of "warm collaborator, not cool tool"):

- **Type:** Geist Sans (UI body), Geist Mono (code), Fraunces (editorial moments).
- **Color:** Warm-dark default. `--bg-deep #0F0E0D`, `--accent #E8833A` (burnt amber), `--bg-elevated #1A1816`. Light mode ships day-one.
- **Spacing:** 4 px grid.
- **Tokens via Tailwind v4 `@theme` directive** with OKLCH color space.
- **Components:** shadcn/ui primitives + Radix; custom Helios atoms for ChatView and ArtifactPane.
- **Motion:** `prefers-reduced-motion` respected throughout. Default motion is restrained — fades, micro-springs, no parallax.

### Accessibility

WCAG 2.1 AA target. Full keyboard navigation (Cmd+K palette, Tab traversal of all interactive elements). ARIA labels on every interactive primitive. Screen-reader-friendly streaming announcements (debounced live region). Focus-visible rings honoring theme.

### Performance budgets

- Time-to-first-token p50 ≤ **800 ms**.
- Artifact pane open p50 ≤ **150 ms**.
- Streaming ≥ **40 fps**.
- Cold start p50 ≤ **1.5 s**.
- Binary size ≤ **100 MB** including engine + Lunaris + embedded WebView.



---

## 16. Streaming & Event Model

### Engine event taxonomy

```rust
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EngineEvent {
    // Session
    SessionStart { session_id: SessionId, conversation_id: ConversationId, project: PathBuf },
    SessionEnd { session_id: SessionId, status: SessionStatus },

    // Phases
    PhaseStart { phase: Phase, session_id: SessionId },
    PhaseComplete { phase: Phase, session_id: SessionId, summary: PhaseSummary },

    // Streaming
    TokenChunk { session_id: SessionId, content: String, model: ModelId },
    AssistantMessage { session_id: SessionId, message_id: MessageId, content: AssistantContent },

    // Tools
    ToolDispatch { tool_id: ToolId, args: serde_json::Value, dispatch_id: DispatchId },
    ToolResult { dispatch_id: DispatchId, result: ToolResult },

    // Artifacts
    ArtifactCreated { artifact_id: ArtifactId, snapshot: ArtifactSnapshot },
    ArtifactUpdated { artifact_id: ArtifactId, snapshot: ArtifactSnapshot, diff_stats: DiffStats },
    ArtifactDeleted { artifact_id: ArtifactId },

    // Memory
    MemoryRecalled { episode_ids: Vec<EpisodeId>, recipe: RecipeKind, score: f32 },
    MemoryWritten { episode_id: EpisodeId, recipe: RecipeKind },

    // Subagents
    SubagentSpawned { parent_id: SessionId, child_id: SessionId, kind: SubagentKind },
    SubagentSummary { parent_id: SessionId, child_id: SessionId, summary: SubagentSummary },

    // Approvals
    ApprovalRequest { dispatch_id: DispatchId, tier: ApprovalTier, action: PendingAction },
    ApprovalResolved { dispatch_id: DispatchId, decision: ApprovalDecision },

    // Verifier
    VerifyReport { session_id: SessionId, report: VerifyReport },

    // Cost / health
    CostUpdate { session_id: SessionId, usage: UsageReport },
    StreamStalled { session_id: SessionId, idle_secs: u64 },

    // Errors
    Error { session_id: SessionId, error: HeliosErrorReport },
    Cancelled { session_id: SessionId, reason: CancelReason },
}
```

This is the canonical taxonomy; the existing `StudioEvent` (frontend-side) is a projection of this with grouping for UI ergonomics.

### Tauri `Channel<StudioEvent>`

`studio/src-tauri/src/ipc/` translates `EngineEvent` → `StudioEvent`. The translation is one-to-many for a few events (a `PhaseComplete` may emit a `PhaseGroupRender` to bring grouped events into a UI block). All translation is pure (no I/O) and lives in `services/event_bridge.rs`.

### Smooth streaming

- Engine emits raw `TokenChunk`s as they arrive from the model.
- The bridge coalesces chunks per 16 ms frame (60 fps target; 40 fps minimum), bundling them into a single `StudioEvent::TokenBatch { content: String }`.
- Frontend `Zustand` message-store appends to the active assistant message; rendering stays at 60 fps via React 19 transitions.
- Backpressure: bounded broadcast (1024 events). Overflow drops `TokenChunk` only; never plan / verify / artifact events.

### Smart-prompt assembly (per-phase)

For each phase, the engine assembles a prompt with these fixed slots:

```
[ system ] = HELIOS.md hierarchy + output-style addendum + skill activation prompt + phase contract
[ memory ] = pinned scratchpad + recall results + ProjectKnowledge facts (within token budget)
[ history ] = window per compaction policy
[ user ]   = current user prompt (or subagent brief, or schedule task spec, or reflect input)
[ tools ]  = tool registry slice (capabilities + descriptions)
```

The `[ memory ]` slot is the lever per task type:

- Conversation: full pinned scratchpad + last `VerifyReport` + last 5 turns + RRF-recalled memory.
- Schedule (v1.1): pinned scratchpad (read-only) + project HELIOS.md + task-specific recipe pulls.
- Subagent: subagent's own scratchpad + scoped recipes per kind.
- Long-running Act: pinned scratchpad + plan node + last `VerifyReport` + last 3 tool outputs.

### Compaction triggers (event-driven)

```
EngineEvent::TokenChunk → CostTracker → ContextBudget → if context > threshold → emit Compact { policy: <task_type> }
```

The Compact event spawns a side task that reads the conversation digest range, runs the planner (cheaper model: Haiku) to summarize, writes a `ConversationDigest` Episode via Lunaris, and updates the in-memory window. UI shows a non-blocking toast: "Compacted 12 turns into a digest."

### Persistence

The Moon writer subscribes to the same event bus and persists every event into Lunaris as Episodes. This makes the **persistent log identical to the live event stream** — a session can be replayed byte-for-byte from the Episode log. Foundation for v1.1 schedules and v1.2 compute-use replay.



---

## 17. Background Runtime (v1.1 preview)

_v1.1 only — included here so v1.0 architecture decisions don't paint v1.1 into a corner._

### Sidecar daemon (`helios-daemon`)

A separate Tauri sidecar binary (Rust, single tokio runtime) that:

- Survives Studio close. Auto-launches as a login item on first install (user opt-out).
- Hosts: scheduler (cron + on-event), Telegram bridge, memory consolidation, MCP server lifecycle for long-lived servers.
- Exposes a local IPC endpoint (Unix socket on macOS/Linux, Named Pipe on Windows) at `~/.helios/daemon.sock`.
- Studio UI talks to it over the same `EngineEvent` taxonomy.
- Runs the engine in **headless mode** when executing scheduled tasks; results are persisted to Moon and surfaced as notifications when Studio comes online.

Daemon and Studio share `~/.helios/` (user state) and project `<proj>/.helios/` (per-project state). Locking via Lunaris's HLC + Moon's MVCC; no double-write hazards.

### Scheduled tasks

User defines a schedule in the chat composer or settings:

```toml
[[schedule]]
id = "weekly-digest"
cron = "0 9 * * MON"
project = "/Users/tindang/workspaces/helios"
task = "Summarize last week's commits and active artifacts; write digest artifact"
context_policy = "schedule"   # see compaction policies §7
notify = "telegram"
```

Each fire spawns a fresh Session in the daemon, runs Plan→Act→Verify→Reflect with **schedule** compaction (no chat history; only task spec + scratchpad of owner conversation read-only + recipes), produces an artifact or notification. Approval gating per-tool still applies; CRITICAL-tier actions queue for the user to approve when next online.

### Telegram bridge

- BYO bot token in user settings (encrypted, OS keychain).
- Daemon polls Telegram (long-poll), routes user messages to the project's "primary" Telegram-enabled session.
- Outbound: notifications, schedule results, approval prompts.
- Approval prompts inline in Telegram with `Approve` / `Deny` inline keyboard buttons.
- Per-message rate limit + abuse protection.

### Why a daemon, not a hosted service

Local-first, BYOK, no auth/billing burden, no SRE. Trade-off: scheduled tasks only run when the user's machine is online — explicit limitation surfaced in UI.



---

## 18. Computer Use (v1.2 preview)

_v1.2 only — high-level shape so v1.0/v1.1 decisions remain compatible._

### Surfaces

Two tracks ship together:

1. **Browser automation** via Playwright/CDP backend, preferred when target is a webpage. Lower permission cost, deterministic.
2. **Native screen+input automation** via macOS Accessibility + Screen Recording (or X11/Wayland on Linux) for native apps.

A computer-use tool router picks track based on target hint (URL → browser; app name → native).

### Permissions and tiers

Apps tiered by safety:

- **full**: third-party productivity apps (Maps, Notes, Calendar) — full screen + input.
- **click**: Terminals + IDEs — visible + left-click only; no typing, no right-click.
- **read**: browsers — visible only; clicks blocked. (Use browser-automation track instead.)
- **block**: financial apps — never automate.

User explicitly grants per-app permission via macOS System Settings; Helios surfaces a guided flow.

### Recording + replay

User can record an action sequence in Studio; daemon stores the trace; agent replays with parameters. Trace stored as Episode in Lunaris (so it survives sessions and is shareable across projects).

### Approval gating

CRITICAL tier for any action that types into a non-Helios-owned app. AUTO tier configurable per-app for trusted automations.

### Out of scope for v1.2

- Cross-machine driving.
- Mobile device control.
- Vision-only inference (Helios uses target accessibility metadata first; pixels-only as fallback).



---

## 19. Reconciliation (drift vs existing trio)

This document supersedes the v1.0 trio. The trio remains useful for design rationale and persona narratives, but the source-of-truth for scope and architecture is this blueprint.

### Material drift vs `Helios_PRD_v1.0.md`

| PRD §  | What it said | What this blueprint says |
|--------|--------------|---------------------------|
| §4 Scope: skills v1.1 | Skills, agent mentions, slash-command-defined | **Full skills surface in v1.0** (project + user). |
| §4 Scope: scheduled tasks | Not present | **Promoted to v1.1** with sidecar daemon. |
| §4 Scope: cloud sync | Implicit via "web shell deferred" | **Explicit: project sync via user Git remote in v1.0**, user `~/.helios/` sync v1.1. |
| §4.4 Won't build: computer use | Won't build | **v1.2.** |
| §8 Functional reqs: AST | Absent | **§10 — tree-sitter, 10 langs + Markdown text-tree.** |
| §8 Functional reqs: office files | DOCX/XLSX/PPTX absent or vague | **§9 — DOCX/XLSX/PPTX read + structured edit; PDF read.** |
| §8 Auth | Discussed | **No auth in v1.x; local-first BYOK only.** |

### Material drift vs `Helios_blueprint_v1.0.md`

| Blueprint §  | What it said | What this blueprint says |
|--------------|--------------|---------------------------|
| §2 Workspace layout | Studio nested, no explicit `.helios/` per project | **Codex-style: project = folder; `.helios/` inside the project root with full subdir tree.** |
| §3 Session-with-artifacts | Single Session abstraction | **Preserved**, plus subagents = nested Sessions on own tasks; agent-per-thread is explicit. |
| §7 Skills | "skill catalog for v1" — light shape | **Full claude-code parity surface (skills + commands + agents + subagents + hooks + plugins + output styles + marketplace).** |
| §8 MCP | In-process + external | **Preserved**, plus explicit external transports (stdio + HTTP + OAuth) and 3 in-process servers (artifact, session, memory). |
| §9 Memory UI | Citations | **Preserved + jump-to-source overlay + recipe-aware metadata + 11 recipes designed.** |
| Code intel | Absent | **Added §10.** |
| VCS | Absent / implicit | **gitoxide-native artifact MVCC, project Git introspection.** |

### Material drift vs `Helios_design_v1.0.md`

The design brief (typography, color, motion, three-pane layout) is preserved verbatim where it doesn't conflict. The drift:

| Design §  | What it said | What this blueprint says |
|-----------|--------------|---------------------------|
| §3 Sidebar | Single-mode | **Two-mode toggle: Agent / Files (Cmd+\\).** |
| §6 Memory | Citation chips | **Preserved + recipe-aware metadata.** |
| §7a Desktop brief | Tauri 2 | **Preserved + embedded engine, no IPC for tool calls.** |
| §7b Web brief | Next.js shell | **Removed for v1.x** (web shell is post-v2 per current scope). |

### Stale claims now retracted

- "Skills, agent mentions, slash commands deferred to v1.1" — **retracted**, all in v1.0.
- "Computer use post-v1" — **specified as v1.2**, no longer hand-wavy.
- "Memory recipes: just HeliosScratchpad" — **retracted**, 11 designed, 5 ship in v1.0.
- "Cloud sync via Helios-hosted infra" (implied in some drafts) — **retracted**, sync is user-owned Git remote.

### What still holds verbatim

- Plan → Act → Verify → Reflect loop is mandatory.
- Two-tier model orchestration is default.
- LunarisPort is the default MemoryPort.
- microsandbox is the Day-0 sandbox; LocalPtySandbox is dev-only fallback.
- Performance budgets (TTFT 800 ms, artifact 150 ms, streaming 40 fps, cold 1.5 s, binary 100 MB).
- Engine crates already shipped (helios-core/-memory/-provider/-tools/-engine/-sandbox/-mcp/-eval/-cli/-tui/-sdk-py).



---

## 20. Open Questions

Items where the project lead's confidence is below 0.85 and Codex is invited to push back or pick.

1. **DOCX/XLSX/PPTX edit fidelity target.** Set at ≥ 95% / ≥ 90% / ≥ 80% round-trip respectively. The right metric here may be "what user expectations does it set" rather than a hard percentage; OOXML round-trip without losing track-changes/charts/animations is genuinely hard. Possible alternative: ship as **read + AI-mediated structured edit** (agent re-emits a fresh document from a structural plan, never round-tripping the original bytes) — simpler, lower fidelity claim, matches what users actually experience.

2. **Marketplace registry topology.** v1.0 lists "browse-only via curated GitHub repo as static seed". Two paths for v1.1: (a) keep it git-native (registry is just a repo with a manifest); (b) build a real registry service (search, ratings, telemetry). The git-native path is locked-in here; Codex should challenge if signing/discovery suffer.

3. **gitoxide vs shell-out for project introspection.** Artifact MVCC is locked to gitoxide (in-process, deterministic). But for **user's project repo introspection** (diff against base, blame, log), shelling out to git CLI may produce more predictable output for users who use complex git config (worktrees, sparse checkouts, LFS). Open question: introspection-only path uses CLI? Or stays in gitoxide too?

4. **Subagent parallelism cap defaults.** Per-session 4 / global 8 are guesses. Real bound depends on provider rate limits and user wallet — surface as setting and don't pretend defaults are scientific.

5. **Compaction summarizer model selection.** Spec says "use Haiku to summarize for cost". A small local Ollama model could do this without burning hosted tokens. Open question: should compaction default to a local model when one is configured?

6. **Tree-sitter Markdown vs CommonMark for diff.** Markdown ASTs across grammars vary. Text-tree should be `tree-sitter-markdown` or pulldown-cmark? The §10 lock chose tree-sitter for uniformity; Codex may push for pulldown-cmark + tree-sitter hybrid.

7. **Daemon auto-launch.** v1.1 says "auto-launches as a login item". Some users will hate this. Default opt-in vs opt-out; macOS LaunchAgent vs login item distinction; Linux systemd user unit vs autostart desktop file. To resolve in v1.1 phase planning.

8. **`.helios/artifacts/.git/` vs flat versioned blobs.** Spawning a separate gitoxide repo per project artifacts directory is clean conceptually; could also store version history in Moon directly (no on-disk gitoxide repo). On-disk gitoxide gives users a "I can `git log` my AI artifacts in vanilla git" power-user move; Moon-only is simpler. Locked to gitoxide here for the power-user wedge — Codex should validate.

9. **Pyodide binary footprint.** Pyodide's WASM bundle is large (~10 MB compressed) and pushes against the 100 MB binary cap. May need to make Pyodide a lazy download on first .ipynb run. Open question: ship-with vs lazy-fetch?

10. **HELIOS.md vs project-tracked `settings.toml` drift.** Both are "project-level config the team shares". HELIOS.md is for *agent context*, settings.toml is for *engine config*. The boundary is clean today but will blur as features grow (e.g., should the schedule definitions live in settings.toml or HELIOS.md?). Recommend codifying the rule: "if the agent reads it as guidance, HELIOS.md; if the engine reads it as config, settings.toml."



---

## 21. Appendix

### A. Crate manifest (v1.0)

| Crate | Status | Role | Layer |
|-------|--------|------|-------|
| `helios-core` | Existing | Domain types, `Session<S>`, traits, `EngineEvent` | Pure |
| `helios-memory` | Existing, extend | LunarisPort + new recipes (5 in v1.0) | Adapter |
| `helios-provider` | Existing, extend | Anthropic + OpenAI + Gemini + Ollama (partial) + vLLM + OpenAI-compat + TwoTierModel | Adapter |
| `helios-tools` | Existing, extend | Read/Write/Edit/Grep/Bash + Verifier + new: ArtifactCreate/Update/Get + DocxRead/Write + XlsxRead/Write + PptxRead/Write + PdfExtract + IpynbRun | Adapter |
| `helios-engine` | Existing, extend | Loop + dispatch + watchdog + subagent + hooks + policy + helios_md + verify_phase | Core orchestration |
| `helios-sandbox` | Existing | microsandbox + LocalPtySandbox | Adapter |
| `helios-mcp` | Existing, extend | external MCP clients: stdio + HTTP + OAuth | Adapter |
| `helios-mcp-servers` | NEW v1.0 | in-process MCP servers: artifact, session, memory | Adapter |
| `helios-treesitter` | NEW v1.0 | tree-sitter facade for 10 langs + Markdown text-tree, AST diff, semantic chunks | Adapter |
| `helios-vcs` | NEW v1.0 | gitoxide facade — artifact MVCC, project repo introspection | Adapter |
| `helios-skill` | NEW v1.0 | skill loader, frontmatter parser, model-invoked dispatcher | Extensibility |
| `helios-extensibility` | NEW v1.0 | slash commands + agents + hooks + plugins + output-styles loader | Extensibility |
| `helios-eval` | Existing | Benchmark harness | Application |
| `helios-cli` | Existing | Headless CLI | Application |
| `helios-tui` | Existing | ratatui TUI | Application |
| `helios-sdk-py` | Existing | PyO3 bindings | Application |
| `studio/src-tauri` | Existing, extend | Tauri 2 backend | Application |
| `studio/src-ui` | Existing, extend | React 19 + Zustand + Vite | Application |
| `xtask` | Existing | layer-check, build helpers | Tooling |
| `helios-daemon` | NEW v1.1 | Sidecar daemon for schedules + Telegram | Application |

### B. File layout cheat sheet (project)

```
<project-root>/
├── (user code, owned by user — Helios respects)
├── HELIOS.md                              # project context (git-tracked)
├── .helios/
│   ├── settings.toml                      # project settings (git-tracked)
│   ├── .local.toml                        # machine-local (gitignored)
│   ├── sessions/<session-id>.json         # session manifests
│   ├── sessions/<session-id>.events.jsonl # event mirror (gitignored)
│   ├── scratchpads/<conversation-id>.md   # signature feature
│   ├── memory/episodic.idx                # local index hint
│   ├── skills/<name>/SKILL.md
│   ├── commands/<name>.md
│   ├── agents/<name>.md
│   ├── hooks/hooks.json
│   ├── plugins/<name>/plugin.toml
│   ├── output-styles/<name>.md
│   ├── artifacts/.git/                    # gitoxide repo (gitignored)
│   ├── artifacts/<artifact-id>/current.<ext>
│   ├── mcp/servers.json
│   └── .cache/                            # gitignored
├── ~/.helios/                             # user-scope mirror
│   ├── settings.json
│   ├── HELIOS.md
│   ├── recents.json
│   ├── skills/
│   ├── commands/
│   ├── agents/
│   ├── hooks/hooks.json
│   ├── plugins/
│   ├── output-styles/
│   ├── mcp/servers.json
│   └── daemon.sock                        # v1.1
```

### C. Glossary

| Term | Definition |
|------|------------|
| **Conversation** | The lineage of sessions sharing a `conversation_id`. Sessions can fork/resume; the conversation persists. |
| **Session** | A typestate `Session<S>` running on its own tokio task with its own event channel. The unit of "one chat run". |
| **Episode** | A bi-temporal Lunaris record. Every event is an Episode. |
| **Recipe** | A typed write/recall pattern over Lunaris. 11 designed, 5 ship in v1.0. |
| **Scratchpad** | The HeliosScratchpad recipe — per-conversation AI notes, signature feature. |
| **Artifact** | A versioned, MVCC-stored content blob (Markdown, code, DOCX, etc.). |
| **Plan node** | A unit of work emitted by the planner. Tree-shaped. |
| **Subagent** | A child Session<S> with its own scratchpad and tool slice, summarized back to parent. |
| **Skill** | A model-invoked Markdown file with frontmatter. Project + user scope. |
| **Hook** | A command-handler matched on engine event type (PreToolUse, PostToolUse, etc.). |
| **Verifier** | A trait whose impl gates the Verify phase. Default: TestRunnerVerifier. |
| **Workspace** | The Cargo workspace at the helios repo root. |
| **Project** | A folder on disk with `.helios/` inside. The user's unit of work. |
| **TwoTierModel** | `<Planner, Executor>` composition. Default: Opus + Haiku. |
| **EngineEvent** | The canonical event taxonomy (§16). |
| **StudioEvent** | The frontend-projected event (subset of EngineEvent + UI grouping). |

### D. Decision-log delta vs `PROJECT.md`

`PROJECT.md` (last updated 2026-04-25) lists 10 locked decisions and an "Out of Scope" matrix. This blueprint introduces 12 new locked decisions and re-classifies 6 entries from "Out of Scope (v1.0)" to "v1.0 in", "v1.1", or "v1.2". `PROJECT.md` should be updated after Codex review to reflect:

- **New locked decisions** (label D1–D12; cross-ref §2):
  - D1: v1.0 → v1.x ladder (re-laddered scope).
  - D2: Workspace primitive = Codex-style folder.
  - D3: Embedded engine in v1.0; sidecar daemon in v1.1.
  - D4: Full CC parity in v1.0 (skills, commands, agents, subagents, hooks, plugins, styles, marketplace).
  - D5: 11 recipes designed, 5 ship in v1.0.
  - D6: 4 task-type compaction policies.
  - D7: TwoTierModel + per-phase override + multi-provider.
  - D8: gitoxide-native artifact MVCC + Git-remote sync.
  - D9: Hybrid subagent invocation (auto + explicit).
  - D10: tree-sitter top-10 + Markdown text-tree; office files MD/code/PDF/DOCX/XLSX/PPTX/diagrams.
  - D11: 3-level settings cascade (user JSON / project TOML / local TOML).
  - D12: Event-based core, agent-per-thread.

- **PROJECT.md "Out of Scope" reclassifications:**
  - "Skills catalog & marketplace" — was v1.1 → **v1.0 (full surface)**.
  - "Agent mentions" — was v1.1 → **v1.0 (named agents + slash invocation)**.
  - "Computer use" — was v1.1+ → **v1.2**.
  - "Artifact share URLs" — stays out of v1.x.
  - "Plugin SDK" — MCP + plugin.toml is the v1.0 path; full SDK still v2.
  - "Ghost text in composer" — stays out of v1.x.

- **PROJECT.md "What This Is" stays accurate.** No drift in thesis or core value statement.

---

_End of unified blueprint. Total: 21 sections, ~1700 lines. Codex: please review. Open Questions in §20 are explicit invitations to push back._


