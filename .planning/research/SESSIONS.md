# Claude Code Session Lifecycle — Pattern Catalog for Helios Studio

**Research date:** 2026-04-25  
**Source:** `/Users/tindang/workspaces/tind-repo/claude-code/` (read-only reference)  
**Purpose:** Inform Helios Studio session management, IPC bridge, and query loop design.  
**Consumer:** Requirements definition + roadmap planning for v1.0 Helios Studio milestone.

---

## Executive Summary

Claude Code's session lifecycle is built around three interlocking layers: (1) a **JSONL transcript store** that makes every session resumable and forkable via a parentUuid linked-list chain, (2) a **`query` / `queryLoop` async-generator state machine** that runs model streaming, tool dispatch, compaction, and stop-hooks inside a single infinite `while(true)` loop driven by `state = {...}; continue`, and (3) an **AbortController propagation tree** that cancels streaming and tool execution atomically. Claude Code has no typestate — it uses mutable boolean flags (`needsFollowUp`, `hasAttemptedReactiveCompact`) and a mutable `State` struct instead. Helios Studio already has a better foundation — the `Session<S>` typestate — and should keep it while adopting Claude Code's concrete patterns for context management, streaming output, tool dispatch, and cancellation.

---

## Pattern 1: QueryEngine — One Engine Per Conversation, Persist State Across Turns

**File:** `QueryEngine.ts:184–208`

**What:** `QueryEngine` is a class with a single `submitMessage()` async-generator method. It owns `mutableMessages: Message[]`, a single `AbortController`, accumulated `totalUsage`, and `permissionDenials`. Each `submitMessage()` call starts a new turn in the same conversation; messages accumulate across turns without resetting.

**Why it exists:** Separates "one conversation" from "one turn." The engine is created once per session. `submitMessage()` is called N times (once per user message). The engine's `mutableMessages` array is the in-memory conversation history that feeds each new API call. Separating engine lifetime from turn lifetime avoids rebuildling all context on every turn.

**Concrete details:**
- `constructor` takes `QueryEngineConfig` with `tools`, `commands`, `mcpClients`, `initialMessages`, `getAppState`, `setAppState`, `abortController`
- `this.mutableMessages = config.initialMessages ?? []` — history starts empty or with resumed messages
- `this.abortController = config.abortController ?? createAbortController()` — one signal for the whole conversation
- At `submitMessage` entry: `this.discoveredSkillNames.clear()` — turn-scoped cleanup; cross-turn state (messages, abort, usage) is untouched
- The `query()` function (lower level) is called per turn: `for await (const message of query({messages, systemPrompt, ...}))` at `QueryEngine.ts:675`

**Helios Studio adaptation:**  
The `Session<S>` typestate in `helios-engine` already models this. In the Tauri IPC bridge, create one `QueryEngine`-equivalent per session (one `Session<Idle>` instance that advances through phases). The Tauri `AppState` should hold a `HashMap<SessionId, ActiveSession>` where `ActiveSession` wraps the engine handle + abort handle + phase state. Do NOT create a new engine on every user message — preserve history across turns exactly as Claude Code does.

---

## Pattern 2: query() / queryLoop() — Infinite While-Loop State Machine

**File:** `query.ts:219–1700` (the entire query loop)

**What:** The main loop is `while (true)` with a mutable `state: State` object that is replaced wholesale (`state = { ...next }; continue`) at every continuation point. The `State` struct tracks:
```typescript
type State = {
  messages: Message[]
  toolUseContext: ToolUseContext
  autoCompactTracking: AutoCompactTrackingState | undefined
  maxOutputTokensRecoveryCount: number
  hasAttemptedReactiveCompact: boolean
  maxOutputTokensOverride: number | undefined
  pendingToolUseSummary: Promise<...> | undefined
  stopHookActive: boolean | undefined
  turnCount: number
  transition: Continue | undefined  // WHY the previous iteration continued
}
```

**Why it exists:** Each iteration of the loop is one streaming request. The same turn may require multiple iterations for: context compaction, max-output-tokens recovery, stop-hook blocking errors, reactive compact retry, context collapse drain. The `transition` field records WHY the last iteration continued — useful for tests and for preventing infinite spirals (e.g. `hasAttemptedReactiveCompact` prevents compact→retry→compact loops).

