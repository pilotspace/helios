# Zed to AI Harness: Chat-First Enhancement Proposal

**Status:** Draft v0.1
**Date:** 2026-04-24
**Author:** Tin Dang (with Claude synthesis)
**Companion docs:** `helios-rfc.md`, `lunaris-rfc.md`, `moon-rfc.md`, `blueprint.md`

---

## 0. TL;DR

Zed is already about 70% of a Helios-class agent harness. It authored ACP (Agent Client Protocol), ships MCP, supports multiple agents (Claude Code, Gemini CLI, Codex, native), routes across providers, and has a 260 KB agent panel with thread store, diff view, tool permissions, and inline assistant. What it is not, today, is chat-first — the canonical frame is the editor, with the agent as a dockable side panel.

This proposal flips that posture without throwing away Zed's editor strength. It overlays the Helios architecture (typestate session loop, Lunaris-backed bi-temporal memory, five-layer permission cascade, sandbox abstraction, subagent depth-3) onto Zed's existing ACP/MCP plumbing, and reframes the workspace so that the conversation is the primary document and editors/terminals/diffs become attachments of that conversation.

Shape of the work: (1) invert workspace layout into a conversation-primary shell; (2) carve Zed's native agent into a Helios-shaped crate layer and add Lunaris-backed memory; (3) hook the ACP adapter to Helios's session typestate and stream watchdog; (4) add a real sandbox + OPA-style policy layer; (5) keep editor/terminal as first-class panes within the conversation rather than siblings of it.

---

## 1. What Zed is today (grounded read)

Evidence from `crates/`:

| Surface | Zed crate(s) | Size / note |
|---|---|---|
| Workspace shell (dock, pane group, persistence) | `workspace` | `workspace.rs` 573 KB, `dock.rs` 53 KB, `pane.rs` 343 KB |
| Native agent | `agent` | `thread.rs` 159 KB, `tool_permissions.rs` 80 KB, `edit_agent.rs` 52 KB |
| Agent UI (chat surface) | `agent_ui` | `agent_panel.rs` 260 KB / 7,126 lines, `conversation_view.rs` 256 KB, `message_editor.rs` 170 KB, `inline_assistant.rs` 81 KB |
| ACP protocol | `acp_thread`, `agent_servers` | `acp_thread.rs` 189 KB, ACP client, custom adapters, OAuth |
| MCP | `context_server` | MCP client/listener/types |
| External agents | Claude Code, Gemini CLI, Codex, OpenCode via ACP adapters | Zed authored ACP — open standard, JSON-RPC 2.0 over stdio |
| Models | `language_model`, `anthropic`, `google_ai`, `bedrock`, `deepseek`, `codestral`, `copilot_chat`, `copilot` | First-class multi-provider |
| Prompts / rules | `prompt_store` | Rules library |
| Inline AI | `agent_ui/inline_assistant.rs`, `edit_prediction*` | Supercomplete + inline edit |
| Diffs / agent diff | `agent_diff.rs` (80 KB), `buffer_diff` | Review branch diff with agent |
| Thread archive / metadata | `threads_archive_view`, `thread_metadata_store` (145 KB) | Thread history |

Posture today, reading `agent_panel.rs` head: the agent lives in a `Panel` (dockable), reachable by `cmd-?`, with a primary identity of "the side panel". The main split is still editor-first because `workspace`'s central group is a pane group of editors/terminals. The agent thread is a view inside the agent panel, not the workspace's primary document.

This is the single inversion the chat-first brief asks for.

---

## 2. Blueprint at a glance (Helios DNA we want to import)

From `helios-rfc.md` + `blueprint.md`:

