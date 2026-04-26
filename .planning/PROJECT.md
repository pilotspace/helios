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
- Tauri 2 desktop shell with Helios engine embedded as library
- Chat-first interface (ChatView, composer, slash commands, @mentions, streaming, model selection)
- Multi-artifact surface (tab strip, drag gutter, 9 renderers, Preview/Code, version timeline)
- Real diff & inline editing (side-by-side diff, per-hunk accept, element picker, surgical regeneration)
- Memory surface (project-scoped, citation chips, toast-with-undo, cross-session recall, incognito)
- Agent surface (plan mode, 4-option approval, todo panel, subagent pills, checkpoints, rewind, permissions, kill switch, cost ticker)
- BYOK model providers (Anthropic, OpenAI, Gemini, Ollama/vLLM, OS keychain)
- MCP integration (external client stdio+HTTP+OAuth, 3 in-process servers: artifact, session, memory)
- Settings & polish (Cmd+K palette, shortcuts, warm dark + light themes, design system)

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
*Last updated: 2026-04-25 — v1.0 Helios Studio milestone started. Engine foundation (v0.1.0-alpha, 96% complete) archived. Studio scope: Tauri 2 desktop alpha with chat-first interface, multi-artifact surface, real diff, memory with citations, agent progressive disclosure, BYOK, MCP.*