**Loop exit conditions (Terminal returns):**
- `{ reason: 'completed' }` — model finished, no tool use, stop hooks passed
- `{ reason: 'aborted_streaming' }` — user cancelled during streaming
- `{ reason: 'aborted_tools' }` — user cancelled during tool execution
- `{ reason: 'blocking_limit' }` — token window too large, no auto-compact
- `{ reason: 'prompt_too_long' }` — 413 after all recovery paths exhausted
- `{ reason: 'image_error' }` — image too large even after reactive compact
- `{ reason: 'model_error', error }` — unexpected throw from model call
- `{ reason: 'max_turns' }` — turn limit reached
- `{ reason: 'hook_stopped' }` — stop hook explicitly prevented continuation
- `{ reason: 'stop_hook_prevented' }` — preventContinuation flag from hook

**Helios Studio adaptation:**  
The `Session<S>` typestate makes transitions explicit at compile time — that is superior to Claude Code's mutable booleans. Map the `Terminal` reason enum onto a corresponding `Session<Finished>` or `Session<Cancelled>` state. The `transition` field has a Helios analog: the `VerifyReport` passed from Verifier→Reflect already records why a phase ended. Extend `HeliosSessionState` to carry a `PhaseExitReason` for debugging. The infinite-loop pattern (`while(true)` + `state = next; continue`) is correct and should be ported to the Tauri IPC service layer as a Rust `loop { ... }` inside a `tokio::spawn` task.

---

## Pattern 3: saw_tool_use_block / needsFollowUp — The Loop-Exit Signal

**File:** `query.ts:554–558` (critical invariant comment + declaration)  
**File:** `query.ts:829–835` (set during streaming)

**What:** Claude Code explicitly documents that `stop_reason === 'tool_use'` from the API is unreliable:

```typescript
// Note: stop_reason === 'tool_use' is unreliable -- it's not always set correctly.
// Set during streaming whenever a tool_use block arrives — the sole
// loop-exit signal. If false after streaming, we're done (modulo stop-hook retry).
const toolUseBlocks: ToolUseBlock[] = []
let needsFollowUp = false
```

The `needsFollowUp` flag is set to `true` at `query.ts:834` inside the streaming for-loop when any `tool_use` content block arrives in an assistant message:

```typescript
if (msgToolUseBlocks.length > 0) {
  toolUseBlocks.push(...msgToolUseBlocks)
  needsFollowUp = true
}
```

After streaming completes, the decision to continue the loop (execute tools and recurse) or terminate is entirely based on `needsFollowUp`, NOT on `stop_reason`.

**Why it exists:** The Anthropic API does not guarantee `stop_reason === 'tool_use'` in all cases (streaming edge cases, provider differences). The content-block presence test is the only reliable signal.

**Helios Studio adaptation:**  
In the Rust streaming layer, apply the same rule: track `saw_tool_use_block: bool` — set to `true` when any `ContentBlock::ToolUse` arrives in the stream. At `message_stop`, route to `Session<AwaitingTool>` if `saw_tool_use_block`, else route to `Session<Verifying>`. Do NOT rely solely on `stop_reason`. This is already documented in `REFERENCES.md` as a correctness invariant from Claude Code.

---

## Pattern 4: Streaming Tool Execution — Concurrent Dispatch During Stream

**File:** `query.ts:561–568` (StreamingToolExecutor instantiation)  
**File:** `query.ts:839–862` (feeding tools during streaming)

**What:** A `StreamingToolExecutor` is created at the start of each iteration. As assistant message chunks arrive (inside the `for await` streaming loop), tool blocks are fed to the executor immediately — they begin executing concurrently while the model continues generating text:

```typescript
if (streamingToolExecutor && !toolUseContext.abortController.signal.aborted) {
  for (const toolBlock of msgToolUseBlocks) {
    streamingToolExecutor.addTool(toolBlock, message)
  }
}
// Collect completed results mid-stream
for (const result of streamingToolExecutor.getCompletedResults()) {
  yield result.message
  toolResults.push(...)
}
```

After streaming ends, `streamingToolExecutor.getRemainingResults()` drains any tools still running.

**Why it exists:** Eliminates serial latency between model finishing and tools executing. Read-only tools (FileRead, Grep) can complete during the model's generation phase, cutting perceived turn latency.

**Helios Studio adaptation:**  
In `helios-tools`, the `Sandbox::exec` call is already async. Wire tool dispatch to begin as soon as `ContentBlock::ToolUse` arrives in the stream — don't wait for `message_stop`. Use `tokio::task::spawn` per tool block; collect handles in a `Vec<JoinHandle<ToolResult>>`. Check abort signal before each spawn. For the Tauri IPC: stream `tool_dispatch` events to the frontend immediately so the progress UI can show tools running concurrently with streaming text.