1. Tool-driven while loop (no plan/executor split) with typestate session — illegal transitions are compile errors.
2. Four deepagents primitives: `TodoWrite` (prompt-shaping no-op), `Task` subagents (depth <= 3, filtered snapshot, only-final-message return), memory-backed state, HELIOS.md hierarchical prompts.
3. Lunaris substitution — `Read/Write/Edit/Grep/Glob` look identical to Claude Code but back onto a bi-temporal, queryable, consolidatable memory engine (Episode/Chunk/Entity/Relation/Fact/Community on Moon or Postgres+pgvector+AGE).
4. Five-layer permission cascade: deny, then hook, then allow, then mode, then canUseTool (first-match wins).
5. Six permission modes: default, acceptEdits, plan, auto, bypass, dontAsk.
6. MCP-native (client + server).
7. Sandbox abstraction (bubblewrap / Docker / Firecracker pluggable).
8. Stream watchdog on every event — fixes Claude Code's hang class.
9. Checkpoint / replay via Moon MVCC LSN + sandbox snapshot handle (Esc Esc rewind + `--as-of` time travel).
10. Merkle-chained audit log — every tool call, hook, permission decision, memory write.

Zed already has a chunk of this: ACP is an open standard equivalent to Helios's MCP + stream-json posture; `tool_permissions.rs` is a cascade; `context_server` is MCP; the native agent's tool set overlaps Claude Code's. What is missing is memory durability, sandbox, typestate, hooks, audit chain, and chat-first UX.

---

## 3. Gap analysis — Zed vs Helios blueprint

| Helios capability | Zed today | Gap | Priority |
|---|---|---|---|
| Typestate `Session<Idle/Streaming/AwaitingTool/Compacting/Finished>` | Implicit state in `Thread` / `AcpThread`; enum-ish, not compile-checked | Add phantom-typed wrapper around existing `Thread` so illegal transitions are compile errors without breaking ACP | P1 |
| Stream watchdog (45 s idle -> error) | Uses ACP streaming; watchdog behavior depends on transport impl | Add explicit `StreamWatchdog` wrapper in `agent_servers/transport` + `acp_thread` event path | P1 |
| Lunaris-backed memory (bi-temporal Episode / Chunk / Fact) | `thread_metadata_store` (145 KB) + SQLite via `db` crate + in-memory thread | No vector search, no bi-temporal, no consolidation, no cross-session retrieval | P0 |
| `Read/Write/Edit/Grep/Glob` backed by memory engine | These tools dispatch to `fs` crate (real disk) through `tools.rs` | Add a scratchpad layer in front of real-FS: tool writes go through `MemoryPort`; project files still go to `fs` | P1 |
| Five-layer permission cascade | `tool_permissions.rs` (80 KB) has deny/allow/prompt but no hook layer, no OPA | Add `HookEngine` trait + `PreToolUse/PostToolUse/SessionStart/Stop/PreCompact` events; reuse existing rule eval | P1 |
| Six permission modes | Has auto/ask/deny today via profiles (`profile_selector.rs`) | Map existing profiles to Helios modes; add `plan` (read-only), `dontAsk` (CI), `bypass` | P2 |
| Sandbox (bubblewrap/Docker/Firecracker) | Shell-equivalent tool runs in user shell via `terminal` crate | Add `zed_sandbox` trait; ship bubblewrap (Linux), Docker (macOS), Null (dev) | P1 |
| Subagents: `Task` tool spawns child with depth <= 3 | Zed can connect to external agents via ACP but doesn't spawn filtered-context children from the native agent | Add `TaskTool` that spawns `native_agent` in-process with `depth`, fresh message list, filtered memory snapshot | P1 |
| MCP client + server | Client yes (`context_server`). Server no — Zed is a client only | Add `zed --mcp-server` mode so other agents can call `zed.edit`, `zed.search`, `zed.diagnostics` | P2 |
| HELIOS.md hierarchy (enterprise/user/project/subdir) | `.rules` at repo root + `prompt_store` user rules | Extend prompt composition to merge all four levels in documented order | P2 |
| Merkle-chained audit log | Has telemetry but not tamper-evident per-call chain | Add audit writer into Lunaris as a dedicated Episode source | P2 |
| Checkpoint / replay (Esc Esc + `--as-of`) | Edit prediction has limited undo; thread has no checkpointing | Couple Lunaris LSN with lightweight sandbox snapshot (git stash-like) per turn | P2 |
| Chat-first workspace layout | Agent is a dockable panel; editor is central | Invert: conversation becomes central pane; editor/terminal/diff are attachments | P0 |

