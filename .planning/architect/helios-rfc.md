# Helios RFC

**Status:** Draft
**Version:** 0.1.0
**Depends on:** Lunaris ≥ 0.1.0 (which depends on Moon ≥ 0.1.0)
**Target GA:** Q4 2026

---

## 1. Summary

Helios is a Claude-Code-class agent harness: a Rust core + Python/TypeScript SDKs + a `ratatui` TUI. It is informed by the `yasasbanukaofficial/claude-code` reverse-engineered architecture (which itself is a mirror of leaked Anthropic source) and structured around the four **deepagents** primitives — **planning tool**, **subagents with isolated context**, **memory-backed state**, **detailed prompts** — with one substitution: **Lunaris replaces deepagents' mock filesystem as the agent's persistent state**. The model sees the same ergonomic `read_file`/`write_file`/`ls`/`grep` surface, but behind it is a bi-temporal, queryable, consolidatable memory engine.

---

## 2. Why a new harness

The existing options each fail in a specific way:

- **Claude Code** is proprietary, Node-based, and single-tenant. Copying it loses licensing, maintenance, and platform stories.
- **LangGraph / deepagents** are excellent frameworks but not harnesses — no TUI, no sandbox story, no permission cascade, no MCP server, no control plane.
- **CrewAI / AutoGen** encode specific orchestration patterns (role-based, group chat) that are narrower than the Claude-Code tool-driven loop.
- **Letta** is memory-first but assumes self-editing blocks as the only memory model; it is a memory system, not a harness.
- **OpenHands** is a strong code-agent but doesn't generalize to non-code workloads and has a heavy Docker-first footprint.

Helios's bet: **copy Claude Code's loop + deepagents' four primitives + add a real memory engine + a real control plane + Rust for the core.**

---

## 3. Rust core decision

- **Single binary.** `cargo install helios` yields one binary; `helios` is the CLI, the TUI, and the SDK bridge.
- **Crash safety.** Rust eliminates the class of bugs (dangling free, use-after-free) that silently corrupt JSONL transcripts in a Node harness.
- **Low latency.** TUI rendering (ratatui) is measured at 10× lower CPU than ink/React-on-terminal for equivalent scene complexity.
- **Embed-in-process.** Moon and Lunaris embed into Helios for SDK mode — three processes become one, three failure domains become one.

---

## 4. "The product is the model"

Boris Cherny's observation about Claude Code is the architectural North Star: scaffolding should be minimal, the model should drive, and the tool surface should be rich. Helios does not ship a plan/executor split, a DAG engine, or a rules-based orchestrator. It is a **while(tool_calls) { dispatch }** loop.

---

## 5. The four deepagents primitives — inherited

### 5.1 Planning: `TodoWrite` as prompt-shaping no-op

A tool whose `handler` writes to `SessionState.todos` and does nothing else. Its purpose is its presence: the model, seeing `TodoWrite` in the toolset and reading its lengthy description, produces structured plans. Harrison Chase on deepagents: *"Funnily enough — this doesn't do anything! It's basically a no-op. It's context engineering strategy to keep the agent on track."* We inherit this verbatim.

### 5.2 Subagents: `Task` tool spawns child Helios process

`Task(description, subagent_type)` spawns a **child Helios process** (optionally `tokio::spawn` for in-process fast mode). Child receives a **filtered state snapshot** (excludes messages, todos — only files/memory propagate) and a fresh `messages = [user(description)]`. Only the **final assistant message** returns to the parent. Depth cap = 3. Parallel dispatch via `futures::join_all`.

### 5.3 Memory-backed state instead of mock FS

This is the key substitution. deepagents holds `files: dict[str, FileData]` in graph state; that dict becomes ephemeral unless backed by a LangGraph `Store`. Helios replaces this with **Lunaris Episodes / Chunks / Facts** as the durable backing store. The same tools (`Read`, `Write`, `Edit`, `Ls`, `Grep`, `Glob`) are exposed — and the model is trained-via-prompt to use those names — but the operations are structured writes to Lunaris:

- `Write(path, content)` → `Episode` insert with `source="helios:fs/{path}"`.
- `Read(path)` → Lunaris recall filtered by `source prefix`.
- `Edit(path, old, new)` → `Episode` insert with patch semantics; old version retained by MVCC.
- `Grep(pattern)` → Lunaris hybrid retrieval.

This makes the agent's state **bi-temporal** (time-travel replay!), **queryable** (semantic search over scratchpad), **consolidatable** (important notes promoted to Facts), and **cross-session** (the next session sees last session's scratchpad).

### 5.4 Detailed prompts

Claude-Code-style hierarchical system prompts: `HELIOS.md` lives at enterprise, user (`~/.helios/HELIOS.md`), project (`./HELIOS.md`), and subdirectory levels. Merged at session start. Tool descriptions are verbatim-ported from deepagents (the long Claude-Code-derived descriptions that contain examples and anti-patterns). We do **not** re-author — that prompt text is a moat.

---

## 6. Why replace the mock FS