---

## Pattern 5: AbortController Propagation Tree — Cancellation Architecture

**File:** `utils/abortController.ts:1–99` (the full file)

**What:** Two functions implement the cancellation tree:

1. `createAbortController(maxListeners = 50)`: Wraps `new AbortController()` with `setMaxListeners` to prevent Node.js listener warnings when many components attach to the same signal.

2. `createChildAbortController(parent, maxListeners?)`: Creates a child that automatically aborts when the parent aborts. Uses `WeakRef` for BOTH directions to prevent GC retention:
```typescript
const weakChild = new WeakRef(child)
const weakParent = new WeakRef(parent)
const handler = propagateAbort.bind(weakParent, weakChild)
parent.signal.addEventListener('abort', handler, { once: true })
// Auto-cleanup child listener:
child.signal.addEventListener('abort', removeAbortHandler.bind(...), { once: true })
```

**Cancellation propagation path in query.ts:**
- User hits Ctrl+C → aborts parent `AbortController`
- During streaming: `toolUseContext.abortController.signal.aborted` checked after each streaming message
- `query.ts:1015–1051`: If aborted mid-stream, `streamingToolExecutor` generates synthetic `tool_result` blocks for in-flight tools (avoids orphan tool_use without tool_result, which the API rejects)
- Yields `createUserInterruptionMessage({ toolUse: false })` unless reason is `'interrupt'` (submit-interrupt case)
- Returns `{ reason: 'aborted_streaming' }`
- During tool execution: `query.ts:1484–1516`: Same check after tool batch; yields `createUserInterruptionMessage({ toolUse: true })`; returns `{ reason: 'aborted_tools' }`

**Helios Studio adaptation:**  
Use `tokio_util::CancellationToken` (already in `helios-core` trait signatures) instead of `AbortController`. Create a token tree: session-level token → turn-level token → tool-level tokens. The Tauri `kill_switch` IPC command cancels the session-level token. The `StreamWatchdog` in `helios-engine` (45s idle timeout) cancels the turn-level token. Each tool gets a child token. On cancellation mid-tool: generate synthetic `ToolResult::Error("Interrupted")` for every in-flight tool to maintain the invariant that every `ToolUse` has a matching `ToolResult`. This matches the Claude Code pattern exactly.

---

## Pattern 6: Session Persistence — JSONL Transcript with parentUuid Chain

**File:** `utils/sessionStorage.ts:2069–2094` (`buildConversationChain`)  
**File:** `utils/sessionStorage.ts:3869–3932` (`getLastSessionLog`)  
**File:** `bootstrap/state.ts:468–478` (`switchSession`)

**What:** Sessions are stored as JSONL files at `~/.claude/projects/<sanitized-cwd>/<sessionId>.jsonl`. Each entry is a `TranscriptMessage` with a `parentUuid` field pointing to the previous message. On resume, `buildConversationChain` walks the parentUuid linked list from the latest leaf backwards to reconstruct the conversation:

```typescript
export function buildConversationChain(
  messages: Map<UUID, TranscriptMessage>,
  leafMessage: TranscriptMessage,
): TranscriptMessage[] {
  const transcript: TranscriptMessage[] = []
  let currentMsg: TranscriptMessage | undefined = leafMessage
  while (currentMsg) {
    transcript.push(currentMsg)
    currentMsg = currentMsg.parentUuid
      ? messages.get(currentMsg.parentUuid)
      : undefined
  }
  transcript.reverse()
  return recoverOrphanedParallelToolResults(messages, transcript, seen)
}
```

`switchSession(sessionId, projectDir)` atomically updates the global `STATE.sessionId` and `STATE.sessionProjectDir` together — they are never set independently to prevent drift.

Session forking works by starting a new session that copies the parent's transcript. Forked messages carry `parentUuid` pointing into the parent session's chain; on fork-resume, `loadSessionFile` uses `--fork-session` semantics to re-stamp messages with the new sessionId while keeping parentUuid intact.

**Helios Studio adaptation:**  
Helios has a far better answer here: **Lunaris MVCC**. Instead of JSONL + parentUuid chains, every `Episode` is written to Lunaris with a `HybridLogicalClock` timestamp. Resume is a temporal query: `lunaris.query_at(session_id, hlc_timestamp)`. Fork is creating a new `session_id` and copying the HLC range of the parent session — Lunaris's MVCC semantics make branching free (copy-on-write). The parentUuid linked-list is a TS workaround for lack of proper MVCC storage. Do NOT port JSONL to Helios — use Lunaris Episodes as the source of truth. The Tauri IPC `session_resume` command should reconstruct context by querying Lunaris, not walking a file.