Two P0 items anchor the rest: (A) chat-first layout, (B) Lunaris-backed memory. Everything else compounds on those.

---

## 4. The inversion — chat-first workspace

### 4.1 What "chat-first" should actually mean in an editor

Three wrong readings:

- Wrong: delete the editor and ship a chat UI. That is Claude Desktop. Zed's code-editing quality is a differentiator; throwing it away is destructive.
- Wrong: make the chat panel take 60% of the screen and shrink the editor. Cosmetic; keybinding flow and file-opening semantics still route through the editor as "the document."
- Wrong: force every action through chat input. That forces a terminal UX onto a GUI.

Right reading: conversations are the primary document class, the way buffers are today. A conversation is persistent, named, searchable, and the central pane of the workspace renders it. Opening a file, running a diff, opening a terminal — these become attachments rendered inside the conversation, or slaved panes the conversation controls. The editor remains first-class, just no longer the root.

Concretely, invert the `workspace` crate's default central item:

```
Before (editor-first):                    After (chat-first):
+------------------------------+          +------------------------------+
| explorer   | editor          |          | convo list | conversation    |
|            | editor          |          |            |   - msg         |
|            | editor          |          |            |   - msg         |
|            |                 |          |            |   - tool_use    |
|            +-----------------+          |            |       - editor  |
|            | terminal        |          |            |       - diff    |
+------------------------------+          |            |   - msg         |
| agent panel (dock)           |          |            +-----------------+
+------------------------------+          |            | input           |
                                          +------------------------------+
```

### 4.2 Implementation path — reuse Zed primitives, rewire the center

Zed already has everything needed:

- `workspace::Pane` / `PaneGroup` can host any item, not just editors.
- `agent_ui::ConversationView` (256 KB) is already a full-featured conversation renderer.
- `workspace::Dock` has left/right/bottom slots.
- `workspace::Item` trait is what makes something a "tab." `ConversationView` should implement it (may already partially — worth checking `conversation_view.rs`).

Changes:

1. `agent_ui::ConversationView` becomes a `workspace::Item` — a regular tab, not a panel-only entity. Already halfway there; finish it.
2. New workspace setting `workspace.default_view = "conversation" | "editor"` gated by a feature flag. When `"conversation"`, `Workspace::new` opens a fresh conversation tab as the first central item instead of a welcome editor.
3. Attachments inline: tool-use blocks that render code/diffs/terminal output get a "pop out to pane" affordance that opens the existing `Editor` / `TerminalView` / `AgentDiff` in the adjacent pane, not a new panel. Already partially exists for agent diff (`agent_diff.rs`); extend to all tool outputs.
4. Left dock becomes conversation list (thread archive) instead of file explorer when mode = conversation; file explorer moves to secondary dock (right or toggleable). This is the biggest UX delta and should be a setting, not a hard flip — many users still want file-first.
5. `cmd-n` opens a new conversation by default in chat-first mode (was: new file).
6. Command palette deep-links: `conversation: archive`, `conversation: branch`, `conversation: export`, `conversation: replay --as-of` — brings Helios's replay UX into the GUI.
7. Input routing: the conversation's message editor already is Zed's `Editor` (see `message_editor.rs`), so slash commands, mentions, multi-file attachments and syntax highlighting in the input come for free. This is Zed's moat — other harnesses ship a textarea.

### 4.3 Keep the editor first-class inside chat

Three things that must keep working in chat-first mode or the inversion fails:

- Jump-to-definition / find references from a code block in the conversation must open the real Editor in the adjacent pane, with the agent's attention still on the conversation. `MentionUri` (in `acp_thread/mention.rs`, 30 KB) is the handle; wire it to workspace open-path actions.
- Real-time diff review (the current `AgentDiff` view) must be reachable with one keystroke from any tool_use block that modified files.
- Terminal stays live. When the agent spawns a shell (sandboxed or not), the terminal view opens in an attachment pane and the user can interact with it mid-turn — already how Zed's `terminal` + `acp_thread::terminal` work today; just make it default visible.

---

## 5. Memory — the Lunaris substitution inside Zed

Zed's `thread_metadata_store.rs` (145 KB) is a solid starting point but is not bi-temporal, not queryable, has no consolidation. Per Helios blueprint section 5.3, this is where the deepagents mock-FS to Lunaris Episode substitution lives.

### 5.1 Two-crate split

Create two new crates in the `zed/crates/` tree:

- `zed_memory` — wraps a `MemoryPort` trait identical to the one in Helios blueprint section 5.1 (`project`, `build_context`, `compact`). Acts as Zed's memory boundary. No storage code.
- `zed_memory_lunaris` — the Lunaris adapter. Depends on `lunaris-core` + `lunaris-storage-pg` OR `lunaris-storage-moon`.

For bootstrap, ship a `zed_memory_sqlite` that mimics Lunaris's Episode/Fact surface on top of SQLite + a local embedding model (`embedding_gemma_768d` weights are small). Keeps the initial release self-contained while Moon ships.

### 5.2 What gets projected to memory

Every agent-loop event:

- `UserPrompt` -> Episode with `source = "zed:user/{session}"`
- `AssistantMessage` (text + tool_use blocks) -> Episode with `source = "zed:assistant/{session}"`
- `ToolResult` -> Episode with `source = "zed:tool/{tool_name}/{session}"`
- `Write`/`Edit` -> Episode with `source = "zed:fs/{path}"` and patch metadata for bi-temporal retrieval
- `TodoWrite` -> stays in session state (prompt-shaping only)

`build_context(session_id, budget_tokens)` returns the last N turns verbatim + semantically-recalled past episodes above a score threshold, fit under the token budget.

### 5.3 Cross-session memory is the killer feature

Two Zed users:

- Alex ships a feature Monday, closes the session. Tuesday opens a new session: "continue where I left off on the OAuth migration." Zed's session memory retrieves Monday's relevant episodes — not the full transcript, the consolidated facts: "decided to use PKCE," "left TODO on refresh-token rotation," "blocked on KeyStore iOS bug". Claude Code today gives Alex nothing on Tuesday.
- Team use: `zed_memory` with a shared `lunaris-storage-pg` backend per project. Everyone's agent sessions contribute episodes into a shared memory scoped by project + redacted per role. Search: "what did the agent learn about our payment service last month?"

This is what makes "AI harness" mean something in a team IDE and it is only achievable if `thread_metadata_store` is replaced (not augmented) by a real memory engine.

---

## 6. Engine — typestate session on top of Zed's existing agent

### 6.1 Don't fork — wrap

`zed/crates/agent/src/thread.rs` is 159 KB and the ACP integration depends on it. The right move is not to rewrite `Thread` but to wrap it in a typestate shell (per blueprint section 4.2):

```rust
// zed/crates/agent/src/session.rs (new)
pub struct Session<S: SessionState = state::Idle> {
    thread: Entity<Thread>,
    turn_idx: u32,
    depth: u8,
    _state: PhantomData<S>,
}

impl Session<state::Idle> {
    pub fn begin_stream(self) -> Session<state::Streaming> { /* consume, rewrap */ }
}
impl Session<state::Streaming> {
    pub fn await_tools(self) -> Session<state::AwaitingTool>;
    pub fn finish(self) -> Session<state::Finished>;
    pub fn cancel(self) -> Session<state::Cancelled>;
}
```