deepagents' dict-backed FS has four structural weaknesses:

1. **No persistence across sessions** without wiring a `BaseStore`.
2. **No queryability** — to find "that auth discussion from two weeks ago," the agent has to `grep` a filename it may not remember.
3. **No consolidation** — every note has equal weight forever.
4. **No cross-agent sharing** — each agent has its own dict.

Lunaris fixes all four by design. The tool surface stays the same; the substrate is better.

---

## 7. Claude Code architectural DNA

From the reverse-engineering brief, we adopt:

- **Tool-driven while loop.** No plan/executor split.
- **Files-first session state.** JSONL append-only transcript on disk; Moon KV mirror; Lunaris Episode projection.
- **Hook-gated permissions.** `deny > hook > allow > mode > canUseTool`.
- **MCP-native.** Helios is an MCP client and an MCP server.
- **Subagent depth-3 isolation.** Fresh contexts, filtered state propagation, only-final-message return.
- **Ratatui TUI.** Mirrors Ink's UX (tool-use cards, todo panel, streaming renderer) without React's overhead.

---

## 8. Five-layer permission model

Evaluated first-match-wins:

1. **Deny** rules (scope-merged).
2. **Hook** decisions (PreToolUse command/http/prompt/wasm).
3. **Allow** rules.
4. **Mode** default.
5. **canUseTool** callback (SDK) or user prompt (TUI).

---

## 9. Six permission modes

- `default` — prompt on writes/shell.
- `acceptEdits` — auto-approve edits, prompt on shell.
- `plan` — read-only analysis until `ExitPlanMode`.
- `auto` — widest short of bypass.
- `bypass` — still respects deny rules and directory blacklist.
- `dontAsk` — allowlist-only, no prompting (CI mode).

---

## 10. Three deployment modes

- **SDK**: `pip install helios-sdk` / `npm install @helios/sdk` — embedded Moon + Lunaris in-process.
- **Self-hosted**: Docker Compose or Helm — Moon cluster + Lunaris + Helios + control plane + OPA + Next.js admin UI.
- **Managed cloud**: multi-tenant Helios on dedicated Moon clusters per region; usage-based billing; SOC2/HIPAA.

---

## 11. Open questions

- Model portability: can we support non-Anthropic models as first-class without losing Claude's tool-use quality?
- Sandbox: default to Firecracker (heavy but strong) or bubblewrap (light but Linux-only)? Both pluggable; we default to bubblewrap on Linux, Docker on macOS.
- Cost attribution: tag every token with the subagent id for usage metering. How finely do we attribute to individual hook runs?

---

## 12. Risks

| Risk | Mitigation |
|---|---|
| Claude Code ecosystem lock-in | MCP compatibility + settings.json import path |
| MCP protocol evolution | Pin to 2025-06-18 spec; re-evaluate quarterly |
| Sandbox complexity | Pluggable; ship bubblewrap/Docker/local-PTY; enterprise adds Firecracker |
| Prompt-injection attacks on tool outputs | Policy sidecar (OPA); output sanitizers; dedicated "attack surface" tests |
| Streaming hangs (Claude Code's bug) | StreamWatchdog from day one |
| Context window bloat | Same auto-compaction as Claude Code, plus Lunaris-backed summarization |

---

## 13. Acceptance criteria

- SWE-Bench-Lite solve rate ≥ 50% with Claude Sonnet 4.5.
- τ-Bench (Retail) ≥ 80% success.
- GAIA level-1 ≥ 60%.
- p50 tool-call latency ≤ 20 ms overhead (Helios core, excluding model).
- Single binary ≤ 40 MB (Helios only; Moon/Lunaris embedded adds ~60 MB).
- Chaos: kill mid-tool does not corrupt transcript or memory.

---

## 14. Success metrics (post-GA)

- Adoption: 5,000+ weekly active SDK downloads within 6 months of GA.
- Enterprise: at least 10 self-hosted deployments with ≥ 20 seats within 12 months.
- Compatibility: Claude Code users can import `settings.json` and run a session unchanged.
- Ecosystem: 20+ third-party MCP servers officially compatible; 5+ community recipes.

---

## 15. Product boundaries

**In scope:**
- Agent execution loop, tool dispatch, hooks, permissions.
- MCP client and server.
- Subagent orchestration.
- TUI, headless CLI, SDK (Py/TS/Rust).
- Control plane (tenants, audit, metering, policies).

**Out of scope for v0.1:**
- Training and fine-tuning infrastructure.
- IDE extensions (handled by community initially).
- Mobile clients.
- Real-time voice agents (deferred).

---

## 16. Compatibility posture

- **Claude Code settings.json**: importable via `helios import claude-code --from ~/.claude/settings.json`.
- **MCP servers**: any spec-compliant server (stdio or streamable HTTP) works unchanged.
- **OpenAI Agents SDK**: interop adapter planned for v0.2 (maps Helios tools → OpenAI tool schemas).
- **LangGraph**: graphs can be exported as Helios sessions via `langgraph-to-helios` tool.