---

## Pattern 7: Session Resume — Loading State from Disk

**File:** `utils/sessionStorage.ts:3869–3932` (`getLastSessionLog`)  
**File:** `coordinator/coordinatorMode.ts:49–78` (`matchSessionMode`)

**What:** `getLastSessionLog(sessionId)` calls `loadSessionFile`, finds the most recent non-sidechain message, runs `buildConversationChain` from it, and returns a `LogOption` with `messages`, `contentReplacements`, `contextCollapseCommits`, `worktreeSession`, etc. The REPL then calls `switchSession(sessionId)` to make this the active session, and initializes `QueryEngine` with `initialMessages` set to the loaded transcript.

`matchSessionMode` checks whether the resumed session was in `coordinator` or `normal` mode and adjusts the environment variable, yielding a warning if switched. This preserves coordinator mode across resume.

For subagent resume, `loadAgentTranscript(sessionId, agentId)` loads sidechain messages filtered to that agentId.

**Helios Studio adaptation:**  
Resume sequence for Helios Studio:
1. IPC command `session_resume(session_id)` hits Tauri backend
2. `LunarisPort::recall(session_id, limit=N)` fetches recent Episodes
3. Convert Episodes to `Vec<Message>` for `helios-engine` (already typed via `helios-core`)
4. `Session<Idle>::resume(messages)` transitions to `Session<Planning>` with loaded context
5. Emit `session_resumed` IPC event to frontend with the loaded message count and last phase
6. If the session was in `Compacting` state at shutdown (mid-compact), surface a warning: "Session may have incomplete compaction — continuing from last safe point."

The `matchSessionMode` coordinator-mode check has a direct parallel: if the resumed session's last `Episode` has `phase: Verifying`, resume into `Session<Verifying>` not `Session<Idle>`.

---

## Pattern 8: Context Compaction — Proactive, Reactive, and Micro

**File:** `query.ts:453–543` (autocompact check), `query.ts:453` (comment)  
**File:** `query.ts:413–447` (microcompact), `query.ts:397–410` (snip)

**What:** Three compaction tiers run before each API call in this order:
1. **Snip** (`HISTORY_SNIP` feature flag): removes old tool results beyond a sliding window
2. **Microcompact**: removes individual old tool results whose summaries already exist
3. **Autocompact**: when within 80% of context limit, runs a full summarization via a forked agent

Reactive compact runs *after* a 413 Prompt Too Long error is received — it attempts compact on the fly, retries, and if still failing, surfaces the error. Two boolean guards prevent spirals: `hasAttemptedReactiveCompact` and `state.transition?.reason !== 'collapse_drain_retry'`.

The `transition` field on `State` records WHY the loop continued — specifically to detect when an iteration was a retry-after-compact and prevent looping.

**Helios Studio adaptation:**  
Helios has Lunaris-based compaction already (`helios-engine` `Compacting` state). The key lesson from Claude Code:
- Compact fires BEFORE the API call, not after a failure (proactive > reactive)
- Keep a `compaction_attempt_count: u32` guard in `SessionState` to prevent infinite compact spirals
- After compact, do NOT surface the event as an error to the user — yield a `phase_boundary: compacted` UI event so the frontend shows "context condensed" in the timeline, not an error
- Microcompact (removing stale tool results) is a cheap win — implement as part of `helios-engine`'s `Act` phase prep, dropping tool results from turns > N that have a `ToolUseSummary` Episode in Lunaris

---

## Pattern 9: Coordinator Mode — Hierarchical Multi-Agent Sessions

**File:** `coordinator/coordinatorMode.ts:36–109`

**What:** When `CLAUDE_CODE_COORDINATOR_MODE=1`, the main session takes on a "coordinator" role. The coordinator's system prompt describes its role as orchestrating workers via `AgentTool`, `SendMessageTool`, and `TaskStopTool`. Workers are spawned via `AgentTool` (returns a `task_id`). Task completion arrives as user-role `<task-notification>` XML messages. The coordinator sends follow-up work via `SendMessageTool({ to: task_id, message })`.

Worker context is isolated — each worker gets its own `agentId`, `toolUseContext`, and `abortController`. Workers write to sidechain JSONL (tagged `isSidechain: true`) separate from the coordinator's chain.