Existing `Thread` keeps doing what it does (data + GPUI notify + ACP streaming); `Session` adds compile-time discipline. Any new code path that takes a `Session<state::Streaming>` cannot accidentally start another stream or finish without passing through `await_tools` when tool_use is the stop reason.

### 6.2 Stream watchdog

Today Zed's ACP transport reads from a child process (Claude Code SDK, Gemini CLI, Codex CLI) over stdio. If that process hangs mid-response, Zed's UI shows a spinning indicator until the user cancels. Add the 45 s idle watchdog (per blueprint section 5.3) in `agent_servers/transport.rs`: every stream event resets a deadline; crossing it surfaces a `StreamTimeout` error to the conversation view with a retry affordance.

Small change (< 100 lines) that closes a high-severity class of bugs upstream has had for months.

### 6.3 Tool dispatch — keep Zed's, add cascade

`tool_permissions.rs` already has deny/allow/prompt. Extend to the Helios five-layer cascade by inserting a Hook layer:

```
deny (rule) -> hook (PreToolUse) -> allow (rule) -> mode -> ask-user (canUseTool)
```

New crate `zed_hooks` mirrors `helios-hooks`:

- `CommandHook` — run a shell command, gated by its own permission.
- `HttpHook` — POST JSON envelope to a URL, read back a decision.
- `WasmHook` — run a `wasmtime` component; deterministic, sandboxed.

User configures hooks in `settings.json` under `agent.hooks.preToolUse[]`, same schema as Claude Code's settings for import parity (blueprint section 16: "settings.json importable").

---

## 7. Sandbox

Today Zed's shell-equivalent tool runs in the user's shell. Fine for a trusted single-user IDE. Not fine once "agent runs commands autonomously for 20 turns" becomes the norm.

Add `zed_sandbox` crate with a trait equivalent to Helios's:

```rust
#[async_trait]
pub trait Sandbox: Send + Sync + 'static {
    async fn exec(&self, cmd: Command, policy: SandboxPolicy) -> SandboxResult;
    async fn snapshot(&self) -> SnapshotHandle;
    async fn restore(&self, handle: SnapshotHandle) -> Result<()>;
}
```

Ship two implementations:

- `SandboxBubblewrap` (Linux) — per-project sandbox with read-only system paths, read-write workspace, restricted net.
- `SandboxDocker` (macOS / fallback) — per-session container; use `bollard` crate already in Helios deps.

Keep `SandboxNull` (passthrough to user shell) as an explicit opt-in for users who want today's behavior — preserves the "Zed is fast and out of your way" ethos while making the default safer.

---

## 8. Subagents inside Zed

Zed today can connect to external agents (Claude Code, Gemini CLI, Codex) via ACP. What it cannot do is have its native agent spawn filtered-context children for a `Task` tool call.

Add `TaskTool` (per blueprint section 7) as a built-in tool for the native agent:

- Spawns an in-process `native_agent` with:
  - fresh `messages = [user(task.description)]`
  - filtered memory snapshot (files/facts only — no parent transcript, no parent todos)
  - `depth = parent.depth + 1`, cap at 3
- Streams only the final assistant message back to the parent's conversation as a tool_result.
- Parallel dispatch across multiple `Task` calls in one turn via `futures::join_all`.

Subagent specs (`.zed/agents/*.toml`) define:

- `name`, `description` (shown to the model in tool schema)
- `model` (override for this subagent — e.g. Haiku for cheap research workers)
- `allowed_tools` (a sub-policy)
- `system_prompt_template`

Three starter specs matching Helios blueprint section 24:

- `deep-research` — Grep/Glob/Read + WebFetch/WebSearch, returns summary
- `code-reviewer` — Read + Grep + Glob + Diff, returns structured findings
- `sdlc-planner` — read-only planning, returns structured plan

Multi-agent demo from Helios blueprint ("supervisor spawns 3 research workers, reduces to final answer") is then a native Zed flow — no shell-out to Claude Code.

