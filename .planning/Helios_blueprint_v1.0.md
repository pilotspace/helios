# Helios Artifact Studio — Blueprint

**Version:** 1.0 (implementation blueprint)
**Author:** Principal Rust Engineer + AI Harness Platform Architect
**Codename:** Helios Artifact Studio — the public product name stays TBD; this document uses the descriptive name.
**Audience:** Founding desktop-app engineering team, technical evaluators sizing the artifact-generation product, product leads deciding scope
**Integration posture:** Helios embedded directly as Tauri backend library (no sidecar), reusing PilotSpace's ChatView UX patterns where they earn their weight
**Companion docs:** `helios-blueprint.md` (the engine), `lunaris-blueprint.md` (the memory substrate), PilotSpace repo at `github.com/pilotspace/pilot-space` (the UX reference)

---

## § 0 — Executive summary

Helios Artifact Studio is a chat-first Tauri 2 desktop application that turns agent conversations into durable, editable, versioned artifacts — code, React components, HTML pages, SVG illustrations, Markdown documents, Mermaid diagrams, and Python notebooks — with the agent acting as the collaborator who generates, iterates on, and maintains them. It is the Claude.ai artifacts pattern, realized as a native desktop application, powered by the Helios agent harness, inheriting the ChatView surface patterns from PilotSpace.

**What this product is, in one paragraph.** The user types a message in a chat composer (the main view); the agent responds by generating an artifact — say, a React dashboard component, a database schema diagram, a marketing email, or a data visualization — which appears in a right-side artifact pane. The user iterates through continued conversation ("make the header sticky," "add a dark mode toggle," "explain the architecture"); the agent updates the artifact in place, creating a new version. Artifacts persist in Lunaris memory with bi-temporal MVCC, which means every version is retrievable, every state is replayable, and the user can time-travel to see what the artifact looked like at any past moment. Subagents can create artifacts in parallel, appearing as tabs in the artifact pane. MCP servers can read and write artifacts remotely, which means Claude Desktop or Cursor can consume them as tools. The app is cross-platform (macOS, Windows, Linux) and ships as a single ~90 MB binary with Helios and Lunaris embedded.

**Why chat-first is the right inversion.** PilotSpace is note-first — a block editor is the main canvas, ChatView is a side panel. That works for SDLC workflows where writing is primary and AI assists. For artifact generation, the polarity inverts: conversation is primary (the user explains what they want, critiques what they got, steers iteration) and the artifact is the output. Claude.ai proved this pattern empirically; we adopt it as an architectural commitment. The entire UI is organized around "what am I asking the agent to make" rather than "what am I writing with AI help."

**The three products in one, which is how the scope is tractable.** Helios Artifact Studio is three products fused into one interface, each worth shipping on its own: (1) a chat-first Helios desktop client competing with Claude Desktop and ChatGPT desktop, (2) an artifact generation and iteration tool competing with Claude.ai's artifact mode and Codeium's generate-a-component flow, (3) an MCP server exposing the artifact library to any agent consumer. The fusion is what makes it distinctive — none of the three products alone justifies a new desktop app, but the combination does.

**What we reuse from prior work.** Helios engine as an embedded Rust library carrying the entire agent loop, Lunaris memory with artifact versioning via MVCC, Moon storage, the typestate session machine, the stream-json wire protocol. From PilotSpace we reuse the ChatView event model (14 SSE event types, adapted to Tauri channels), the 24-skill catalog pattern (generalized to artifact-generation skills), the approval overlay UX, the task decomposition panel, the slash command menu, agent mention system, human-in-the-loop permission tiers (AUTO/DEFAULT/CRITICAL), TipTap for Markdown artifact editing, session resume/fork mechanics. What we drop: Next.js frontend (Tauri uses Vite directly), FastAPI Python backend (Helios is native Rust), Yjs collaboration for v1 (defer multi-user editing), the note canvas as primary surface, PostgreSQL as required infrastructure (Moon-embedded is default; Postgres optional).

**What's distinctly new versus both reference products.** Artifacts as first-class Lunaris Episodes with bi-temporal replay — every artifact version is MVCC-stored and retrievable at any past timestamp. Artifacts as MCP surfaces — any MCP-aware agent can read and update artifacts from the Studio via `mcp__helios__artifact.get/update`. Parallel subagent artifacts — supervisor agent tasks three subagents in parallel, each produces one artifact, the pane renders them as tabs for comparison. Cross-session artifact memory — Lunaris's consolidation worker promotes highly-activated artifacts to Facts, surfacing them across future sessions ("you made a similar component two weeks ago; here it is"). Time-travel replay of iteration history — scrub through the agent's working on an artifact and see the intermediate states.

**Target audience and positioning.** The primary user is a senior engineer or designer who wants a local-first, BYOK, high-feature-depth tool for conversational artifact creation — someone who has outgrown Claude.ai's web interface and wants desktop-class responsiveness, larger artifact views, local model options (Ollama, vLLM), full MCP integration, and control over their memory. Secondary user is a power user of Claude Code or Cursor who wants a graphical companion for non-code artifacts (diagrams, documents, data visualizations) that those terminal-first tools don't prioritize.

**Length note.** This blueprint runs ~90 pages rendered. Read by section; §1 through §3 is foundation every engineer reads; §4 through §9 is feature-specific; §10 through §12 is cross-cutting concerns and release planning. Engineering-ready Rust and TypeScript snippets throughout, with explicit reuse callouts to `helios-blueprint.md` sections and PilotSpace source paths.

---

## § 1 — Stack overview

### 1.1 The runtime picture

```
┌───────────────────────────────────────────────────────────────────────────┐
│             HELIOS ARTIFACT STUDIO (one binary, ~90 MB)                   │
│                                                                           │
│  ┌─────────────────────────────────────────────────────────────────────┐ │
│  │                        FRONTEND (WebView)                           │ │
│  │  React 19 + Zustand + TanStack Query + Tailwind + Shadcn            │ │
│  │                                                                     │ │
│  │  MAIN: <ChatView>  ←─── chat composer is primary surface            │ │
│  │  RIGHT: <ArtifactPane> ←─── artifact tabs, renderers, versioning   │ │
│  │  LEFT: <SessionSidebar> ←── sessions, skills, recent artifacts     │ │
│  └─────────────────────────┬───────────────────────────────────────────┘ │
│                            │ Tauri IPC                                   │
│                            │   invoke(cmd, args)  for commands           │
│                            │   Channel<AgentEvent> for streaming         │
│  ┌─────────────────────────▼───────────────────────────────────────────┐ │
│  │                      TAURI 2 BACKEND (Rust)                          │ │
│  │                                                                      │ │
│  │  AppState ── SessionManager ── ArtifactManager                       │ │
│  │      │            │                  │                               │ │
│  │      │            ▼                  ▼                               │ │
│  │      │  ┌──────────────────────────────────────────────┐            │ │
│  │      │  │         HELIOS EMBEDDED (library)            │            │ │
│  │      │  │  helios-engine + helios-tools-artifact       │            │ │
│  │      │  │  helios-hooks · helios-policy · helios-mcp   │            │ │
│  │      │  │  helios-memory → LunarisMemoryPort           │            │ │
│  │      │  └────────────────┬─────────────────────────────┘            │ │
│  │      │                   │                                          │ │
│  │      ▼                   ▼                                          │ │
│  │  SkillManager    LunarisEmbedded (in-process library)                │ │
│  │  McpHub                   │                                          │ │
│  │  ApprovalRouter           ▼                                          │ │
│  │                   Moon (embedded)                                    │ │
│  └───────────────────────────┬──────────────────────────────────────────┘ │
└─────────────────────────────│───────────────────────────────────────────┘
                              │
        ┌─────────────────────┼──────────────────────────────────┐
        ▼                     ▼                                  ▼
   Moon data dir         Model APIs                     MCP servers (stdio/HTTP)
   (~/Library/...)       (Anthropic, OpenAI,           (external GitHub,
                          Gemini, Ollama, …)            filesystem, databases)
```

Everything above the network line is one OS process. Helios runs inside the Tauri backend as a library dependency, not a sidecar subprocess. The frontend talks to the backend via Tauri's IPC (Channel for streaming, invoke for commands). Artifacts are stored in Lunaris Episodes with special metadata; the ArtifactManager service is a thin layer over Lunaris's `StoragePort`.

### 1.2 What we reuse from PilotSpace

This is a deliberate reuse table so the engineering team has a clear inheritance map. Every row is a specific design decision to port from PilotSpace (`github.com/pilotspace/pilot-space`) rather than re-derive. Sources cited by path.