`matchSessionMode` at `coordinatorMode.ts:49`: when resuming, if the stored `sessionMode` is `'coordinator'` but the current process is not in coordinator mode, it flips the env var to match — preserving multi-agent topology across resume.

**Helios Studio adaptation:**  
Helios's `subagent` support in `helios-engine` already implements the worker concept. For Studio:
- The four-phase loop (Plan→Act→Verify→Reflect) is the coordinator protocol — "Act" subagents are workers
- Task notifications from subagents should arrive as a dedicated IPC event type `subagent_completed(task_id, phase, result)` to the frontend, not as raw user messages
- The `SubagentPill` UI component (from the design brief) maps directly to the task-notification pattern — each pill is one `task_id`
- Session resume must load subagent sidechains: `LunarisPort::query_subagents(session_id)` should return all agent Episodes tagged with the parent session

---

## Pattern 10: Stop Hooks — Post-Turn Blocking Gates

**File:** `query/stopHooks.ts:65–473`

**What:** `handleStopHooks` is an async generator yielding progress messages while running stop hooks in parallel after every turn where the model finished cleanly (no tool use). Stop hooks can:
- **Block continuation** (`blockingErrors`: inject a user message with the error; loop retries the API call)
- **Prevent continuation** (`preventContinuation: true`: session ends, reason: `'hook_stopped'`)
- Produce non-blocking errors or output (surface as system messages)

Death-spiral prevention: `stopHookActive: true` is set in `State` when a blocking error fires. On the next iteration, `handleStopHooks` receives `stopHookActive=true` and skips stop hooks — prevents infinite stop-hook→retry→stop-hook loops.

Fire-and-forget side effects run at the same stop-hook point: memory extraction, auto-dream, prompt suggestion. These are non-blocking.

**Helios Studio adaptation:**  
The `Reflect` phase in Helios is the stop-hook analog. After every Act + Verify cycle:
- Run `Reflect` hooks (consolidation, memory extraction into Lunaris)
- If Reflect produces a blocking error (e.g., verification failed and Reflect says "cannot continue"), transition to `Session<Cancelled>` with a `ReflectBlockedReason`
- Non-blocking Reflect work (background Lunaris consolidation) should fire-and-forget, same as Claude Code's `void executeExtractMemories()`
- The `preventContinuation` analog in Helios: if the Verifier's `VerifyReport.all_checks_passed == false` AND the plan's `max_verify_retries` is exhausted, prevent continuation
- `stopHookActive` analog: a `reflect_in_progress: bool` flag in `SessionState` prevents nested Reflect calls

---

## Pattern 11: Context Construction — Memoized Multi-Source System Prompt

**File:** `context.ts:116–189`

**What:** `getSystemContext()` and `getUserContext()` are both `memoize()`-wrapped async functions. They are called once per conversation and cached. `getUserContext()` loads CLAUDE.md files from the filesystem hierarchy (`getClaudeMds`), caches the content for the auto-mode classifier, and injects `currentDate`. `getSystemContext()` runs `git status` (async, with a 5-command parallel `Promise.all`) and caches the result.

Cache invalidation only happens on `setSystemPromptInjection()` which calls `cache.clear()` on both memoized functions — used only for debug cache-breaking.

**Helios Studio adaptation:**  
For Helios Studio, the session context sources are:
- `helios-memory` Lunaris recall (project-scoped memory) — fetched once per session at `Session<Idle>` → `Session<Planning>` transition
- Git status — already in `context.ts` pattern, port as `async fn get_git_context() -> Option<String>` with `tokio::process::Command`
- CLAUDE.md equivalent — `helios-engine` already reads `.planning/` files; Studio extends this to project CLAUDE.md
- Cache with `OnceLock<SystemContext>` per session; invalidate only on explicit "refresh context" command
- The Tauri IPC `get_session_context` command should return the memoized context, not rebuild it on each call

---

## Pattern 12: Direct Connect Sessions — HTTP Session Creation

**File:** `server/createDirectConnectSession.ts:26–88`

**What:** For headless/remote scenarios, sessions are created by `POST /sessions` to a server with `{ cwd, dangerously_skip_permissions? }`. The server returns `{ session_id, ws_url, work_dir }`. The WebSocket at `ws_url` is then used for streaming events. `DirectConnectError` is a typed error for connection failures.