---

## 9. Settings.json compat with Claude Code

Per blueprint section 16, Helios commits to importing Claude Code's `settings.json`. Zed can do the same for adjacent config:

```
zed import claude-code --from ~/.claude/settings.json [--scope user|project]
```

Mapping:

| Claude Code key | Zed target |
|---|---|
| `permissions.allow` / `.deny` | `agent.permissions.allow` / `.deny` |
| `hooks.*` | `agent.hooks.*` (new `zed_hooks` config) |
| `mcpServers` | `context_server.*` (already exists — map names) |
| `models.*` | `language_models.*` (already exists — map API key lookup) |
| `env` | respected on agent subprocess spawn |

One command makes Zed a viable Claude Code replacement for anyone who has already invested in that config — a meaningful distribution lever.

---

## 10. Phased roadmap (Zed-specific)

Each phase independently shippable and reversible.

### Phase Z-0 — Chat-first workspace (6–8 weeks)

- `workspace.default_view` setting (editor | conversation).
- `ConversationView` becomes a full `workspace::Item` (close the gaps).
- Left dock hosts conversation list when mode = conversation; file explorer moves right.
- `cmd-n` -> new conversation in chat-first mode.
- Command palette: `conversation: *` actions.
- Feature-flag rollout; no breaking change to editor-first users.

Acceptance: toggle a setting, get a chat-first IDE that preserves all editor features as attachment panes.

### Phase Z-1 — Stream watchdog + typestate session (2 weeks)

- Add `StreamWatchdog` in `agent_servers/transport.rs`.
- Wrap `Thread` in `Session<S>` typestate in `agent` crate.
- Regression tests that kill the ACP child mid-stream; watchdog fires.

Acceptance: no more indefinite spinners on ACP transport failure.

### Phase Z-2 — Memory substrate (10–14 weeks)

- `zed_memory` crate with `MemoryPort` trait.
- `zed_memory_sqlite` adapter (bootstrap, no deps beyond rusqlite + small embedding model).
- Migration path: `thread_metadata_store` writes through `MemoryPort`.
- New `memory:` scheme in `MentionUri` so conversations can reference past episodes.
- Command palette: `memory: search`, `memory: time-travel`.

Acceptance: open a new session Tuesday about last Monday's work; agent recalls relevant facts without the user pasting the old transcript.

### Phase Z-3 — Lunaris adapter + bi-temporal replay (after Lunaris GA)

- `zed_memory_lunaris` adapter depends on `lunaris-core`.
- Replay UX in the conversation view (`--as-of`).
- Shared project memory via `lunaris-storage-pg` for team mode.

Acceptance: "what did the agent know on April 10?" works as a native UI affordance.

### Phase Z-4 — Hooks + sandbox + five-layer cascade (4–6 weeks)

- `zed_hooks` crate (command / http / wasm).
- `zed_sandbox` crate (bubblewrap / docker / null).
- Extend `tool_permissions.rs` to insert the hook layer.
- `claude-code-import` command for settings.json parity.

Acceptance: a user migrates from Claude Code to Zed by running one import command and gets identical permission behavior.

### Phase Z-5 — Native subagents via `Task` tool (3–4 weeks)

- `TaskTool` spawns in-process native agent with depth <= 3.
- Subagent spec loader (`.zed/agents/*.toml`).
- Three starter specs.

Acceptance: native agent can delegate to a `deep-research` subagent without shelling out.

### Phase Z-6 — MCP server mode + audit chain (4 weeks)

- `zed --mcp-server` exposes `zed.edit`, `zed.search`, `zed.diagnostics`, `zed.run-task` to external agents.
- Merkle-chained audit log into Lunaris with a dedicated Episode source.

Acceptance: Claude Code (or any MCP client) can drive Zed as a tool.

---

## 11. Risks & open questions