| PilotSpace concept | Path | Why we reuse it | Adaptation for Helios Artifact Studio |
|---|---|---|---|
| ChatView SSE event taxonomy (14 types) | `frontend/src/features/ai/chatview/` | Hard-won: the 14 events (message_start, token_delta, tool_call, tool_result, approval_request, skill_invocation, subagent_spawn, thinking_start, thinking_delta, cost_update, …) cover every streaming scenario an agent produces. | Map 1:1 to Helios `WireEvent` variants via the `helios-wire` NDJSON codec. Add 3 new events: `artifact_created`, `artifact_updated`, `artifact_selected`. |
| Approval overlay (3-tier HITL: AUTO / DEFAULT / CRITICAL) | `frontend/src/features/ai/components/ApprovalOverlay.tsx` | The three-tier system with inline approval cards for DEFAULT and blocking modals for CRITICAL is the right UX for agents that touch shared state. | Port directly. AUTO tools (ArtifactRead, MemorySearch) bypass. DEFAULT tools (ArtifactCreate, ArtifactUpdate on existing) show inline card. CRITICAL tools (ArtifactDelete, ForgetMemory) show blocking modal with 5-min auto-reject timer. |
| Slash commands registry | `frontend/src/features/ai/chatview/components/SlashCommandMenu.tsx` + `backend/src/pilot_space/ai/skills/` | The 24-skill catalog pattern, each skill a YAML manifest with metadata + prompt fragment + tool bindings, is exactly how Claude Code's `/commands` work and is directly compatible. | Port the registry code. Replace domain-specific skills (issue extraction, PR review) with artifact-generation skills (component-designer, diagram-maker, email-drafter, code-refactor, data-visualizer, …). Ship 18 artifact-specific skills in v1. |
| Agent mentions (`@pr-review`, `@doc-generator`, `@ai-context`) | `frontend/src/features/ai/chatview/hooks/useAgentMentions.ts` | The `@agent-name` trigger pattern cleanly spawns named subagents with distinct system prompts and tool allowlists. | Port 1:1. In Helios this maps to Task tool calls with a `SubagentSpec` lookup. Ship 6 built-in mention agents: `@component-builder`, `@diagram-architect`, `@data-analyst`, `@doc-writer`, `@code-refactorer`, `@researcher`. |
| Task decomposition panel | `frontend/src/features/ai/components/TaskDecompositionPanel.tsx` | Live step-by-step progress tree for multi-turn agentic tasks. Users who've used this pattern don't go back to opaque streaming. | Port. Drive off Helios's subagent spawn events from `Task` tool. When artifact generation is multi-step (e.g., "build a full dashboard"), the panel shows the plan and marks steps complete. |
| Skill manifest format (YAML + SKILL.md) | `backend/src/pilot_space/ai/skills/*/skill.yaml` | Compatible with Anthropic's Agent Skills spec and Claude Code's `.claude/skills/` directory. Portable between tools. | Reuse format verbatim. Skills ship in `~/.helios/skills/` and can be imported from existing Claude Code installations. |
| Session resume/fork/history | `frontend/src/features/ai/chatview/components/SessionSidebar.tsx` + `backend/src/pilot_space/ai/sdk/sessions/` | Session persistence with resume by ID and fork at any turn is table stakes for agent workflows. | Port the UX directly. Backend is Helios's `session_resume` / `session_fork` commands from the blueprint's §4.2 command catalog. |
| BYOK model (workspace-level API keys, AES-256-GCM encrypted) | `backend/src/pilot_space/ai/providers/byok/` | Enterprise users require per-workspace key isolation. No AI cost pass-through. | Adapt: Helios Artifact Studio stores keys in OS keychain (macOS Keychain, Windows Credential Manager, Linux Secret Service) via `tauri-plugin-keychain`. Fallback to encrypted file with user-provided master password for keychain-unavailable systems. |
| PropertyBlock / rich-text editing for structured content | `frontend/src/features/notes/editor/PropertyBlock.tsx` (TipTap extension) | The block-based editor pattern is the gold standard for editable structured content. | Use TipTap for the **Markdown artifact renderer** specifically. Other artifact kinds use specialized renderers (Monaco for code, iframe for HTML/React, direct embed for SVG). |
| Ghost text pattern | `frontend/src/features/notes/ghost-text/` | 500ms debounced inline completions, Tab to accept. | **Defer to v1.1.** Adds scope without defining the product. The chat composer gets ghost-text in v1.1 once the core artifact flow stabilizes. |
| 5-layer clean architecture (Presentation → Application → Domain → Infrastructure → AI) | `backend/src/pilot_space/` | Sound layering for a large agent backend. | We **don't port this** because Helios already enforces layered architecture at the crate boundary (helios-core → helios-engine → helios-tools → …). The Tauri backend is a thin IPC layer over Helios; the layering concern is solved upstream. |
| 8 in-process MCP servers with 33 tools | `backend/src/pilot_space/ai/mcp/` | PilotSpace proves in-process MCP works at scale. | **Don't port the specific tools** (they're SDLC-domain); do port the in-process MCP pattern. Helios already has `helios-mcp` for this. Ship 3 in-process MCP servers in v1: `helios-memory`, `helios-artifact`, `helios-session`. |
| Next.js + React 19 + MobX + TanStack Query | `frontend/` | Next.js is wrong for Tauri (we don't have SSR). MobX is good but Zustand has simpler Tauri-friendly idioms. TanStack Query we keep. | Drop Next.js. Use Vite directly. Swap MobX for Zustand (lighter footprint, explicit IPC-event-to-store reducers). Keep TanStack Query for server-state-like data (session lists, plugin registry, MCP server list). |
| FastAPI Python backend | `backend/` | Wrong language and wrong process model for a Tauri app that embeds a Rust agent harness. | **Drop entirely.** Helios replaces it. No subprocess. |
| Yjs CRDT collaboration | `frontend/src/features/notes/yjs-provider.ts` | True peer-to-peer collab is a significant engineering investment. | **Defer to v2.** v1 is single-user. v2 adds collaborative artifacts via Yjs over WebRTC or a relay server. |

The reuse is deliberate and asymmetric: we adopt PilotSpace's **user-facing patterns** (ChatView, approval overlay, skills, slash commands) because they're the fruits of real user testing. We reject PilotSpace's **backend architecture** because Helios supersedes it with a better-engineered Rust substrate. This asymmetry is intentional.

### 1.3 What we reuse from Helios directly

The Helios engineering blueprint defined 15 crates and a specific architecture. We embed Helios as a workspace dependency and layer the Tauri app on top. The crates we import as-is:

| Crate | Purpose | Reuse level |
|---|---|---|
| `helios-core` | Domain types, traits, `Session<S>` typestate | 1:1, no changes |
| `helios-engine` | Agent loop, stream watchdog, dispatcher | 1:1, no changes |
| `helios-tools` | Built-in tools (Read, Write, Edit, Bash, Grep, Glob, Task) | 1:1, extended with artifact tools (§4) |
| `helios-hooks` | PreToolUse/PostToolUse hook engine | 1:1 |
| `helios-policy` | Five-layer permission cascade | 1:1, with UI approval routing |
| `helios-mcp` | MCP client + server | 1:1, with three new in-process servers (§7) |
| `helios-sandbox` | Tool execution sandboxing | 1:1 |
| `helios-wire` | NDJSON stream-json codec | 1:1, with 3 new `WireEvent` variants for artifacts |
| `helios-model` | Model provider adapters (Anthropic, OpenAI, Gemini, Ollama, …) | 1:1 |
| `helios-memory` | Lunaris adapter | 1:1, artifacts flow through `MemoryPort::project` as specially-tagged Episodes |

Crates we **don't import** or replace:
- `helios-tui` — we have a GUI instead. Keep for the CLI binary if ever shipped.
- `helios-cli` — the Tauri binary replaces it for this product. Helios CLI users who also want the Studio install separately.
- `helios-sdk-py` / `helios-sdk-ts` — not needed in the Tauri app; we import the Rust crates directly.
- `helios-cp` (control plane) — v1 is single-user desktop. v2 adds control-plane integration for enterprise deployments.

Crates we **add** to the workspace:
- `helios-tools-artifact` — the new built-in tool set for artifact operations (§4).
- `artifact-renderers` — Rust library exposing per-kind rendering infrastructure (mostly just validation; actual rendering is frontend).
- `skills-engine` — reused from the desktop blueprint (§8 of the desktop doc). Ports PilotSpace's skill pattern.
- `automation-engine` — optional in v1, enables scheduled artifact generation (e.g., "every Monday, generate a Mermaid diagram of the current repo structure").

### 1.4 Why Tauri 2 specifically

This project needs the Rust-native embedding. Electron would require a Node-IPC shim to Helios or running Helios as a subprocess, losing the architectural win. Wails (Go) would require porting Helios to Go or running it as a subprocess. Tauri uses Rust directly, supports the new Channel<T> streaming IPC, ships multi-platform with smaller binaries than Electron (~90 MB vs ~150 MB), and has a mature plugin ecosystem for keychain, deep links, auto-update, notifications, and dialogs.

The specific Tauri 2 features we rely on:
- **Channel<T>** for streaming agent events without the listener-churn bug emit/listen has.
- **Capability-based permissions** so the frontend can only call explicitly-declared backend commands.
- **Separate WebViewWindow** for artifact preview isolation (HTML/React artifacts run in a separate WebView with no access to the main app's IPC).
- **Plugin ecosystem**: tauri-plugin-keychain, tauri-plugin-updater, tauri-plugin-deep-link, tauri-plugin-dialog, tauri-plugin-fs, tauri-plugin-notification.

### 1.5 Why not build on PilotSpace directly

A tempting alternative: fork PilotSpace, replace its Python backend with Helios via subprocess, ship that as a web app or Electron wrapper. We reject this for concrete reasons:

**Language impedance.** PilotSpace's backend is Python; Helios is Rust. Running Helios as a subprocess of Python adds a JSON IPC boundary on every tool call, ~2-5ms overhead that compounds at the event rate of a streaming session. Embedding Helios directly in the Tauri Rust backend eliminates this.

**Process complexity.** Managing a Helios subprocess from a Python parent means supervising the child, propagating cancellation, streaming its NDJSON stdout, handling crashes. Embedding is one binary.

**Binary distribution.** PilotSpace is a web app. Users need to run infrastructure (Postgres, Redis, Meilisearch, backend, frontend) locally or use a hosted deployment. We want a single double-click installer. Tauri gives us that; PilotSpace can't without significant re-architecture.

**Database footprint.** PilotSpace requires PostgreSQL + Supabase Auth + Redis + Meilisearch for full functionality. Helios Artifact Studio ships with Moon embedded (or falls back to embedded SQLite via Lunaris's Postgres adapter with SQLite mode). Single-user desktop apps should not require infrastructure.

**Scope control.** PilotSpace is an SDLC platform with issues, cycles, GitHub integration, notes, ghost text. Helios Artifact Studio is a chat-first artifact generator. Forking means carrying features we don't want and refactoring away from features we do.

We **reuse the UX patterns** from PilotSpace (directly copying the ChatView component tree, the approval overlay, the skill registry code — MIT/Apache licenses permit this). We do not fork the backend or build on the backend.

---

## § 2 — The workspace layout

One Cargo workspace, one pnpm workspace for the frontend. Monorepo for atomic IPC contract changes. Directory structure:

```
helios-artifact-studio/
├── Cargo.toml                      # workspace root
├── src-tauri/
│   ├── Cargo.toml
│   ├── tauri.conf.json
│   ├── build.rs                    # generates TypeScript bindings via specta
│   ├── icons/
│   └── src/
│       ├── main.rs                 # thin entry, sets up Tauri + Helios
│       ├── app_state.rs            # AppState, held in Tauri state
│       ├── ipc/                    # all Tauri commands
│       │   ├── mod.rs
│       │   ├── session.rs          # session.start, .resume, .list, .fork
│       │   ├── message.rs          # message.send, .inject, .cancel
│       │   ├── artifact.rs         # artifact.list, .get, .update, .rollback, .export
│       │   ├── skill.rs            # skill.list, .invoke
│       │   ├── mcp.rs              # mcp.list, .add, .remove
│       │   ├── memory.rs           # memory.search, .forget, .graph
│       │   ├── model.rs            # model.list, .test
│       │   ├── settings.rs         # settings.get, .update
│       │   ├── keychain.rs         # keychain.set_key, .has_key
│       │   ├── mention.rs          # mention.list (agents available)
│       │   └── approval.rs         # approval.decide
│       ├── services/
│       │   ├── session_manager.rs
│       │   ├── artifact_manager.rs
│       │   ├── skill_manager.rs
│       │   ├── approval_router.rs
│       │   ├── mcp_service.rs
│       │   ├── model_service.rs
│       │   └── update_manager.rs
│       ├── events/
│       │   ├── mod.rs              # WireAgentEvent definition (incl. artifact events)
│       │   └── bridge.rs           # Helios AgentEvent → WireAgentEvent mapping
│       ├── sandbox_integration.rs
│       ├── keychain.rs
│       ├── tray.rs
│       ├── updater.rs
│       ├── logger.rs
│       └── error.rs                # AppError + serialization for IPC
├── crates/
│   ├── helios-tools-artifact/      # NEW: artifact operations as Helios tools
│   ├── skills-engine/              # ported from desktop blueprint
│   ├── artifact-validators/        # kind-specific content validators
│   └── helios-artifact-mcp/        # exposes artifacts as MCP server verbs
├── src-ui/
│   ├── package.json
│   ├── tsconfig.json
│   ├── vite.config.ts
│   ├── index.html
│   └── src/
│       ├── main.tsx
│       ├── App.tsx
│       ├── stores/                 # Zustand
│       │   ├── session.ts
│       │   ├── message.ts
│       │   ├── artifact.ts
│       │   ├── approval.ts
│       │   ├── skill.ts
│       │   ├── mcp.ts
│       │   └── settings.ts
│       ├── components/
│       │   ├── layout/             # WindowFrame, Sidebar, MainPane, RightPane
│       │   ├── chat/               # ChatView (ported from PilotSpace pattern)
│       │   │   ├── ChatView.tsx
│       │   │   ├── Composer.tsx
│       │   │   ├── SlashMenu.tsx
│       │   │   ├── MentionMenu.tsx
│       │   │   ├── MessageBlock.tsx
│       │   │   ├── TokenStream.tsx
│       │   │   ├── ToolCard.tsx
│       │   │   ├── ThinkingBlock.tsx
│       │   │   ├── TaskDecompositionPanel.tsx
│       │   │   └── SessionHeader.tsx
│       │   ├── artifact/           # the distinguishing feature
│       │   │   ├── ArtifactPane.tsx
│       │   │   ├── ArtifactTab.tsx
│       │   │   ├── ArtifactRenderer.tsx  # router by kind
│       │   │   ├── renderers/
│       │   │   │   ├── CodeRenderer.tsx       # Monaco
│       │   │   │   ├── ReactRenderer.tsx      # sandboxed iframe
│       │   │   │   ├── HtmlRenderer.tsx       # sandboxed iframe
│       │   │   │   ├── SvgRenderer.tsx        # direct embed
│       │   │   │   ├── MarkdownRenderer.tsx   # TipTap
│       │   │   │   ├── MermaidRenderer.tsx    # mermaid-js
│       │   │   │   ├── PythonRenderer.tsx     # Pyodide sandbox
│       │   │   │   └── TableRenderer.tsx      # CSV/JSON data tables
│       │   │   ├── VersionTimeline.tsx
│       │   │   ├── DiffView.tsx
│       │   │   └── ExportMenu.tsx
│       │   ├── approval/
│       │   │   ├── ApprovalOverlay.tsx        # inline, DEFAULT tier
│       │   │   └── ApprovalModal.tsx          # blocking, CRITICAL tier
│       │   ├── skills/
│       │   │   ├── SkillPalette.tsx
│       │   │   └── SkillInvocation.tsx
│       │   ├── memory/
│       │   │   ├── MemoryPanel.tsx
│       │   │   ├── SearchView.tsx
│       │   │   └── TimelineView.tsx
│       │   ├── settings/
│       │   │   ├── SettingsPanel.tsx
│       │   │   ├── ModelConfig.tsx
│       │   │   ├── McpServers.tsx
│       │   │   └── KeychainSetup.tsx
│       │   ├── sidebar/
│       │   │   ├── SessionList.tsx
│       │   │   ├── ArtifactRegistry.tsx
│       │   │   └── QuickActions.tsx
│       │   └── ui/                 # shadcn/ui primitives
│       ├── ipc/
│       │   ├── bindings.ts         # generated from Rust via specta
│       │   ├── session.ts
│       │   ├── artifact.ts
│       │   ├── message.ts
│       │   └── …
│       ├── hooks/
│       │   ├── useSession.ts
│       │   ├── useAgentStream.ts
│       │   ├── useArtifact.ts
│       │   ├── useApproval.ts
│       │   └── useKeybindings.ts
│       └── lib/
│           ├── markdown.tsx
│           ├── diff.tsx
│           ├── keybindings.ts
│           └── artifact-kind.ts    # kind detection + default renderer
├── tests/
│   ├── e2e/                        # Playwright against Tauri
│   ├── integration/                # Rust integration tests
│   └── fixtures/
├── build/
│   └── installers/                 # per-platform packaging scripts
└── docs/
    ├── adr/                        # Architecture Decision Records
    └── dev-guide.md
```

Root `Cargo.toml` (workspace):

```toml
[workspace]
members = ["src-tauri", "crates/*"]
resolver = "2"

[workspace.package]
version = "0.1.0"
edition = "2021"
rust-version = "1.83"

[workspace.dependencies]
# Tauri
tauri = { version = "2.1", features = ["protocol-asset"] }
tauri-build = { version = "2.1" }
tauri-plugin-keychain = "2"
tauri-plugin-updater = "2"
tauri-plugin-deep-link = "2"
tauri-plugin-dialog = "2"
tauri-plugin-fs = "2"
tauri-plugin-notification = "2"
tauri-plugin-shell = "2"
tauri-plugin-store = "2"

# Helios — path deps during development, version deps for release
helios-core = { path = "../helios/crates/helios-core" }
helios-engine = { path = "../helios/crates/helios-engine" }
helios-tools = { path = "../helios/crates/helios-tools" }
helios-hooks = { path = "../helios/crates/helios-hooks" }
helios-policy = { path = "../helios/crates/helios-policy" }
helios-mcp = { path = "../helios/crates/helios-mcp" }
helios-sandbox = { path = "../helios/crates/helios-sandbox" }
helios-wire = { path = "../helios/crates/helios-wire" }
helios-model = { path = "../helios/crates/helios-model" }
helios-memory = { path = "../helios/crates/helios-memory" }

# Lunaris
lunaris = { path = "../lunaris/crates/lunaris-core" }
lunaris-storage-moon = { path = "../lunaris/crates/lunaris-storage-moon" }

# This workspace
helios-tools-artifact = { path = "crates/helios-tools-artifact" }
skills-engine = { path = "crates/skills-engine" }
artifact-validators = { path = "crates/artifact-validators" }
helios-artifact-mcp = { path = "crates/helios-artifact-mcp" }

# Async + runtime
tokio = { version = "1.41", features = ["full"] }
async-trait = "0.1"
futures = "0.3"
tokio-util = "0.7"

# Serde
serde = { version = "1", features = ["derive"] }
serde_json = "1"
specta = { version = "2", features = ["derive", "serde"] }   # TypeScript binding generation
specta-typescript = "0.0"

# Error + logging
anyhow = "1"
thiserror = "2"
tracing = "0.1"
tracing-subscriber = { version = "0.3", features = ["env-filter", "json"] }
tracing-appender = "0.2"

# Utilities
uuid = { version = "1", features = ["v7", "serde"] }
chrono = { version = "0.4", features = ["serde"] }
keyring = "3"

[profile.release]
opt-level = 3
lto = "fat"
codegen-units = 1
panic = "abort"
strip = true
```

### 2.1 Why one workspace

Same rationale as the desktop blueprint. IPC contract changes land atomically. Engineers work on the full stack in one repo. CI catches mismatches in one job.

### 2.2 Build discipline

- `cargo fmt --check` + `cargo clippy -- -D warnings` + `cargo test --workspace` on every PR.
- `pnpm lint && pnpm type-check && pnpm test` on every PR.
- TypeScript bindings regenerate via `cargo run -p gen-bindings` as a `build.rs` step; committed to the repo to ensure frontend builds without a Rust toolchain in CI frontend-only jobs.

---

## § 3 — The central abstraction: Session with Artifacts

Sessions are the organizing unit of user activity. Every session has: a conversation history, a set of artifacts created or modified during the session, a cost accumulator, a permission state, a model selection, and optionally a session-scoped memory slice.

This section defines how sessions and artifacts interrelate, because this is the unique architectural concept the product introduces.

### 3.1 What a session is

Same as Helios's `Session<S>` typestate (blueprint §4.2): Idle → Streaming → AwaitingTool → AwaitingApproval → Compacting → Finished → Cancelled. The Tauri backend wraps this with an artifact registry:

```rust
// src-tauri/src/services/session_manager.rs
use helios_core::*;
use tauri::ipc::Channel;
use tokio::task::JoinHandle;

pub struct LiveSession {
    pub id:             SessionId,
    pub task:           JoinHandle<HeliosResult<Session<state::Finished>>>,
    pub cancel:         CancellationToken,
    pub event_channel:  Channel<WireAgentEvent>,
    pub state:          Arc<RwLock<LiveSessionState>>,
    pub artifacts:      Arc<RwLock<SessionArtifacts>>,
}

pub struct LiveSessionState {
    pub status:                SessionStatus,
    pub model:                 ModelSpec,
    pub cwd:                   PathBuf,
    pub permission_mode:       PermissionMode,
    pub pending_approvals:     Vec<PendingApproval>,
    pub cost_usd:              f64,
    pub tokens:                TokenUsage,
    pub started_at:            chrono::DateTime<chrono::Utc>,
    pub last_activity_at:      chrono::DateTime<chrono::Utc>,
}

pub struct SessionArtifacts {
    // Artifacts created or modified by this session, indexed by artifact_id
    pub by_id:                 HashMap<ArtifactId, ArtifactHandle>,
    // Ordered list of artifact events (create/update/delete) in this session
    pub timeline:              Vec<ArtifactTimelineEntry>,
    // The currently-"active" artifact (last created or explicitly selected)
    pub active_artifact_id:    Option<ArtifactId>,
}

pub struct ArtifactHandle {
    pub id:                    ArtifactId,
    pub kind:                  ArtifactKind,
    pub title:                 String,
    pub current_version:       u32,
    pub latest_episode_id:     lunaris::EpisodeId,
    pub created_at:            chrono::DateTime<chrono::Utc>,
    pub updated_at:            chrono::DateTime<chrono::Utc>,
    pub metadata:              serde_json::Value,
}
```

### 3.2 What an artifact is

```rust
// crates/helios-tools-artifact/src/types.rs
use serde::{Serialize, Deserialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ArtifactId(pub Uuid);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ArtifactKind {
    Code            { language: String },
    React,                                      // React component, JSX/TSX
    Html,                                       // standalone HTML page
    Svg,
    Markdown,
    Mermaid,
    Python,                                     // executable Python in Pyodide sandbox
    Json,
    Yaml,
    Toml,
    Sql,
    Csv,
    Image,                                      // binary; usually user-uploaded or AI-generated
    Custom          { kind: String },           // extensibility escape hatch
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Artifact {
    pub id:              ArtifactId,
    pub title:           String,
    pub description:     Option<String>,
    pub kind:            ArtifactKind,
    pub content:         String,              // or Vec<u8> for Image kind via base64
    pub version:         u32,
    pub created_at:      chrono::DateTime<chrono::Utc>,
    pub updated_at:      chrono::DateTime<chrono::Utc>,
    pub created_by:      ArtifactCreator,
    pub source_session:  SessionId,
    pub tags:            Vec<String>,
    pub metadata:        serde_json::Value,  // kind-specific extras
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ArtifactCreator {
    User,
    Agent  { agent_name: Option<String> },   // "helios", or subagent name like "component-builder"
    Import { source: String },                // imported from a file or URL
}
```

The artifact is a first-class object with an ID, persisted in Lunaris with full version history. Each version is a separate Episode; the artifact's "current state" is the latest Episode matching its `artifact_id`. MVCC gives us history for free.

### 3.3 How artifacts flow through the agent loop

This is the critical design. The agent creates/updates artifacts via tool calls. The tools live in the new `helios-tools-artifact` crate:

```rust
// crates/helios-tools-artifact/src/tools.rs
use async_trait::async_trait;
use helios_core::*;

pub struct ArtifactCreateTool { memory: Arc<dyn MemoryPort> }

#[async_trait]
impl Tool for ArtifactCreateTool {
    fn name(&self) -> &str { "ArtifactCreate" }
    fn description(&self) -> &str { include_str!("../prompts/artifact_create.md") }
    fn schema(&self) -> &ToolSchema { &CREATE_SCHEMA }
    fn read_only(&self) -> bool { false }

    async fn run(&self, input: Value, ctx: ToolCtx<'_>) -> BoxStream<'static, ToolEvent> {
        let args: ArtifactCreateArgs = parse_input(input)?;
        let id = ArtifactId(Uuid::now_v7());

        let artifact = Artifact {
            id,
            title: args.title,
            description: args.description,
            kind: args.kind,
            content: args.content,
            version: 1,
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
            created_by: ArtifactCreator::Agent {
                agent_name: ctx.agent_name().map(String::from),
            },
            source_session: ctx.session_id(),
            tags: args.tags,
            metadata: args.metadata,
        };

        // Validate content per kind (e.g., JSON parses, SVG is well-formed, etc.)
        artifact_validators::validate(&artifact)?;

        // Project as Lunaris Episode with artifact metadata
        self.memory.project(
            ctx.session_id(),
            &AgentEvent::ArtifactCreated(artifact.clone()),
        ).await?;

        // Emit stream events so the frontend can update the artifact pane in real-time
        let stream = async_stream::stream! {
            yield ToolEvent::Started { tool: "ArtifactCreate", input: /* summary */ };
            yield ToolEvent::ArtifactChunk { id, chunk: ArtifactChunk::Meta(artifact.clone()) };
            yield ToolEvent::Ok {
                content: vec![ContentBlock::ArtifactRef { id, version: 1 }],
                metadata: json!({ "artifact_id": id, "version": 1 }),
            };
        };
        Box::pin(stream)
    }
}

pub struct ArtifactUpdateTool { memory: Arc<dyn MemoryPort> }
// Similar pattern: load current artifact, apply update, bump version, project new Episode

pub struct ArtifactMultiEditTool { memory: Arc<dyn MemoryPort> }
// Atomic multi-edit: multiple replacements applied as one version bump
// This is critical for iterative editing — the agent can say "make these 5 changes at once"
// instead of streaming 5 separate versions

pub struct ArtifactReadTool { memory: Arc<dyn MemoryPort> }
// Read-only. AUTO-approved. Loads artifact content at current or specified version.

pub struct ArtifactListTool { memory: Arc<dyn MemoryPort> }
// Read-only. Lists artifacts in the current session, or cross-session via Lunaris recall.
```

The tool outputs include `ContentBlock::ArtifactRef { id, version }` — a new `ContentBlock` variant that tells the frontend "an artifact was created/updated, go fetch it." This is additive to Helios's existing `ContentBlock` variants (Text, Image, ToolUse, ToolResult) from the blueprint's §4 core types — we extend the enum in the `helios-core` fork we embed.

Equally important, the streaming `ToolEvent::ArtifactChunk` variant lets artifacts stream incrementally as the model generates them. For a 200-line React component, the frontend starts rendering the artifact pane the moment the first bracket arrives; the user sees the component come to life as the agent writes it. This is the UX that makes "AI generates an artifact" feel magical instead of "AI produces a wall of text."

### 3.4 How artifacts persist in Lunaris

Every artifact version is a Lunaris Episode with special metadata:

```rust
// helios-memory adapter extension
impl LunarisMemoryPort {
    pub async fn project_artifact(&self, sid: SessionId, artifact: &Artifact) -> Result<(), MemoryError> {
        let episode = lunaris::Episode::new(
            source: format!("artifact:{}/v{}", artifact.id.0, artifact.version),
            content: artifact.content.clone(),
            session_id: sid,
            metadata: json!({
                "artifact_id": artifact.id.0.to_string(),
                "artifact_version": artifact.version,
                "artifact_kind": artifact.kind,
                "artifact_title": artifact.title,
                "source_session": artifact.source_session,
            }),
            entity_extraction: ExtractionPolicy::Skip,  // don't run Gemma-3 on generated code
        );
        self.lunaris.ingest(episode).await?;
        Ok(())
    }

    pub async fn load_artifact(&self, id: ArtifactId, version: Option<u32>) -> Result<Artifact, MemoryError> {
        let query = match version {
            Some(v) => format!("artifact:{}/v{}", id.0, v),
            None    => format!("artifact:{}/", id.0),       // prefix match, take latest
        };
        let episode = self.lunaris.storage().get_by_source_prefix(&query).await?
            .into_iter().max_by_key(|e| e.metadata["artifact_version"].as_u64())
            .ok_or(MemoryError::NotFound)?;
        Ok(episode_to_artifact(&episode))
    }

    pub async fn artifact_history(&self, id: ArtifactId) -> Result<Vec<Artifact>, MemoryError> {
        let episodes = self.lunaris.storage().get_by_source_prefix(
            &format!("artifact:{}/", id.0)
        ).await?;
        let mut artifacts: Vec<Artifact> = episodes.iter().map(episode_to_artifact).collect();
        artifacts.sort_by_key(|a| a.version);
        Ok(artifacts)
    }

    pub async fn artifact_as_of(&self, id: ArtifactId, at: chrono::DateTime<chrono::Utc>) -> Result<Option<Artifact>, MemoryError> {
        // Leverage Moon's bi-temporal MVCC: load artifact state as of timestamp
        let episode = self.lunaris.storage()
            .as_of(at)
            .get_by_source_prefix(&format!("artifact:{}/", id.0))
            .await?
            .into_iter()
            .max_by_key(|e| e.metadata["artifact_version"].as_u64());
        Ok(episode.map(|e| episode_to_artifact(&e)))
    }
}
```

This makes **time-travel replay on artifacts** a free capability. The user can scrub back in time and see what `dashboard.tsx` looked like at any past moment, because every version is MVCC-preserved.

### 3.5 The session state machine with artifact events

```
          ┌──────────┐
 start    │          │                 ┌──────────┐
 ────────►│   Idle   │ ◄────────────── │ Errored  │
          │          │                 └──────────┘
          └────┬─────┘                      ▲
               │ user_message                │ error
               ▼                             │
          ┌──────────┐                       │
          │Streaming │ ─────────────────────┤
          │          │ ←─ ArtifactChunk events here
          │          │    flow to frontend artifact pane
          └────┬─────┘                       │
               │ tool_use                    │
               ▼                             │
          ┌──────────┐                       │
          │ Awaiting │                       │
          │   Tool   │                       │
          │          │ ←─ ArtifactCreate/Update tools run here
          │          │    Artifact pane updates as ToolEvent::ArtifactChunk streams
          └────┬─────┘                       │
               │ policy_asks                 │
               ▼                             │
          ┌──────────┐                       │
          │ Awaiting │                       │
          │ Approval │                       │
          └────┬─────┘                       │
       approve/deny                          │
               ▼                             │
          ┌──────────┐  max_tokens           │
          │Streaming │ ─────────────────────┤
          └────┬─────┘                       │
               │ end_turn                    │
               ▼                             │
          ┌──────────┐                       │
          │ Finished │ ◄─────────────────────┘
          └──────────┘
```

Artifacts are created **during** Streaming and AwaitingTool states. The frontend artifact pane is live-updating on every `ArtifactChunk` or `ArtifactRef` event from the agent. Users see artifacts assemble in real time while chat streams alongside.

### 3.6 Cross-session artifact memory

The killer property: artifacts created in one session are discoverable in other sessions via Lunaris's semantic recall. The user asks "do I have a React component for a data table?" and Lunaris hybrid-retrieves from all past artifacts, returning hits with `artifact_kind: React` and title/content matches.

This requires one small extension: the artifact-listing tool (`ArtifactList`) supports a `scope` parameter:
- `scope: "session"` — only artifacts in this session (default, fast).
- `scope: "project"` — artifacts in sessions sharing this cwd.
- `scope: "global"` — all artifacts the user has ever created (uses Lunaris semantic recall).

The global scope is the one that enables "reuse what you've built before," which is a significant differentiator from Claude.ai (which has no cross-session memory for artifacts).

### 3.7 Artifact lifecycle rules

Five rules that engineers enforce, to avoid the drift patterns this design could create:

**Rule 1: Artifacts are immutable per-version.** Every edit creates a new version Episode. Never mutate an existing version in-place in Lunaris. This preserves replay.

**Rule 2: The "current version" is always the highest-version Episode.** Never rely on an in-memory cache that might be stale. The frontend artifact pane subscribes to artifact version events; the source of truth is Lunaris.

**Rule 3: Artifacts belong to a session of origin but can be referenced across sessions.** `artifact.source_session` is immutable. `artifact.referenced_in_sessions` is a derived list (computed by Lunaris semantic recall).

**Rule 4: The agent cannot silently delete artifacts.** `ArtifactDelete` is a CRITICAL-tier tool requiring user approval. Soft-delete via tombstone Episode with `deleted: true`; hard-delete only via explicit user action from the UI.

**Rule 5: Artifact content respects size limits per kind.** Markdown: 200KB. Code: 500KB. Image: 5MB. Enforced by `artifact-validators`. Larger content triggers a user-facing error suggesting chunking or external storage.

---

*Continued in Part 2: §4 Frontend architecture, §5 ChatView feature, §6 Artifact pane feature, §7 Skills and mentions, §8 MCP integration, §9 Memory UI, §10 Packaging and release.*
# Helios Artifact Studio — Blueprint (Part 2)

*Continues from Part 1. Sections 4–10.*

---

## § 4 — Frontend architecture

The frontend is a React 19 SPA rendered in Tauri's WebView. Unlike PilotSpace's Next.js App Router (which we drop), we use Vite directly because Tauri doesn't benefit from SSR. Vite gives us fast HMR, TypeScript-native build, and a small output. Build target: ES2022 (we're shipping to a modern WebView that supports it).

### 4.1 The three-pane layout

```
┌────────────────────────────────────────────────────────────────────────────┐
│  ◐ Helios Artifact Studio        model: claude-sonnet-4-5       $0.147   │
├────────┬──────────────────────────────────────────┬────────────────────────┤
│        │                                          │                        │
│ Side-  │              ChatView                    │   ArtifactPane         │
│ bar    │                                          │                        │
│        │   message history, tool cards,           │   tabs: artifacts      │
│ 220px  │   token stream, thinking blocks,         │   produced in this     │
│        │   approval overlays                      │   session              │
│        │                                          │                        │
│        │                                          │   active artifact      │
│        │                                          │   renders here with    │
│        │                                          │   per-kind renderer    │
│        │                                          │                        │
│        │                                          │   version timeline     │
│        │                                          │   at top; diff view;   │
│        │                                          │   export menu          │
│        │                                          │                        │
│        │  ─────────────────────────────────────   │                        │
│        │                                          │                        │
│        │   Composer (textarea, slash menu,        │                        │
│        │   mention menu, attachments)             │                        │
│        │                                          │                        │
└────────┴──────────────────────────────────────────┴────────────────────────┘
                     ◄───── resizable ─────►        ◄──── resizable ────►
```

**Sidebar (220px, collapsible to 48px icon-only):**
- Session list with status indicators
- Skill palette quick-access (favorites)
- Recent artifacts across all sessions (cross-session recall)
- Quick actions: New session, Import artifact, Open settings

**ChatView (flexible, minimum 480px):**
- Main interaction surface, the primary view of the app
- Message history with streaming rendering
- Tool cards for tool calls (collapsible)
- Thinking blocks for models that support extended thinking
- Task decomposition panel when multi-step agent work is active
- Approval overlays inline (for DEFAULT tier)
- Composer at the bottom with slash menu, mention menu, attachment support

**ArtifactPane (340-600px resizable, collapsible):**
- Tabs for each artifact in the session
- Per-kind renderer (Monaco for code, TipTap for markdown, iframe for HTML/React, etc.)
- Version timeline above the renderer — scrub between versions
- Diff view toggle (compare current version with previous)
- Export menu (download as file, copy to clipboard, save to disk)
- Open-in-window button (detach artifact to a separate window for side-by-side work)

The three panes are independently resizable. If the user collapses the artifact pane, the UI becomes a pure chat app. If they expand it fully (full-screen artifact, chat collapsed), they're in artifact-review mode. This flexibility matters because different tasks have different interaction patterns — brainstorming wants chat-wide; iterating on a React component wants artifact-wide.

### 4.2 State management

Zustand stores, one per domain concern. The discipline: each store owns its slice, stores communicate only via events (subscribe pattern), and IPC events from Helios dispatch into exactly one store's reducer.

```typescript
// src-ui/src/stores/message.ts
import { create } from "zustand";
import { immer } from "zustand/middleware/immer";
import { subscribeWithSelector } from "zustand/middleware";
import type { WireAgentEvent, Message, ToolCall } from "../ipc/bindings";

interface MessageState {
  bySession: Record<string, {
    messages: Message[];
    toolCalls: Record<string, ToolCall>;
    pendingApprovalIds: string[];
    thinkingBlocks: Record<string, ThinkingBlock>;
  }>;

  applyEvent: (sessionId: string, event: WireAgentEvent) => void;
  submit: (sessionId: string, text: string, attachments: Attachment[]) => Promise<void>;
  inject: (sessionId: string, text: string) => Promise<void>;
  cancel: (sessionId: string) => Promise<void>;
}

export const useMessageStore = create<MessageState>()(
  subscribeWithSelector(immer((set, get) => ({
    bySession: {},

    applyEvent: (sessionId, event) => set((s) => {
      const session = s.bySession[sessionId] ?? {
        messages: [], toolCalls: {}, pendingApprovalIds: [], thinkingBlocks: {},
      };
      s.bySession[sessionId] = session;

      switch (event.type) {
        case "message_start":
          session.messages.push({
            id: event.message_id,
            role: "assistant",
            blocks: [],
            created_at: new Date().toISOString(),
          });
          break;

        case "message_delta": {
          const last = session.messages[session.messages.length - 1];
          if (!last) break;
          appendDelta(last, event.delta);
          break;
        }

        case "tool_use":
          session.toolCalls[event.id] = {
            id: event.id,
            name: event.name,
            input: event.input,
            status: "pending",
            started_at: new Date().toISOString(),
          };
          break;

        case "tool_progress": {
          const tc = session.toolCalls[event.tool_use_id];
          if (tc) tc.status = "running";
          break;
        }

        case "tool_result": {
          const tc = session.toolCalls[event.tool_use_id];
          if (tc) {
            tc.status = event.is_error ? "failed" : "succeeded";
            tc.result = event.content;
            tc.finished_at = new Date().toISOString();
          }
          break;
        }

        case "approval_request":
          session.pendingApprovalIds.push(event.approval_id);
          break;

        case "thinking_start":
          session.thinkingBlocks[event.block_id] = {
            id: event.block_id, text: "", ended: false,
          };
          break;

        case "thinking_delta": {
          const tb = session.thinkingBlocks[event.block_id];
          if (tb) tb.text += event.delta;
          break;
        }

        case "artifact_created":
        case "artifact_updated":
          // These flow to artifact store, not message store
          break;
      }
    }),

    submit: async (sessionId, text, attachments) => {
      await invoke("message_send", { sessionId, text, attachments });
    },

    inject: async (sessionId, text) => {
      await invoke("message_inject", { sessionId, text });
    },

    cancel: async (sessionId) => {
      await invoke("session_cancel", { sessionId });
    },
  })))
);
```

Stores needed:

| Store | Owns | Notes |
|---|---|---|
| `sessionStore` | Session metadata, active session ID | Drives sidebar and main pane context |
| `messageStore` | Messages, tool calls, thinking, approvals (per session) | Primary driver of ChatView |
| `artifactStore` | Artifact registry, current version, timeline events | Drives ArtifactPane |
| `approvalStore` | Pending approvals with resolution callbacks | Bridges Helios policy cascade and UI |
| `skillStore` | Available skills, favorites, recent invocations | Drives slash menu + skill palette |
| `mcpStore` | Connected MCP servers with status | Drives settings panel |
| `settingsStore` | App settings, model config, keybindings | Global |

### 4.3 The agent event dispatch

One `useAgentStream(sessionId)` hook owns the Channel for a session. It receives `WireAgentEvent`s and dispatches to the right store:

```typescript
// src-ui/src/hooks/useAgentStream.ts
import { Channel, invoke } from "@tauri-apps/api/core";
import { useEffect, useRef } from "react";
import { useMessageStore } from "../stores/message";
import { useArtifactStore } from "../stores/artifact";
import { useApprovalStore } from "../stores/approval";
import { useSessionStore } from "../stores/session";

export function useAgentStream(sessionId: string) {
  const channelRef = useRef<Channel<WireAgentEvent> | null>(null);

  useEffect(() => {
    const channel = new Channel<WireAgentEvent>();

    channel.onmessage = (event) => {
      // Single-dispatch router: each event type goes to exactly one store
      switch (event.type) {
        case "message_start":
        case "message_delta":
        case "tool_use":
        case "tool_progress":
        case "tool_result":
        case "thinking_start":
        case "thinking_delta":
        case "thinking_stop":
        case "message_stop":
          useMessageStore.getState().applyEvent(sessionId, event);
          break;

        case "artifact_created":
        case "artifact_chunk":
        case "artifact_updated":
        case "artifact_deleted":
          useArtifactStore.getState().applyEvent(sessionId, event);
          break;

        case "approval_request":
          useApprovalStore.getState().addPending(sessionId, event);
          useMessageStore.getState().applyEvent(sessionId, event);
          break;

        case "result":
          useSessionStore.getState().finalize(sessionId, event);
          break;

        case "error":
          useSessionStore.getState().errored(sessionId, event);
          break;

        case "plan_mode_entered":
        case "plan_mode_exited":
          useSessionStore.getState().applyPlanEvent(sessionId, event);
          break;
      }
    };

    channelRef.current = channel;
    invoke("session_attach_channel", { sessionId, channel });

    return () => {
      invoke("session_detach_channel", { sessionId }).catch(() => {});
      channelRef.current = null;
    };
  }, [sessionId]);
}
```

This pattern — one hook, one channel, dispatch by event type — is directly borrowed from PilotSpace's ChatView architecture and it's the cleanest way to handle the event firehose.

### 4.4 The composer — designed for artifact generation

The composer is where users think about what to build. Its design affordances differ from a generic chat input because artifact generation has specific patterns:

**Slash commands** for artifact-generating skills: `/component <description>`, `/diagram <description>`, `/email <description>`, `/refactor <file path>`. The slash menu filters in real time as the user types. Selecting a skill pre-fills the composer with a template.

**Mention agents** for named subagents: `@component-builder build me a...`, `@diagram-architect`, `@doc-writer`, `@code-refactorer`, `@researcher`, `@data-analyst`. The mention menu shows available subagents with icons and descriptions.

**Attach files** by drag-drop or `@file:<path>` mention. Attached files become content blocks on the user message. Supported: images (pasted directly), text files (included as context), code files (opened in a side-tab for reference during generation).

**Reference artifacts** by `@artifact:<title>` — the agent gets the artifact content as context. Critical for iterative refinement: "@artifact:dashboard.tsx add a dark mode toggle."

**Queue and inject** while streaming: Tab queues input for next turn, Enter injects instruction mid-stream.

```typescript
// src-ui/src/components/chat/Composer.tsx
export function Composer({ sessionId, status }: Props) {
  const [text, setText] = useState("");
  const [attachments, setAttachments] = useState<Attachment[]>([]);
  const [slashOpen, setSlashOpen] = useState(false);
  const [mentionOpen, setMentionOpen] = useState(false);
  const submit = useMessageStore((s) => s.submit);
  const inject = useMessageStore((s) => s.inject);
  const queue  = useMessageStore((s) => s.queue);

  async function handleSend() {
    if (status === "streaming") {
      await inject(sessionId, text);
    } else {
      await submit(sessionId, text, attachments);
    }
    setText(""); setAttachments([]);
  }

  function handleKeyDown(e: React.KeyboardEvent) {
    if (e.key === "/" && text === "") { setSlashOpen(true); return; }
    if (e.key === "@") { setMentionOpen(true); return; }
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      handleSend();
    }
    if (e.key === "Tab" && status === "streaming") {
      e.preventDefault();
      queue(sessionId, text);
      setText("");
    }
  }

  return (
    <div className="composer">
      <AttachmentStrip items={attachments} onRemove={/*…*/} />
      {slashOpen && <SlashMenu query={text} onSelect={(skill) => { setText(skill.template); setSlashOpen(false); }} />}
      {mentionOpen && <MentionMenu query={text} onSelect={(agent) => { setText(`@${agent.name} `); setMentionOpen(false); }} />}
      <textarea
        value={text}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={handleKeyDown}
        placeholder={status === "streaming" ? "Tab to queue, Enter to inject" : "What should I make?"}
        autoFocus
      />
      <ComposerControls status={status} onSend={handleSend} onCancel={/*…*/} />
    </div>
  );
}
```

---

## § 5 — The ChatView feature

This is the workhorse. 60% of the frontend code lives here. Below is the component tree with specific reuse from PilotSpace paths cited.

### 5.1 Component tree

```
<ChatView sessionId>
  ├── <SessionHeader>              // title, model badge, cost, permission mode
  ├── <TranscriptScroller>
  │    ├── <MessageBlock>*         // one per message
  │    │    ├── <MessageHeader>    // role badge, timestamp, cost for this turn
  │    │    ├── <ContentBlocks>    // text, tool calls, artifacts, images
  │    │    │    ├── <TextBlock>
  │    │    │    ├── <ThinkingBlock>        // collapsed by default
  │    │    │    ├── <ToolCard>             // expandable
  │    │    │    ├── <ArtifactReference>    // inline reference to artifact with click-to-focus
  │    │    │    └── <ImageBlock>
  │    │    └── <MessageFooter>    // reactions, copy, fork-from-here
  │    ├── <TaskDecompositionPanel>   // when multi-step work is active
  │    ├── <PlanModeBanner>           // when session is in plan mode
  │    └── <ApprovalOverlay>          // inline, DEFAULT tier
  └── <Composer/>
```

The `TaskDecompositionPanel` is directly ported from `frontend/src/features/ai/components/TaskDecompositionPanel.tsx` in PilotSpace. It renders a live tree of subagent spawns and their status. Data source: `tool_progress` events for `Task` tool calls, aggregated.

### 5.2 MessageBlock — the rendering core

Each message is rendered once and memoized aggressively. The trick that keeps the ChatView responsive at high token rates: **incremental markdown parse on stream close, not on every token**.

```typescript
// src-ui/src/components/chat/MessageBlock.tsx
export const MessageBlock = React.memo(function MessageBlock({ sessionId, messageId }: Props) {
  const message = useMessageStore(
    (s) => s.bySession[sessionId]?.messages.find((m) => m.id === messageId),
    shallow
  );

  if (!message) return null;
  const isComplete = message.finished_at != null;

  return (
    <div className="message-block">
      <MessageHeader role={message.role} timestamp={message.created_at} />
      {message.blocks.map((block, i) => (
        <ContentBlockRenderer key={i} block={block} isComplete={isComplete} />
      ))}
      <MessageFooter message={message} />
    </div>
  );
}, (prev, next) => {
  // Skip re-render if this message didn't change
  const prevMsg = useMessageStore.getState().bySession[prev.sessionId]?.messages.find(m => m.id === prev.messageId);
  const nextMsg = useMessageStore.getState().bySession[next.sessionId]?.messages.find(m => m.id === next.messageId);
  return prevMsg === nextMsg;
});
```

**Why memoization is critical.** Without it, every token delta re-renders the entire transcript. With it, only the tail message re-renders. This is the difference between smooth streaming and a browser that chokes on 100k-token sessions.

### 5.3 ContentBlockRenderer — the multi-kind router

```typescript
function ContentBlockRenderer({ block, isComplete }: Props) {
  switch (block.type) {
    case "text":
      return isComplete ? <RenderedMarkdown text={block.text} /> : <RawText text={block.text} />;
    case "thinking":
      return <ThinkingBlockRenderer block={block} />;
    case "tool_use":
      return <ToolCard block={block} />;
    case "tool_result":
      return null; // rendered inline with the matching ToolCard
    case "artifact_ref":
      return <ArtifactReference artifactId={block.id} version={block.version} />;
    case "image":
      return <ImageBlock src={block.url} alt={block.alt} />;
    default:
      return <pre>{JSON.stringify(block, null, 2)}</pre>;
  }
}
```

The critical decision: **during streaming, text renders as plain monospace; on block close, it re-renders as formatted markdown**. This keeps streaming smooth (parsing markdown on every delta is slow) while preserving the final rendered quality.

### 5.4 ToolCard — kind-aware rendering

Each tool gets a card with a kind-specific renderer, matching PilotSpace's pattern. A registry maps tool name patterns to renderers:

```typescript
const TOOL_RENDERERS: Record<string, React.ComponentType<ToolCardProps>> = {
  Read: ReadToolCard,
  Write: WriteToolCard,
  Edit: EditToolCard,
  MultiEdit: EditToolCard,
  Bash: BashToolCard,
  Grep: GrepToolCard,
  Glob: GlobToolCard,
  Task: SubagentToolCard,
  WebFetch: WebFetchToolCard,

  // Artifact-specific
  ArtifactCreate: ArtifactCreateToolCard,
  ArtifactUpdate: ArtifactUpdateToolCard,
  ArtifactMultiEdit: ArtifactUpdateToolCard,
  ArtifactRead: ArtifactReadToolCard,
  ArtifactList: ArtifactListToolCard,

  // MCP tools pattern-matched via prefix
};

export function ToolCard({ call }: Props) {
  const Renderer = TOOL_RENDERERS[call.name] ??
    (call.name.startsWith("mcp__") ? McpToolCard : GenericToolCard);
  return <Renderer call={call} />;
}
```

`ArtifactCreateToolCard` is special — it shows a thumbnail of the artifact being generated, with a click-through to the artifact pane. The streaming artifact content appears in the pane while the tool card shows a summary ("Creating React component `dashboard.tsx` · 450 lines generated").

### 5.5 Thinking blocks

For Claude's extended thinking mode, we render a collapsed "thought bubble" showing the first 3 lines, expandable to full thinking. Streamed incrementally via `thinking_delta` events. Default collapsed to avoid overwhelming the user — the agent's internal reasoning is often noise; surface it on demand.

```typescript
function ThinkingBlockRenderer({ block }: Props) {
  const [expanded, setExpanded] = useState(false);
  const preview = block.text.split("\n").slice(0, 3).join("\n");
  return (
    <div className="thinking-block">
      <button onClick={() => setExpanded(!expanded)}>
        <Icon name="thought-bubble" /> {block.text.length} chars of thinking ·
        {expanded ? "collapse" : "expand"}
      </button>
      {expanded ? (
        <RenderedMarkdown text={block.text} className="thinking-body" />
      ) : (
        <pre className="thinking-preview">{preview}...</pre>
      )}
    </div>
  );
}
```

### 5.6 The approval overlay

Directly ported from PilotSpace. Three tiers:

**AUTO tier**: no UI. Tools auto-approved. Reads, searches, list operations.

**DEFAULT tier**: inline card rendered in the transcript where the tool call happens. User clicks Allow/Deny without leaving the chat flow. 24h remember-this-choice. The card contains the tool name, tool input summary, matched policy rule, sandbox description, and four action buttons.

**CRITICAL tier**: blocking modal over the main content. Dims everything else. 5-min auto-reject timer. Contains expanded context, explicit danger warnings, and three actions only (Allow / Deny / Always for this session). No subtle affordances; CRITICAL approvals are rare and must feel weighty.

```typescript
// src-ui/src/components/approval/ApprovalOverlay.tsx
export function ApprovalOverlay({ sessionId }: Props) {
  const pending = useApprovalStore((s) => s.bySession[sessionId] ?? []);
  const decide = useApprovalStore((s) => s.decide);

  if (pending.length === 0) return null;
  const item = pending[0];

  if (item.tier === "critical") {
    return <ApprovalModal item={item} onDecide={(approve, scope) => decide(item.id, approve, scope)} />;
  }
  // DEFAULT: render inline in the transcript where the tool call happens
  return <ApprovalInline item={item} onDecide={(approve, scope) => decide(item.id, approve, scope)} />;
}
```

### 5.7 Task decomposition panel

When the agent invokes `Task` (blueprint §7), spawning a subagent, the frontend shows a panel above the composer listing the subagents' progress:

```
┌─ Subagents ──────────────────────────────────────────┐
│ ✓ @component-builder    built Dashboard.tsx   2m18s  │
│ ⟳ @doc-writer           writing README.md     active │
│ ○ @code-refactorer      refactor App.tsx      queued │
└──────────────────────────────────────────────────────┘
```

Each row is clickable to jump to that subagent's messages in the transcript. Status updates live on `tool_progress` events for `Task` calls.

---

## § 6 — The ArtifactPane feature

This is the feature that names the product. Everything below is new work, not ported — because PilotSpace doesn't have an artifact pane.

### 6.1 Component tree

```
<ArtifactPane sessionId>
  ├── <ArtifactTabs>                   // one tab per artifact in this session
  │    └── <ArtifactTab>*              // title, kind icon, dirty indicator
  ├── <ArtifactToolbar>
  │    ├── <VersionTimeline>          // horizontal timeline of versions
  │    ├── <DiffToggle>
  │    ├── <DetachToWindow>
  │    └── <ExportMenu>
  └── <ArtifactRenderer kind={activeKind}>
       └── per-kind component (see below)
```

### 6.2 Per-kind renderers

Each kind has a specialized renderer. The list is designed to cover Claude.ai artifacts feature parity plus Helios-specific additions:

**Code renderer** (`code` kind). Monaco editor in read-only mode by default, edit mode on click. Syntax highlighting, go-to-definition (within the file), find-in-file. The code is live — changes the user makes become a new version with `created_by: User`. If the user edits code, it becomes part of the session's memory and the agent sees the edited version on next turn.

**React renderer** (`react` kind). Sandboxed iframe with a Vite dev server running in-memory. The iframe imports the artifact code and renders. Hot module reload on version bump. The sandbox restricts network (only allowlisted hosts) and storage (no localStorage). Users can click "Open in Playground" to launch a separate WebView window with the artifact full-screen.

**HTML renderer** (`html` kind). Sandboxed iframe with strict CSP. Scripts execute but cannot access the parent window's APIs. Resource-loading from external URLs is allowed (the user presumably wants web fonts, CDN libraries); file:// is forbidden.

**SVG renderer** (`svg` kind). Direct embed in a `<div dangerouslySetInnerHTML>` after sanitization (DOMPurify). Zoom controls; pan via middle-click drag. Export as PNG or SVG file.

**Markdown renderer** (`markdown` kind). TipTap editor — the one place we reuse PilotSpace's editor stack directly. Users can edit the markdown, creating a new version. The TipTap extensions we enable: StarterKit, Link, Image, Task List, Code Block with syntax highlighting, Table. The markdown serialization round-trips exactly; versions are byte-stable.

**Mermaid renderer** (`mermaid` kind). Rendered client-side with `mermaid-js`. Pan and zoom. Diagram source shown in a collapsible panel below. When the agent updates the Mermaid source, the diagram re-renders.

**Python renderer** (`python` kind). Pyodide running in a Web Worker, so execution doesn't block the UI thread. Run button executes the script; stdout and exceptions show below. Cannot access Tauri IPC or the filesystem (sandboxed by design). For data-heavy artifacts (Pandas DataFrames, matplotlib), results render inline. **v1 limit**: Pyodide can't use arbitrary C-extension packages; we ship with NumPy, Pandas, Matplotlib. Extended packages are v2.

**JSON/YAML/TOML renderers** (`json`/`yaml`/`toml` kinds). Monaco in the appropriate mode with schema validation if a `schema` field is present in artifact metadata. Export as `.json`/`.yaml`/`.toml` file.

**SQL renderer** (`sql` kind). Monaco in SQL mode with syntax highlighting. No execution in v1 (executing arbitrary SQL requires a connected database; the agent might suggest queries but running them is a separate user action). v2 adds optional database connection with explicit user approval.

**CSV renderer** (`csv` kind). Table view with sortable columns. Chart button generates a quick preview chart (Recharts). Download as .csv.

**Table renderer** (`table` kind — structured data, any format). Like CSV but the backing data can be JSON. Paginated if large.

**Image renderer** (`image` kind). Direct display with zoom and pan. Image artifacts are typically AI-generated via an MCP tool or user-uploaded.

### 6.3 Version timeline

Every artifact has a version timeline rendered above the content:

```
┌──────────────────────────────────────────────────────────────┐
│  v1 ────── v2 ────── v3 ────── v4 ── [v5 current] ─ 12:42pm  │
│            ↑                                                  │
│         selected                                              │
└──────────────────────────────────────────────────────────────┘
```

Clicking a version loads that version in the renderer. Double-click a version to see a diff against the current version. Keyboard: `[` and `]` to navigate versions. `⌘]` to jump to latest.

The timeline leverages Lunaris's artifact history query (`artifact_history`) and Moon's bi-temporal MVCC. Every click issues a `memory_load_artifact` command with `version` parameter and the renderer updates.

### 6.4 Diff view

A dedicated toggle shows a unified diff between the selected version and the latest. For code/text artifacts, uses `diff2html` for rendering. For visual artifacts (SVG, Mermaid), shows a side-by-side rendering.

The diff view is the answer to "what changed?" — users who've iterated 10 times on a component want to see the cumulative change, not just the last one. Clicking a diff hunk reveals which user message prompted it.

### 6.5 Export menu

Every artifact can be exported in multiple ways:

- **Download as file** — saves with appropriate extension (`.tsx`, `.md`, `.svg`, `.py`, etc.). Uses `tauri-plugin-dialog` for the save-file picker.
- **Copy to clipboard** — for pasting into other tools.
- **Save to project directory** — if the session has a cwd, offer to save directly to a relative path.
- **Publish to MCP** — mark as discoverable via the Helios MCP server. Other agents that consume Helios as MCP can fetch this artifact.
- **Export version history** — downloads all versions as a zip or a directory.

### 6.6 Detach to window

Click "Open in Window" on any artifact. Opens a separate Tauri `WebviewWindow` with the artifact rendered full-size. Useful for side-by-side comparison with chat, or showing a client the generated component without chat clutter. The detached window is connected to the same artifact store — updates appear in both places.

### 6.7 Streaming artifact rendering

The magic of the pane is that artifacts assemble in real-time as the agent writes them. The event sequence:

```
User: "Build me a dashboard with 4 KPI cards and a chart"
Agent: [thinking...]
Agent: "I'll create a React component."
Agent: [tool_use: ArtifactCreate { title: "dashboard.tsx", kind: "react", ... }]
  ↓
Backend: ArtifactCreate tool starts streaming
  ↓
Frontend: artifact_created event → ArtifactPane opens new tab, shows placeholder
  ↓
Backend: emits artifact_chunk events as content streams from model
  ↓
Frontend: each chunk appends to artifact content; Monaco renders live
  ↓
Backend: tool completes; artifact_updated with final version
  ↓
Frontend: renderer switches from "streaming" state to "ready"
  ↓
Agent: "The dashboard is ready. Would you like dark mode?"
```

The user sees the component materialize character-by-character. This is the visceral difference between Claude.ai's current artifact mode (which renders only after the model completes a code block) and what we're building — **progressive rendering of generated code**.

### 6.8 The reference artifact in chat

When the agent references a specific artifact in a message (`ContentBlock::ArtifactRef { id, version }`), it renders inline in the transcript as a clickable card:

```
┌────────────────────────────────────────────┐
│ 📄 dashboard.tsx   ·   React   ·   v5      │
│ 450 lines · updated 12:42pm                │
│ [ Open in pane ]  [ View v5 diff ]         │
└────────────────────────────────────────────┘
```

Clicking "Open in pane" focuses the artifact tab in the ArtifactPane. This lets the chat reference artifacts the way "link preview" cards work in Slack — the content is accessible without cluttering the chat.

---

## § 7 — Skills and agent mentions

Ported from PilotSpace, adapted for artifact generation as the primary output.

### 7.1 The skill catalog for v1

18 artifact-generation skills, each a YAML manifest in `~/.helios/skills/`:

| Skill | Outputs | Trigger |
|---|---|---|
| `component-designer` | React component | `/component` |
| `html-page-builder` | HTML page | `/page` |
| `svg-illustrator` | SVG illustration | `/svg` |
| `diagram-maker` | Mermaid diagram | `/diagram` |
| `flowchart` | Mermaid flowchart specifically | `/flowchart` |
| `sequence-diagram` | Mermaid sequence diagram | `/sequence` |
| `erd` | Mermaid ER diagram for databases | `/erd` |
| `markdown-doc` | Markdown document (README, spec, etc.) | `/doc` |
| `email-drafter` | Email (formatted markdown) | `/email` |
| `code-refactor` | Modified version of input code | `/refactor` |
| `code-explain` | Markdown explanation of code | `/explain` |
| `data-visualizer` | Chart from data (CSV/JSON → SVG or Recharts React) | `/viz` |
| `python-script` | Python script | `/py` |
| `python-analysis` | Python notebook-style analysis | `/analyze` |
| `sql-query` | SQL query | `/sql` |
| `api-designer` | OpenAPI spec as YAML | `/api` |
| `pitch-deck` | Markdown slides (rendered as deck) | `/slides` |
| `landing-page` | Full HTML landing page | `/landing` |

Each skill has a YAML manifest with the same format PilotSpace uses:

```yaml
# ~/.helios/skills/component-designer/skill.yaml
name: component-designer
description: |
  Generate a polished React component from a description.
  Uses TypeScript, Tailwind CSS, and Shadcn UI. Produces a self-contained
  artifact that renders in the artifact pane.
version: 1.0.0
trigger: /component
tags: [frontend, react, ui]
entry: |
  Based on the user's description, create a React component artifact.
  - Use TypeScript (.tsx)
  - Use Tailwind CSS classes (no inline styles)
  - Import from '@/components/ui' for Shadcn components when appropriate
  - Include prop types with reasonable defaults
  - Make the component self-contained and easy to paste into a real project
tools:
  allowed: [ArtifactCreate, ArtifactUpdate]
artifact_defaults:
  kind: react
```

Skills appear in the slash menu (`/component`, `/diagram`, etc.). Selecting one prepopulates the composer with a skill-specific template:

```
/component a stats dashboard with 4 KPI cards showing revenue, users, conversion, and churn
```

### 7.2 Mention agents (subagents)

Mentions invoke a Helios `Task` tool call with a pre-configured `SubagentSpec`. Six built-in in v1:

| Mention | SubagentSpec | What it does |
|---|---|---|
| `@component-builder` | Opus-4.5, tools: Artifact*, Read, WebFetch | Full component generation with context research |
| `@diagram-architect` | Sonnet, tools: Artifact*, Read, Grep | Architecture diagrams, system maps |
| `@doc-writer` | Sonnet, tools: Artifact*, Read, Grep | Documentation, readmes, specs |
| `@code-refactorer` | Opus-4.5, tools: Read, Edit, MultiEdit, ArtifactRead | Code refactoring with file changes |
| `@researcher` | Sonnet, tools: WebFetch, WebSearch, Artifact* | Multi-step research with citation-ful markdown output |
| `@data-analyst` | Opus-4.5, tools: Read, Python, Artifact* | Data analysis with CSV/Python artifacts |

Each has a dedicated system prompt tuned for its output style, a tool allowlist, and often a specific model selection (Opus for heavier work, Sonnet for lighter). The mention menu shows their icons and descriptions; selecting one prepends the `@name ` to the composer.

### 7.3 The skill palette

A right-click on the composer or a keyboard shortcut (`⌘\`) opens a floating palette showing all skills and mentions with descriptions and examples. Users can favorite skills; favorites appear in the sidebar quick-access.

---

## § 8 — MCP integration

Helios supports MCP client and server natively. In the Studio, we expose three things through MCP:

### 8.1 In-process MCP servers (Helios side)

Three new MCP servers ship in-process, exposing the Studio's capabilities to external agents:

**`helios-artifact`** — the MCP server that makes the Studio's artifacts readable/writable by external agents:
- `artifact.list { scope?, kind_filter? }` → list artifacts
- `artifact.get { id, version? }` → fetch artifact
- `artifact.create { title, kind, content, metadata? }` → create (with user approval)
- `artifact.update { id, new_content }` → update (with user approval)
- `artifact.history { id }` → version list

**`helios-session`** — session management from outside:
- `session.list`, `session.get`, `session.fork`

**`helios-memory`** — Lunaris semantic recall:
- `memory.search { query, scope?, limit? }`
- `memory.timeline { entity?, from?, to? }`

This means: a user can run Claude Desktop alongside Helios Artifact Studio, connect Claude Desktop to the Studio via MCP, and tell Claude Desktop "read my dashboard component from Helios and suggest improvements." Claude Desktop calls `mcp__helios-artifact__artifact.get`, reads the content, makes suggestions. The user copies the suggestions back to the Studio's chat.

This is the wedge — the Studio becomes useful even to users who primarily live in another agent harness.

### 8.2 External MCP clients

The Studio consumes MCP servers the user has configured. These expose tools to the agent running in the session. Configuration via `<McpServers>` in settings:

- Each server has a name, transport (stdio/HTTP), command or URL, optional env/auth
- OAuth 2.1 flow for HTTP MCP servers with authorization requirements
- Health indicator (connected/disconnected/error)

Common MCP servers users will connect:
- `github` — GitHub API access (repos, issues, PRs)
- `filesystem` — read/write files on the user's machine (sandboxed)
- `postgres` — query databases
- `slack`, `linear`, `notion` — for reading context from tools the user uses

Tool names namespace: `mcp__<server>__<tool>`. Conflicts impossible by construction.

### 8.3 Artifact MCP tools as first-class surface

Artifacts can be **imported from MCP**. Example flow: the user has a GitHub MCP server connected. They say "pull the README from my repo and convert it to slides." The agent:
1. Calls `mcp__github__file.get { repo: "user/repo", path: "README.md" }` → gets markdown.
2. Invokes the `pitch-deck` skill with the fetched markdown as context.
3. The `pitch-deck` skill creates a slide-deck artifact in the pane.

Conversely, artifacts can be **exported to MCP**. The user tells the agent "save this component to my GitHub repo." The agent calls `mcp__github__file.put` with the artifact content. The export is one agentic flow away.

---

## § 9 — Memory UI

Lunaris-backed memory is a feature Claude.ai doesn't expose. We surface it prominently because it's a reason to choose Helios Artifact Studio over alternatives.

### 9.1 The `<MemoryPanel>` in the right pane

Accessible via `⌘M` / `Ctrl+M` or a sidebar button. Takes over the ArtifactPane when open (tabs let the user return to artifact view).

Three tabs:

**Search** — semantic + keyword hybrid search across all Lunaris content (past sessions, artifacts, facts). Results show source type (episode/artifact/fact), relevance score, timestamp, clickable to open.

**Timeline** — chronological view of memory entries filtered by entity, time range, or session. For users who think "what did I discuss about the auth module last week?"

**Graph** — (v1.1) Canvas-rendered entity graph. Nodes are entities from Lunaris's graph extraction; edges are relations. Click a node to see related facts and source episodes.

### 9.2 Degraded retrieval indicator

If the Lunaris verifier queue lags (per blueprint §3.3), a copper-colored banner appears above search results: "Memory verification queue is behind — showing vector-only results. Background consolidation continues." This transparency tells power users when the memory layer is not at full fidelity. No other desktop agent surfaces this.

### 9.3 Forget UI

A "Forget" button on search results and timeline entries. Two tiers:
- **Soft forget** — hides from retrieval but preserves for audit. Default.
- **Hard forget** — permanent deletion. Triggers CRITICAL approval flow.

Users need this for privacy (remove mentions of someone), correctness (agent learned wrong facts), and quota management.

### 9.4 Cross-session artifact discovery

The killer use case: the user opens a new session and types "do I have a React component for a data table?" The chat agent calls `ArtifactList { scope: "global", query: "data table" }` which delegates to Lunaris semantic recall. Matches appear in the chat; clicking one loads it into the artifact pane.

This is the feature that makes artifacts accumulate rather than fragment — everything the user has ever generated remains searchable and reusable across future sessions.

---

## § 10 — Packaging, release, and the next six months

### 10.1 Distribution

Per-platform distribution, same as the desktop blueprint:

| Platform | Format | Signing |
|---|---|---|
| macOS 13+ (Universal) | `.dmg`, Homebrew cask | Apple notarization |
| Windows 10+ | `.msi`, Winget, Chocolatey | Authenticode (EV from day one) |
| Linux x86_64 | `.deb`, `.rpm`, Flatpak, AppImage | GPG |
| Linux arm64 | `.deb`, `.rpm`, AppImage | GPG |

Expected binary sizes: ~90 MB macOS Universal, ~75 MB per Linux target, ~85 MB Windows x64.

### 10.2 Auto-update

Tauri updater plugin. Three channels: Stable (monthly), Beta (weekly), Dev (nightly). Bsdiff-based delta updates. Signature verification. User-prompted restart.

### 10.3 Telemetry

Opt-in at first launch. Anonymous usage events ("session started", "artifact created", "MCP server connected"). Anonymous error reports. Never: prompts, responses, artifact content, keys. Users see their telemetry log in settings and can disable.

### 10.4 The 12-week v1 plan

Four engineers (2 Rust, 2 frontend):

**Weeks 1–2:** Workspace bootstrap. Helios integration into Tauri backend. Basic session + IPC wiring. Goal: send a prompt, see streaming tokens in a basic ChatView.

**Weeks 3–4:** ChatView full feature set. Port TaskDecompositionPanel, ApprovalOverlay, SlashMenu, MentionMenu. Composer with attachments. Goal: feature-parity with PilotSpace ChatView.

**Weeks 5–6:** ArtifactPane with Code, Markdown, and SVG renderers. ArtifactCreate, ArtifactUpdate tools. Version timeline. Goal: chat-to-artifact flow works end-to-end for 3 artifact kinds.

**Weeks 7–8:** Remaining artifact kinds (React, HTML, Mermaid, Python via Pyodide, JSON/YAML/TOML, CSV). Diff view. Export menu. Detach-to-window. Goal: artifact completeness.

**Weeks 9–10:** Skills catalog (18 skills), agent mentions (6 mentions), MCP client + three in-process servers, BYOK keychain integration, Helios as MCP server. Goal: ecosystem features.

**Weeks 11–12:** Memory panel, cross-session artifact discovery, settings panel, packaging, notarization, auto-updater, public alpha release. Goal: ship.

After v1 (weeks 13+):
- Ghost text in the composer (port from PilotSpace)
- Yjs collaborative artifacts (v2 scope)
- Memory graph view (v1.1)
- Additional skill templates from community
- Pyodide extended package support
- SQL executor with database connections
- Automation scheduling (nightly artifact generation)

### 10.5 The honest trade-offs

**Electron alternative.** Many engineers will reach for Electron because "Tauri is risky." Tauri 2 is production-ready (launched stable in late 2024). The smaller binary and native Rust embedding are worth the Tauri-specific risk.

**Pyodide for Python artifacts.** Pyodide has limitations — slower startup than native Python, package ecosystem is constrained, no arbitrary C-extensions in v1. The alternative (shipping a Python subprocess) adds a large dependency and fights the "one binary" principle. We accept Pyodide limitations as the right trade for v1.

**MVCC artifact storage has space costs.** Every version is stored forever (soft-delete only). Heavy users will accumulate GB of version history. Mitigation: compaction policy that keeps every version for 30 days, then keeps only major-milestone versions beyond. Configurable in settings.

**Chat-first means chat-bound.** Users who want a standalone editor will find the chat context pane always present. We're opinionated that chat should be the primary surface; users who want a pure editor have VS Code, Cursor, Zed.

**v1 is single-user.** No collaborative editing, no shared workspaces, no team features. This is scope discipline, not architectural lock-in — v2 adds Yjs and optional cloud sync.

**Helios integration requires path dependencies during alpha.** The Helios crates are path-referenced from a sibling repo until Helios publishes to crates.io. The build setup documents this clearly; post-alpha shifts to published crate versions.

---

*End of Helios Artifact Studio blueprint.*
