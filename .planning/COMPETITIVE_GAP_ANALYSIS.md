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
| Session persistence to disk | JSONL files, 30-day retention | Yes | **IN-MEMORY ONLY** | **GAP** |
| Resume past sessions | /resume command + picker | Yes | UI exists, backend RAM-only | **GAP** |
| Multi-model support (BYOK) | Anthropic + Bedrock + Vertex | OpenAI | 8 providers wired | DONE |
| Model picker | Meta+P | Fixed | UI exists (Auto toggle) | PARTIAL |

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
| Bash execution | Yes (sandboxed) | Yes | **NOT IMPLEMENTED** — no tool dispatch | **GAP** |
| File read/write/edit | Yes | Yes | **NOT IMPLEMENTED** — no tool dispatch | **GAP** |
| Web search | Yes (Anthropic beta) | Yes | Not implemented | **GAP** |
| Web fetch | Yes | N/A | Not implemented | **GAP** |
| Tool registry + dispatch | Yes (40+ tools) | Yes | **Backend exists** (helios-tools crate) but **not wired to studio** | **GAP** |

### Memory

| Feature | Claude Desktop/Code | Codex | Helios | Status |
|---|---|---|---|---|
| Project memory (CLAUDE.md) | Yes (hierarchical) | N/A | In-memory only, not persisted | **GAP** |
| Auto-memory extraction | Yes (memdir) | N/A | UI + IPC exists, storage RAM-only | PARTIAL |
| Memory citations | N/A | N/A | Real (citation chips, expand) | DONE |
| Incognito mode | N/A | N/A | Real | DONE |
| Context compaction | Yes (auto-compact) | N/A | Backend exists (helios-engine) | PARTIAL |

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
| Auto-updater | N/A | N/A | Scaffold only | PARTIAL |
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

## Priority Gaps (ordered by impact)

### P0 — Ship-blocking

1. **Session persistence** — Everything is RAM-only. App restart = all data lost. Claude Code persists as JSONL files with 30-day retention. This is the single biggest UX gap.

2. **Tool dispatch** — Helios has a `helios-tools` crate with tool definitions but they're not wired through the `send_message` pipeline. Without tools, the AI can't read/write files, run code, or search. Claude Code ships 20+ tools. Codex ships file + terminal tools.

### P1 — Competitive parity

3. **Context window management** — No auto-compact in the studio pipeline. Claude Code auto-compacts when approaching context limit. Without this, long conversations will fail.

4. **Hook system** — Claude Code has 25+ hook events for extensibility. Helios has the engine-level hook infrastructure but it's not wired to studio.

### P2 — Nice-to-have

5. **Voice input** — Claude Code has push-to-talk. Not planned for Helios v1.
6. **Vim mode** — Claude Code has it. Not in Helios scope.
7. **Plugin/skill marketplace** — Claude Code has it. Deferred.

---

## What Helios Does Better Than Claude Code

1. **Artifact system** — Claude Code has zero artifact support. Helios has 10+ renderers, MVCC versioning, diff view, element picker. This is the core differentiator.
2. **Visual settings** — Linear-style settings panel vs CLI /config command.
3. **Onboarding** — Greeting + suggestion chips + first-launch screen vs bare terminal.
4. **Command palette** — cmdk fuzzy search vs slash commands.
5. **Theme system** — Dark/light/system with live toggle vs /theme command.
6. **MCP UI** — Visual server management vs config file editing.
7. **Agent UX** — Phase groups, subagent pills, cost ticker, spend cap — none exist in Claude Code's UI layer.