| Risk | Likelihood | Mitigation |
|---|---|---|
| Chat-first alienates editor-first power users | High | Setting, not a flag day; both modes first-class; chat-first opt-in for a release cycle |
| `thread_metadata_store` rewrite breaks existing thread archive | Medium | Strict migration tests; dual-write during migration; `memory: reindex` command |
| Sandbox breaks common workflows (git, language servers) | Medium | Scoped allowlists; `SandboxNull` opt-out; document escape hatches |
| Embedding model bloat in `zed_memory_sqlite` | Medium | Use quantized `embedding_gemma` (~30 MB); lazy load |
| Typestate wrapper adds verbosity to `Thread` callers | Low | Read-path stays on `&Thread`; typestate only guards transitions |
| ACP/Helios diverge over time | Medium | Keep Helios wire protocol ACP-compatible; both teams own the spec |
| Settings.json import covers 95%, the last 5% is messy | Medium | Emit diagnostics on unsupported keys; ship a compat report |

Open questions worth asking before commit:

1. Scope of "AI harness": Zed becomes Helios with a GUI, or Zed adopts Helios patterns locally while Helios ships as its own CLI+SDK? Proposal assumes the latter (overlay, not merge) because Zed has a separate design center (editor excellence) that Helios's blueprint explicitly leaves out (section 15: "IDE extensions handled by community initially"). Confirm intent.
2. Chat-first default or opt-in? Proposal says opt-in via setting to avoid destroying existing users' muscle memory; alternative is a separate "Zed AI" channel that ships chat-first by default.
3. Team memory — single tenant per project or multi-tenant per org? Lunaris storage port supports both; Zed's `client` / `channel` / `collab` crates suggest per-org is the more natural framing. Affects Phase Z-3 scope.
4. Model portability stance: keep Zed's multi-provider priority (OpenAI, Anthropic, Google, local via Ollama) or follow Helios's "Claude is priority model" posture? Proposal: stay provider-neutral — it is a distribution advantage.
5. Do we want `zed_memory_sqlite` at all, or skip to Lunaris? SQLite keeps the bootstrap self-contained but doubles the memory-engine implementation work. If Lunaris GA lands before Phase Z-2, skip it.

---

## 12. What this is *not*

- Not a fork of Zed. Every change above is additive or behind a setting. An editor-first user on main sees no behavior change.
- Not a dumb port of Helios. Helios's Rust workspace has 15 crates for a CLI + SDK + TUI. Zed already has 232 crates. We borrow patterns (typestate, memory substrate, hooks cascade, sandbox trait), not the crate layout.
- Not a replacement for external agents. Claude Code, Gemini CLI, Codex CLI continue to work via ACP exactly as they do today. Zed's native agent becomes sibling-class with them, plus a harness that runs them.
- Not a replacement for Helios CLI. Helios ships for teams that want terminal/SDK-first agents. Zed with this proposal ships for teams that want IDE-native agents. Shared substrate is Lunaris + memory schema + settings.json.

---

## Sources

- [Zed — Agent Client Protocol](https://zed.dev/acp)
- [External Agents in Zed (Claude Code, Gemini CLI, Codex)](https://zed.dev/docs/ai/external-agents)
- [Claude Code: Now in Beta in Zed (Zed blog)](https://zed.dev/blog/claude-code-via-acp)
- [Zed debuts Agent Client Protocol to connect AI coding agents to any editor](https://tessl.io/blog/zed-debuts-agent-client-protocol-to-connect-ai-coding-agents-to-any-editor/)
- [Is Zed ready for AI power users in 2026?](https://www.builder.io/blog/zed-ai-2026)
- [ACP Agent Registry Live (JetBrains AI blog)](https://blog.jetbrains.com/ai/2026/01/acp-agent-registry/)
- Local: `helios-rfc.md`, `lunaris-rfc.md`, `moon-rfc.md`, `blueprint.md` (this repo)
- Local: `zed/crates/{agent,agent_ui,acp_thread,agent_servers,context_server,workspace}` (code inspection)