**Helios Studio adaptation:**  
In Tauri 2, the session creation flow is local (no HTTP needed for the core engine), but the pattern informs the MCP session server (`helios-artifact-mcp`):
- IPC command `create_session(config)` in Tauri maps to `Session<Idle>::new(config)` in the engine
- The three in-process MCP servers (artifact, session, memory) use the same `/sessions` POST pattern for external tool integrations
- For future remote/collaborative mode: the `DirectConnectSession` pattern should be port-for-port identical in Rust using `axum` + `tokio-tungstenite`

---

## Streaming State Machine — Full Event Taxonomy

The `query()` generator yields these types (from `query.ts:220–237`):

| Event type | When | Helios IPC equivalent |
|------------|------|----------------------|
| `stream_request_start` | Before each API call | `phase_start { phase: Act, turn: N }` |
| `StreamEvent` (raw) | SSE chunks from Anthropic | `token_chunk { text, turn }` |
| `AssistantMessage` | Complete content block | `assistant_message { content, turn }` |
| `UserMessage` | Tool result injected | `tool_result { tool_id, result }` |
| `AttachmentMessage` | Memory/skill/command | `attachment { type, data }` |
| `TombstoneMessage` | Fallback orphan cleanup | `message_removed { uuid }` |
| `ToolUseSummaryMessage` | Post-tool Haiku summary | `tool_summary { summary }` |
| Terminal (return) | Loop exit | `session_phase_complete { reason, phase }` |

The `stream_request_start` event at `query.ts:337` fires once per loop iteration — before EACH API call, not once per user turn. A single user turn may trigger 2-4 API calls (compact → retry, max_tokens recovery, stop hook blocking retry).

**Helios IPC mapping:** The `tauri::Channel<T>` API in Tauri 2 is the direct analog of the async generator — it streams events from the backend to the frontend. Map each yield point in `queryLoop` to a `channel.send(event)` call in the Tauri command handler.

---

## Key Invariants That Must Not Break

1. **Every `ToolUse` must have a matching `ToolResult`**: If streaming is aborted after a `tool_use` block arrives but before execution completes, synthesize a `ToolResult::Error("Interrupted")`. Claude Code does this at `query.ts:1015–1029`. Violating this causes the API to reject the next request.

2. **`needsFollowUp` (saw_tool_use_block), NOT `stop_reason`**: Use content-block presence to decide whether to dispatch tools, not the API's `stop_reason` field, which is unreliable.

3. **Thinking blocks must be preserved across the full assistant trajectory**: `query.ts:151–163` (the "rules of thinking" comment). Any thinking/redacted_thinking block in an assistant message must survive until its tool_result has been sent back. Mutating thinking blocks causes "thinking blocks cannot be modified" API errors on retry.

4. **Session-stamp atomicity on fork/resume**: `sessionId` and `sessionProjectDir` must always change together. In Helios: `session_id` and Lunaris `scope` must be set atomically via a single `switchSession(id, scope)` function.

5. **Stop hooks do not run on API error messages**: `query.ts:1262–1264`. If the last assistant message is an API error (rate limit, auth failure), skip stop hooks entirely — running hooks creates a death spiral (error → hook → retry → error).

---

## Gaps and Open Questions

1. **Lunaris replay vs. JSONL replay**: Claude Code's JSONL+parentUuid is a workaround for no MVCC storage. Helios must verify that `LunarisPort::recall()` returns messages in the correct causal order (not just HLC order) to reconstruct conversation context faithfully.

2. **Streaming tool execution concurrency in Rust**: `StreamingToolExecutor` runs tools concurrently during streaming. The Rust equivalent using `tokio::task::JoinSet` needs careful scoping — tools should be cancelled via child `CancellationToken`, not the session-level token, so one failing tool doesn't cancel all concurrent tools.

3. **Tauri Channel backpressure**: Claude Code's async generator naturally applies backpressure (consumer awaits each yield). Tauri 2's `Channel<T>` is unbounded — add explicit rate limiting or buffering for high-frequency token chunks to avoid overwhelming the React frontend.

4. **Four-phase loop mapping**: Claude Code's `queryLoop` is a flat while-loop; Helios has an explicit Plan→Act→Verify→Reflect structure. The `StopHook` and `blocking_errors` pattern maps cleanly to Reflect, but Act phase in Helios is more structured (sandbox-isolated). The streaming state machine in `query.ts` should be the Act-phase engine only, with Verify and Reflect as separate async tasks that take the Act phase's `VerifyReport` as input.

5. **Context collapse and snip**: Claude Code has three compaction layers (snip, micro, auto). Helios's compaction is currently single-tier (autocompact in `Compacting` state). Adding a micro-compact (stale tool result removal) as a pre-Act step would improve context efficiency without requiring full summarization.
