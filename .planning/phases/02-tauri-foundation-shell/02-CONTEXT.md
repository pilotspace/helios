# Phase 2: Tauri Foundation & Shell - Context

**Gathered:** 2026-04-25
**Status:** Ready for planning
**Mode:** Auto-generated (infrastructure + design system phase)

<domain>
## Phase Boundary

Establish a buildable Tauri 2 desktop application in `studio/` with:
- `studio/src-tauri/` as a Cargo workspace member consuming helios-engine as path dep
- `studio/src-ui/` as a pnpm workspace with React 19 + Vite + Zustand
- AppState with service managers as Tauri managed state
- `Channel<StudioEvent>` IPC bridge streaming events from Rust to React
- Specta v2 TypeScript binding generation from Rust types
- Design system tokens (Geist fonts, OKLCH warm-dark palette, shadcn/ui, 4px grid)
- Three-column shell layout (sidebar | chat | artifact pane)

</domain>

<decisions>
## Implementation Decisions

### Workspace Structure
- `studio/src-tauri/Cargo.toml` joins the root Cargo workspace
- `studio/src-ui/package.json` is the pnpm workspace for the frontend
- Helios engine crates consumed as `path = "../crates/helios-engine"` etc.
- Tauri plugins: keychain, updater, dialog, fs, notification

### Tauri Backend (src-tauri)
- `AppState` struct holds `SessionManager`, `ArtifactManager`, `McpService`, `ModelService`
- One `ActiveSession` per conversation with its own `CancellationToken` tree
- `Channel<StudioEvent>` for streaming — NOT emit/listen (listener-churn bug)
- Tauri capability-based permissions for IPC commands
- `StudioEvent` enum: TokenChunk, AssistantMessage, ToolDispatch, ToolResult, ArtifactCreated, ArtifactUpdated, PhaseStart, PhaseComplete, Recalled, ApprovalRequest, CostUpdate, SessionResumed, Error

### Frontend (src-ui)
- React 19 + Vite (no Next.js — no SSR in Tauri)
- Zustand for state management (lighter than MobX, explicit IPC-event-to-store reducers)
- TanStack Query for server-state-like data (session lists, MCP registry)
- shadcn/ui new-york preset with Radix UI primitives
- Tailwind v4 with `@theme` OKLCH tokens
- Specta v2 generates TS bindings at build time via `build.rs`

### Design System Tokens (from UI-SPEC)
- Geist Sans (UI body), Geist Mono (code), Fraunces (editorial)
- Warm-dark default: `--bg-deep: #0F0E0D`, `--accent: #E8833A`, `--fg-primary: #F5F1EB`
- Light mode: `--bg-deep: #FAF8F4`, `--accent: #C06020`
- 4px grid with documented exceptions per UI-SPEC
- Accent in exactly 5 places (send button, active nav, selection, progress, memory chip)

### Shell Layout
- Sidebar: 280px default, 56px icon rail collapsed
- Chat pane: flex-1, max-width 720-760px for messages
- Artifact pane: hidden default, 40% soft-open, pin to 100%
- Gutter: 6px draggable

### Claude's Discretion
- Tauri version pinning (use latest stable 2.x)
- Specta version (use latest v2 compatible with Tauri 2)
- pnpm workspace configuration details
- Vite configuration specifics
- Whether to use `@tauri-apps/cli` v2 or custom build script

</decisions>

<code_context>
## Existing Code Insights

### Reusable Assets
- `crates/helios-engine/` — the embedded engine library (11 crates)
- `crates/helios-core/src/event.rs` — AgentEvent enum (base for StudioEvent mapping)
- `Cargo.toml` (workspace root) — existing workspace configuration to extend

### Established Patterns
- Workspace Cargo.toml uses `[workspace.dependencies]` for centralized version management
- Edition 2024, MSRV 1.94
- `#![warn(missing_docs)]` on public crate roots
- Release profile: opt-level 3, lto fat, codegen-units 1, panic abort, strip true

### Integration Points
- `studio/src-tauri/Cargo.toml` must join `[workspace.members]` in root Cargo.toml
- `helios-engine` consumed as path dep for `helios_engine::run()`, `AgentContext`, etc.
- `helios-core` consumed for `AgentEvent`, `Session<S>`, `StudioEvent` mapping
- Specta v2 TypeScript bindings generated from Rust `#[derive(specta::Type)]` types

</code_context>

<specifics>
## Specific Ideas

- Use `cargo tauri init` to scaffold the Tauri project, then customize
- The UI-SPEC at `02-UI-SPEC.md` has complete token values — use as source of truth
- Blueprint v1.0 §2 has the full workspace layout and component tree
- PilotSpace ChatView SSE event taxonomy maps to StudioEvent variants

</specifics>

<deferred>
## Deferred Ideas

None — this is the foundation phase, everything in scope is required.

</deferred>
