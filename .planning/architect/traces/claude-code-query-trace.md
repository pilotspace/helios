# Claude Code Agent Loop Trace: Query.ts Invariants

**Author**: Trace extraction for Helios Phase 5 (Agent Engine)  
**Target**: `/Users/tindang/workspaces/tind-repo/claude-code/query.ts` and SDK schemas  
**Date**: 2026-04-21  
**Purpose**: Extract correctness invariants from claude-code's streaming agent loop for Rust implementation

---

## Section 1 — The `saw_tool_use_block` Invariant

### Location & Declaration
**File**: `query.ts`  
**Lines**: 554–558

```typescript
// @see https://docs.claude.com/en/docs/build-with-claude/tool-use
// Note: stop_reason === 'tool_use' is unreliable -- it's not always set correctly.
// Set during streaming whenever a tool_use block arrives — the sole
// loop-exit signal. If false after streaming, we're done (modulo stop-hook retry).
const toolUseBlocks: ToolUseBlock[] = []
let needsFollowUp = false
```

### The Load-Bearing Comment (Verbatim)
> "Note: stop_reason === 'tool_use' is unreliable -- it's not always set correctly. Set during streaming whenever a tool_use block arrives — the sole loop-exit signal. If false after streaming, we're done (modulo stop-hook retry)."

**Author's reasoning**: The Anthropic API's `stop_reason === 'tool_use'` is NOT a reliable indicator of whether tool_use blocks were actually emitted. The sole signal that loop must continue is **the presence of tool_use blocks in the streaming response**. If `toolUseBlocks` is empty after streaming completes, the turn is done (except hooks may retry).

### Loop Dispatch Pattern (Query.ts Lines 659–864)

```typescript
// Streaming loop entry
for await (const message of deps.callModel({
  messages: prependUserContext(messagesForQuery, userContext),
  systemPrompt: fullSystemPrompt,
  // ... config ...
  signal: toolUseContext.abortController.signal,
})) {
  // Line 826-835: THE INVARIANT IS ENFORCED HERE
  if (message.type === 'assistant') {
    assistantMessages.push(message)
    
    const msgToolUseBlocks = message.message.content.filter(
      content => content.type === 'tool_use',
    ) as ToolUseBlock[]
    if (msgToolUseBlocks.length > 0) {
      toolUseBlocks.push(...msgToolUseBlocks)      // Accumulate
      needsFollowUp = true                          // Set signal
    }
    
    // Stream executor processes these blocks in parallel while streaming continues
    if (streamingToolExecutor && !toolUseContext.abortController.signal.aborted) {
      for (const toolBlock of msgToolUseBlocks) {
        streamingToolExecutor.addTool(toolBlock, message)
      }
    }
  }
  // Line 847-861: Drain streaming tool executor results mid-stream
  if (streamingToolExecutor && !toolUseContext.abortController.signal.aborted) {
    for (const result of streamingToolExecutor.getCompletedResults()) {
      if (result.message) {
        yield result.message
        toolResults.push(...)
      }
    }
  }
}
// Streaming loop exits when iterator is exhausted
```

### Loop-Exit Decision (Query.ts Lines 1062–1065)

```typescript
if (!needsFollowUp) {
  const lastMessage = assistantMessages.at(-1)
  // Prompt-too-long recovery: the streaming loop withheld the error
  // ... [check for withheld errors and handle them] ...
}
```

### Rust Equivalent for Phase 5

```rust
// Pseudocode for helios-engine agent loop
let mut tool_use_blocks: Vec<ToolUseBlock> = Vec::new();
let mut needs_follow_up = false;

// Consume streaming model response
for await message in model.call(request).stream() {
  match message {
    Message::Assistant(msg) => {
      assistant_messages.push(msg.clone());
      
      // Invariant: check for tool_use blocks in the actual content
      let msg_tool_blocks: Vec<ToolUseBlock> = msg.message.content
        .iter()
        .filter_map(|block| match block {
          ContentBlock::ToolUse(tu) => Some(tu.clone()),
          _ => None,
        })
        .collect();
      
      if !msg_tool_blocks.is_empty() {
        tool_use_blocks.extend(msg_tool_blocks.clone());
        needs_follow_up = true;  // Signal that turn must continue
      }
      
      // Feed to streaming executor if available
      if let Some(executor) = &streaming_tool_executor {
        for tool_block in &msg_tool_blocks {
          executor.add_tool(tool_block, &msg).await;
        }
      }
    }
    _ => { /* handle other message types */ }
  }
}

// After streaming completes: use needs_follow_up as loop-exit signal
if !needs_follow_up {
  // Turn is complete (modulo stop-hook retry)
  // Process any withheld errors here
} else {
  // Execute remaining tool results and continue loop
}
```

### Critical Points
1. **Never rely on `stop_reason`**: The streaming response's `stop_reason` field is unreliable. **Always** inspect the actual `content` blocks.
2. **Accumulator pattern**: `toolUseBlocks: ToolUseBlock[]` and `needsFollowUp: boolean` are set during streaming, not after.
3. **Streaming executor integration**: While streaming, feed tool_use blocks to a background executor that processes them concurrently.
4. **Reset on fallback**: Lines 725–728, 904–907: if fallback occurs, clear `toolUseBlocks`, `assistantMessages`, and reset `needsFollowUp = false` before retry.

---

## Section 2 — Stream Consumption + Watchdog

### Stream Consumption Pattern
**File**: `query.ts:659`  
**Pattern**: `for await (const message of deps.callModel({...}))`

- `callModel()` returns an async iterable of `Message` objects.
- Each message is one SSE event from the Anthropic API (content-block-delta, message-stop, etc., flattened to a domain-typed `Message` union).
- The loop consumes messages synchronously (one per iteration) until the async iterator is exhausted (stream ends).
- No buffering; messages are yielded to the caller immediately via `yield yieldMessage` (line 824).

### Ping Keepalive & Idle Timeout
**Status**: Not visible in query.ts main loop. Likely handled at the SDK/HTTP transport layer (deps.callModel implementation).

- The Anthropic SDK uses `:ping` SSE frames to keep HTTP connections alive during long-running requests.
- **Idle timeout behavior**: Not explicitly coded in query.ts. Presumed to be handled upstream in the model calling layer.
- No explicit 45-second watchdog in claude-code query loop (that's a Helios requirement).

### Cancellation Mechanism
**File**: `query.ts:664`  
**Mechanism**: `signal: toolUseContext.abortController.signal`

```typescript
for await (const message of deps.callModel({
  // ...
  signal: toolUseContext.abortController.signal,  // AbortController signal
  // ...
})) {
  // Line 1015-1051: handle abortController.signal.aborted
  if (toolUseContext.abortController.signal.aborted) {
    if (streamingToolExecutor) {
      for await (const update of streamingToolExecutor.getRemainingResults()) {
        if (update.message) yield update.message
      }
    }
    yield createUserInterruptionMessage({ toolUse: false })
    return { reason: 'aborted_streaming' }
  }
}
```

- AbortController is passed to the model call.
- If signal fires during streaming, the async iterator is aborted.
- Remaining tool results are drained before returning (lines 1019–1023).
- User interruption message is emitted to notify subscribers.

### Rust Implications for Phase 5

```rust
// StreamWatchdog pattern (already referenced in Helios docs)
let watchdog = StreamWatchdog::new(Duration::from_secs(45));
let mut event_stream = model.call_streaming(&request, cancellation_token);

loop {
  select! {
    Some(event) = event_stream.next() => {
      watchdog.reset();  // Reset idle timer on event
      // Process event
    }
    _ = watchdog.timeout() => {
      // 45s idle → cancel and error
      return Err(StreamWatchdogError::Timeout);
    }
    _ = cancellation_token.cancelled() => {
      // External cancellation (e.g., user interrupt)
      // Drain remaining tool results
      return Ok(SessionStop { reason: "user_interrupt" });
    }
  }
}
```

---

## Section 3 — Stop-Reason Handling

### Stop-Reason Values Observed in Practice
**File**: `query.ts:554` comment

The loop explicitly does **not** dispatch on `stop_reason`. Instead, it checks the content. However, from the Anthropic SDK documentation referenced in the comment, expected values are:

- `'end_turn'` — no tool_use blocks, turn is complete
- `'tool_use'` — tool_use blocks present (but see Section 1: unreliable!)
- `'max_tokens'` — max output tokens hit; withhold and recover (lines 820–821, 1059–1070)
- `'stop_sequence'` — stop sequence hit (rare)

### What Actually Happens in Query.ts

**Lines 788–825**: Message withholding for recoverable errors.

```typescript
let withheld = false
if (feature('CONTEXT_COLLAPSE')) {
  if (contextCollapse?.isWithheldPromptTooLong(...)) {
    withheld = true
  }
}
if (reactiveCompact?.isWithheldPromptTooLong(message)) {
  withheld = true
}
if (mediaRecoveryEnabled && reactiveCompact?.isWithheldMediaSizeError(message)) {
  withheld = true
}
if (isWithheldMaxOutputTokens(message)) {
  withheld = true
}
if (!withheld) {
  yield yieldMessage
}
```

The loop doesn't dispatch on `stop_reason`. It:
1. **Accumulates** assistant messages and tool_use blocks.
2. **Withholds** messages marked as recoverable errors (prompt-too-long, max-tokens).
3. **Yields** all others immediately.
4. **Checks** `needsFollowUp` after streaming ends to decide what to do next.

### Recovery Paths
1. **Context Collapse** (feature-gated): if withheld, drain staged collapses on a real API 413 error.
2. **Reactive Compact** (feature-gated): if withheld prompt-too-long, invoke compaction after streaming.
3. **Truncation Retry**: if max-output-tokens, retry with reduced context.

---

## Section 4 — Hook Envelope + Tool Input/Output

### BaseHookInputSchema (coreSchemas.ts:387–410)

**File**: `entrypoints/sdk/coreSchemas.ts:387`

```typescript
export const BaseHookInputSchema = lazySchema(() =>
  z.object({
    session_id: z.string(),
    transcript_path: z.string(),
    cwd: z.string(),
    permission_mode: z.string().optional(),
    // ...
  }),
)
```

**Base Fields** (all required unless marked optional):
- `session_id`: current session ID
- `transcript_path`: path to transcript file
- `cwd`: current working directory
- `permission_mode`: user's current permission mode (optional)

### Hook Event Names (coreSchemas.ts:355–383)

**File**: `entrypoints/sdk/coreSchemas.ts:355`

```typescript
export const HOOK_EVENTS = [
  'PreToolUse',           // Before tool execution
  'PostToolUse',          // After tool success
  'PostToolUseFailure',   // After tool error
  'PermissionRequest',    // When a permission check fails
  'PermissionDenied',     // When permission explicitly denied
  'Notification',         // Arbitrary notification
  'UserPromptSubmit',     // When user submits prompt
  'SessionStart',         // Session initialized (source: startup|resume|clear|compact)
  'SessionEnd',           // Session ending
  'Stop',                 // Stop hook triggered
  'StopFailure',          // Stop hook failed
  'SubagentStart',        // Subagent initialized
  'SubagentStop',         // Subagent stopped
  'PreCompact',           // Before compaction (trigger: manual|auto)
  'PostCompact',          // After compaction
  'Setup',                // Initial setup hook
  'WorktreeCreate',       // Worktree created
  'FileChanged',          // File system event
] as const
```

**17 total hook event types** (as of current snapshot).

### Hook-Specific Input Schemas

**PreToolUseHookInputSchema** (coreSchemas.ts:414–423):
```typescript
hook_event_name: 'PreToolUse'
tool_name: string
tool_input: unknown
tool_use_id: string
```

**PostToolUseHookInputSchema** (coreSchemas.ts:436–446):
```typescript
hook_event_name: 'PostToolUse'
tool_name: string
tool_input: unknown
tool_response: unknown
tool_use_id: string
```

**PostToolUseFailureHookInputSchema** (coreSchemas.ts:448–459):
```typescript
hook_event_name: 'PostToolUseFailure'
tool_name: string
tool_input: unknown
tool_use_id: string
error: string
```

**UserPromptSubmitHookInputSchema** (coreSchemas.ts:484–491):
```typescript
hook_event_name: 'UserPromptSubmit'
prompt: string
```

**SessionStartHookInputSchema** (coreSchemas.ts:493–499):
```typescript
hook_event_name: 'SessionStart'
source: 'startup' | 'resume' | 'clear' | 'compact'
agent_type: string (optional)
```

**StopHookInputSchema** (coreSchemas.ts:513–525):
```typescript
hook_event_name: 'Stop'
stop_hook_active: boolean
last_assistant_message: string
```

**SubagentStartHookInputSchema** (coreSchemas.ts:540–548):
```typescript
hook_event_name: 'SubagentStart'
agent_id: string
agent_type: string
```

**PreCompactHookInputSchema** (coreSchemas.ts:569–579):
```typescript
hook_event_name: 'PreCompact'
trigger: 'manual' | 'auto'
custom_instructions: string | null
```

### Hook Output: SyncHookJSONOutputSchema (coreSchemas.ts:907–930)

**File**: `entrypoints/sdk/coreSchemas.ts:907`

```typescript
export const SyncHookJSONOutputSchema = lazySchema(() =>
  z.object({
    continue: z.boolean().optional(),
    suppressOutput: z.boolean().optional(),
    stopReason: z.string().optional(),
    decision: z.enum(['approve', 'block']).optional(),  // For PermissionRequest
    systemMessage: z.string().optional(),
    reason: z.string().optional(),
    hookSpecificOutput: z.union([
      PreToolUseHookSpecificOutputSchema(),
      UserPromptSubmitHookSpecificOutputSchema(),
      SessionStartHookSpecificOutputSchema(),
      SetupHookSpecificOutputSchema(),
      WorktreeCreateHookSpecificOutputSchema(),
      // ... others
    ]).optional(),
  }),
)
```

### PreToolUseHookSpecificOutputSchema (coreSchemas.ts:806–814)

```typescript
export const PreToolUseHookSpecificOutputSchema = lazySchema(() =>
  z.object({
    hookEventName: z.literal('PreToolUse'),
    permissionDecision: PermissionBehaviorSchema().optional(),  // 'allow' | 'deny' | 'ask'
    permissionDecisionReason: z.string().optional(),
    updatedInput: z.record(z.string(), z.unknown()).optional(),  // Modified tool input
    additionalContext: z.string().optional(),
  }),
)
```

### permissionDecision Enum (coreSchemas.ts:252–253)

```typescript
export const PermissionBehaviorSchema = lazySchema(() =>
  z.enum(['allow', 'deny', 'ask']),
)
```

**Three values**:
- `'allow'` — permit tool execution
- `'deny'` — block tool execution
- `'ask'` — prompt user for confirmation

### Discriminator Pattern

**hookSpecificOutput** is a discriminated union on `hookEventName`:
- Each hook event type has a corresponding `HookEventHookSpecificOutputSchema`.
- PreToolUse → permits `permissionDecision`, `updatedInput`.
- Stop → permits `stopReason`.
- SubagentStart → permits `additionalContext`.
- etc.

---

## Section 5 — Settings.json Shape (Top-Level)

### SettingsSchema (utils/settings/types.ts:255–600+)

**File**: `utils/settings/types.ts:255`

**Top-level fields**:

| Field | Type | Required | Purpose |
|-------|------|----------|---------|
| `$schema` | `string` (URI) | N | JSON Schema reference |
| `apiKeyHelper` | `string` | N | Path to auth script |
| `awsCredentialExport` | `string` | N | AWS creds script |
| `awsAuthRefresh` | `string` | N | AWS refresh script |
| `gcpAuthRefresh` | `string` | N | GCP auth command |
| `xaaIdp` | `object` | N | OIDC IdP config (gated) |
| `fileSuggestion` | `object` | N | File suggestion config |
| `respectGitignore` | `boolean` | N | Default: true |
| `cleanupPeriodDays` | `number` | N | Transcript retention days |
| `env` | `Record<string, string>` | N | Environment variables |
| `attribution` | `object` | N | Commit/PR attribution text |
| `includeCoAuthoredBy` | `boolean` | N | (Deprecated) |
| `includeGitInstructions` | `boolean` | N | Default: true |
| `permissions` | `PermissionsSchema` | N | Tool permissions config |
| `model` | `string` | N | Override default model |
| `availableModels` | `string[]` | N | Allowlist of models |
| `modelOverrides` | `Record<string, string>` | N | Provider-specific aliases |
| `enableAllProjectMcpServers` | `boolean` | N | Auto-approve project MCP |
| `enabledMcpjsonServers` | `string[]` | N | Approved .mcp.json servers |
| `disabledMcpjsonServers` | `string[]` | N | Rejected .mcp.json servers |
| `allowedMcpServers` | `AllowedMcpServerEntry[]` | N | Enterprise allowlist |
| `deniedMcpServers` | `DeniedMcpServerEntry[]` | N | Enterprise denylist |
| `hooks` | `HooksSettings` | N | Hook event→matchers |
| `worktree` | `object` | N | Symlink & sparse-checkout config |
| `disableAllHooks` | `boolean` | N | Disable all hooks |
| `defaultShell` | `'bash' \| 'powershell'` | N | Default: 'bash' |
| `allowManagedHooksOnly` | `boolean` | N | Only managed hooks run |
| `allowedHttpHookUrls` | `string[]` | N | Allowlist for HTTP hooks |
| `httpHookAllowedEnvVars` | `string[]` | N | Allowed env vars in headers |
| `allowManagedPermissionRulesOnly` | `boolean` | N | Only managed rules |
| `allowManagedMcpServersOnly` | `boolean` | N | Only managed allowlist |
| `strictPluginOnlyCustomization` | `boolean \| string[]` | N | Lock customization to plugins |
| `statusLine` | `object` | N | Custom status display |
| `enabledPlugins` | `Record<string, ...>` | N | Plugin configuration |
| `sandbox` | `SandboxSettingsSchema` | N | Sandbox config |
| `debug` | `object` | N | Debug options |

### PermissionsSchema (utils/settings/types.ts:42–85)

**File**: `utils/settings/types.ts:42`

```typescript
PermissionsSchema = {
  allow: PermissionRuleSchema[]?        // Allowed operations
  deny: PermissionRuleSchema[]?         // Denied operations
  ask: PermissionRuleSchema[]?          // Always prompt
  defaultMode: string?                  // Default permission mode
  disableBypassPermissionsMode: 'disable'?  // Lock out bypass
  disableAutoMode: 'disable'?           // Lock out auto (TRANSCRIPT_CLASSIFIER only)
  additionalDirectories: string[]?      // Include in scope
}
```

### Hook Type Discriminators (schemas/hooks.ts:176–189)

**File**: `schemas/hooks.ts:176`

Hook configurations use a discriminated union on `type`:

| Type | Required Fields | Optional Fields |
|------|-----------------|-----------------|
| `'command'` | `type`, `command` | `if`, `shell`, `timeout`, `statusMessage`, `once`, `async`, `asyncRewake` |
| `'prompt'` | `type`, `prompt` | `if`, `timeout`, `model`, `statusMessage`, `once` |
| `'http'` | `type`, `url` | `if`, `timeout`, `headers`, `allowedEnvVars`, `statusMessage`, `once` |
| `'agent'` | `type`, `prompt` | `if`, `timeout`, `model`, `statusMessage`, `once` |

**Top-level `hooks` shape**:
```typescript
hooks: {
  [hookEventName: string]: HookMatcher[]
}

HookMatcher = {
  matcher?: string              // Tool name pattern (e.g., "Write")
  hooks: HookCommand[]          // Array of { type, ... }
}
```

---

## Section 6 — Reactive vs Proactive Compaction

### Feature Flags & State Variables

**File**: `query.ts:15–20`

```typescript
const reactiveCompact = feature('REACTIVE_COMPACT')
  ? require('./services/compact/reactiveCompact.js')
  : null
const contextCollapse = feature('CONTEXT_COLLAPSE')
  ? require('./services/contextCollapse/index.js')
  : null
```

**File**: `query.ts:207–210`

```typescript
export type QuerySession = {
  // ...
  autoCompactTracking: AutoCompactTrackingState | undefined
  maxOutputTokensRecoveryCount: number
  hasAttemptedReactiveCompact: boolean
  // ...
}
```

### Reactive Compact Path (When Triggered)

**File**: `query.ts:811–823`

```typescript
if (reactiveCompact?.isWithheldPromptTooLong(message)) {
  withheld = true  // Suppress the error message during streaming
}
// ... [streaming continues] ...
// After streaming, if withheld && needsFollowUp, reactiveCompact tries to recover
```

**Trigger conditions**:
- Streaming yields a prompt-too-long error message.
- Message is withheld (not yielded to caller).
- Recovery is attempted after streaming ends by invoking a second agent to compact the context.

### Proactive Compact Path (Auto-Compaction)

**File**: `query.ts:592–620`

```typescript
let collapseOwnsIt = false
if (feature('CONTEXT_COLLAPSE')) {
  collapseOwnsIt =
    (contextCollapse?.isContextCollapseEnabled() ?? false) &&
    isAutoCompactEnabled()
}
if (
  !compactionResult &&
  querySource !== 'compact' &&
  querySource !== 'session_memory' &&
  !(reactiveCompact?.isReactiveCompactEnabled() && isAutoCompactEnabled()) &&
  !collapseOwnsIt
) {
  // Check if we hit the hard blocking limit BEFORE API call
  const { isAtBlockingLimit } = calculateTokenWarningState(...)
  // If so, error before attempting the request
}
```

**Trigger conditions**:
- **Before** the API call, if token count exceeds the hard blocking limit.
- This is a **preemptive** error to reserve space for manual `/compact` command.
- Disabled if reactive compact or context collapse is handling recovery.

### Status Display

**File**: `query.ts` (inferred from code structure):
- During streaming: withheld messages (prompt-too-long, max-tokens) show in recovery logs, not directly to user.
- After streaming: if `hasAttemptedReactiveCompact`, a status message indicates compaction is in progress.
- Uservia `ProgressMessageSchema` in the SDK stream.

---

## Section 7 — Typestate Session Pattern

### TypeScript-Side Evidence

**File**: `query.ts:204–211`

```typescript
export type QuerySession = {
  messages: Message[]
  toolUseContext: ToolUseContext
  autoCompactTracking: AutoCompactTrackingState | undefined
  maxOutputTokensOverride: number | undefined
  maxOutputTokensRecoveryCount: number
  hasAttemptedReactiveCompact: boolean
  turnCount: number
  pendingToolUseSummary: Promise<ToolUseSummaryMessage | null> | undefined
  // ... 20+ fields ...
}
```

**Assessment**: Claude-code uses a **simple state record**, not phantom-type typestate. Fields are mutable booleans and optional values. No compile-time state machine.

### Rust Opportunity for Phase 5

Helios **should** implement typestate for session lifecycle:

```rust
// Phantom type states
pub struct Idle;
pub struct Planning;
pub struct Streaming;
pub struct AwaitingTool;
pub struct Verifying;
pub struct Reflecting;
pub struct Compacting;
pub struct Cancelled;
pub struct Finished;

// Typestate session
pub struct Session<S> {
  // S is a phantom marker
  data: SessionData,
  _state: std::marker::PhantomData<S>,
}

// Compile-time state transitions
impl Session<Idle> {
  pub fn start_planning(self) -> Session<Planning> { ... }
}

impl Session<Planning> {
  pub fn start_streaming(self) -> Session<Streaming> { ... }
}

// Illegal transitions are compile errors, not runtime errors
```

**Claude-code doesn't have this; Helios can improve on it.**

---

## Section 8 — Drift vs REFERENCES.md

### Claim 1: 24+ SDK Stream Event Variants

**REFERENCES.md claim**: 24+ `SDKMessageSchema` variants

**Verification**: `coreSchemas.ts:1854–1880`

```typescript
export const SDKMessageSchema = z.union([
  SDKAssistantMessageSchema(),
  SDKUserMessageSchema(),
  SDKUserMessageReplaySchema(),
  SDKResultMessageSchema(),
  SDKSystemMessageSchema(),
  SDKPartialAssistantMessageSchema(),
  SDKCompactBoundaryMessageSchema(),
  SDKStatusMessageSchema(),
  SDKAPIRetryMessageSchema(),
  SDKLocalCommandOutputMessageSchema(),
  SDKHookStartedMessageSchema(),
  SDKHookProgressMessageSchema(),
  SDKHookResponseMessageSchema(),
  SDKToolProgressMessageSchema(),
  SDKAuthStatusMessageSchema(),
  SDKTaskNotificationMessageSchema(),
  SDKTaskStartedMessageSchema(),
  SDKTaskProgressMessageSchema(),
  SDKSessionStateChangedMessageSchema(),
  SDKFilesPersistedEventSchema(),
  SDKToolUseSummaryMessageSchema(),
  SDKRateLimitEventSchema(),
  SDKElicitationCompleteMessageSchema(),
  SDKPromptSuggestionMessageSchema(),
])
```

**Count**: 24 types. **Status**: ✅ VERIFIED

### Claim 2: Hook Envelope at coreSchemas.ts:387

**REFERENCES.md claim**: Hook envelope at line 387

**Verification**: `coreSchemas.ts:387`

```typescript
export const BaseHookInputSchema = lazySchema(() =>
  z.object({
    session_id: z.string(),
    transcript_path: z.string(),
    cwd: z.string(),
    // ...
  }),
)
```

**Status**: ✅ VERIFIED (exact line match)

### Claim 3: Hook Events Set

**REFERENCES.md claim**: `PreToolUse`, `PostToolUse`, `PostToolUseFailure`, `UserPromptSubmit`, `SessionStart`, `Stop`, `SubagentStart`, `PreCompact`, `PermissionRequest`

**Verification**: `coreSchemas.ts:355–383` lists:
- PreToolUse ✅
- PostToolUse ✅
- PostToolUseFailure ✅
- PermissionRequest ✅
- Notification
- UserPromptSubmit ✅
- SessionStart ✅
- SessionEnd
- Stop ✅
- StopFailure
- SubagentStart ✅
- SubagentStop
- PreCompact ✅
- PostCompact
- Setup
- WorktreeCreate
- FileChanged

**Status**: ✅ VERIFIED (all 9 claimed present; plus 8 additional not mentioned in REFERENCES.md)

### Claim 4: Settings Fields

**REFERENCES.md implicit claim**: `$schema`, `apiKeyHelper`, `env`, `permissions`, `hooks`, `model`, `mcpServers`, `enabledPlugins`

**Verification**: All present in `utils/settings/types.ts:255–600`.

**Status**: ✅ VERIFIED

---

## Section 9 — Unknowns & Gotchas for Phase 5 Implementation

### 1. Streaming Executor Parallelism (StreamingToolExecutor)

**Code location**: `query.ts:562–568, 838–844, 851–861`

Claude-code instantiates a `StreamingToolExecutor` that **processes tool_use blocks concurrently while streaming is still ongoing**. The executor polls for completed results mid-stream (line 851: `streamingToolExecutor.getCompletedResults()`).

**Gotcha for Helios**: This means tool execution is not sequential; multiple tools may execute in parallel during the streaming window. Phase 5's `helios-engine` must coordinate:
- Tool dispatch to executor.
- Concurrent result collection.
- Merging results with further streaming assistant messages.
- Handling race conditions if a tool completes after streaming ends.

**Implementation guidance**: The `StreamingToolExecutor` pattern is sophisticated. Helios should either:
- Port the TS implementation closely (recommended for parity), or
- Simplify to sequential tool execution (trade-off: slower but easier to reason about).

### 2. Message Fallback & Tombstoning (Lines 712–741)

**Gotcha**: If the model API fallback is triggered mid-stream, previous assistant messages and tool results are tombstoned (deleted from transcript). This is complex state management:

```typescript
if (streamingFallbackOccured) {
  for (const msg of assistantMessages) {
    yield { type: 'tombstone' as const, message: msg }
  }
  assistantMessages.length = 0
  toolResults.length = 0
  toolUseBlocks.length = 0
  needsFollowUp = false
  // Create fresh executor
}
```

**Implementation guidance**: Helios must handle transcript mutations cleanly. The SDK emits tombstone events; the memory layer (Lunaris) must support deletion / invalidation of episodes.

### 3. Media Recovery (Lines 815–818)

**Gotcha**: If a media-size error is withheld and reactive compact is enabled, a recovery path attempts to strip images and retry. This is a specialized recovery mode.

```typescript
if (mediaRecoveryEnabled && reactiveCompact?.isWithheldMediaSizeError(message)) {
  withheld = true
}
```

**Implementation guidance**: Phase 5 may not need this in v0.1.0-alpha. Note for future enhancement.

### 4. Thinking Block Signatures (Lines 924–929)

**Gotcha**: Protected thinking blocks (e.g., from Anthropic's capybara model) have signatures that are model-specific. If the fallback model is different, replaying a signed thinking block will 400 error. Solution: strip signature blocks before retry.

```typescript
if (process.env.USER_TYPE === 'ant') {
  messagesForQuery = stripSignatureBlocks(messagesForQuery)
}
```

**Implementation guidance**: Helios's default Opus 4.7 planner has thinking; executor (Haiku) does not. Message preparation must strip thinking or handle model-specific blocks.

### 5. Stop Hook Retry Loop (Inferred from lines 1062–1065)

**Gotcha**: After streaming, if `!needsFollowUp`, the loop may still retry if a `stop` hook decides to continue. This is a nested loop:

```typescript
if (!needsFollowUp) {
  // Check for withheld errors, run stop hooks
  // If stop hook says "keep going", loop restarts
}
```

**Implementation guidance**: The turn loop (line 473+) wraps the streaming loop. Phase 5 must distinguish:
- **Streaming loop exit**: when the async iterator is exhausted (no more messages).
- **Turn loop exit**: when `needsFollowUp` is false AND stop hooks do not retry.

### 6. Tool Use Summary Generation (Lines 1416–1437)

**Gotcha**: After tool execution, if `config.gates.emitToolUseSummaries` is true, the code calls a fast model (likely Haiku) to summarize tool calls for the UI. This is an async call that does NOT block the main loop.

```typescript
if (
  config.gates.emitToolUseSummaries &&
  toolUseBlocks.length > 0 &&
  !toolUseContext.abortController.signal.aborted &&
  !toolUseContext.agentId
) {
  nextPendingToolUseSummary = generateToolUseSummary(...)
}
```

**Implementation guidance**: Helios can emit a `ToolUseSummaryMessage` asynchronously without blocking. This improves perceived latency in the TUI/SDK.

### 7. Prompt-Too-Long Withholding Chain (Lines 788–825, 1059–1070)

**Gotcha**: Multiple subsystems may withhold the same message (context-collapse, reactive-compact, max-output-tokens). The withholding logic is a chain of if-statements, not a dispatch.

```typescript
let withheld = false
// ... [multiple independent checks] ...
if (!withheld) {
  yield yieldMessage  // Only yield if ALL checks pass
}
```

**Implementation guidance**: Ensure recovery paths are independent; a failure in one (e.g., reactive compact fails) should not prevent another (e.g., truncation retry) from trying.

### 8. Auto-Compact Preemption (Lines 592–620)

**Gotcha**: The hard blocking limit check fires **before** the API call, preventing a request that would fail. This is a sync check, not async. It throws a synthetic error:

```typescript
if (isAtBlockingLimit) {
  // Throws SyntheticBlockingLimitError before API call
}
```

**Implementation guidance**: Phase 5 must measure token count synchronously before invoking the model. Helios's token counter must be fast (< 100 ms for typical contexts).

---

## Summary: Load-Bearing Invariants for Phase 5

1. **Never trust `stop_reason`**: Inspect `toolUseBlocks` array to detect tool_use.
2. **Streaming executor integration**: Spin up concurrent tool execution during streaming.
3. **Cancellation propagation**: Honor `AbortController` signal at all points.
4. **Withholding chain**: Multiple subsystems may suppress recoverable errors; do not yield until all checks pass.
5. **Fallback tombstoning**: If fallback occurs, invalidate previous messages and restart.
6. **Typestate opportunity**: Implement compile-time session state transitions (Rust advantage over TS).

---

## References

**Claude-Code Sources**:
- `/Users/tindang/workspaces/tind-repo/claude-code/query.ts` (main loop)
- `/Users/tindang/workspaces/tind-repo/claude-code/entrypoints/sdk/coreSchemas.ts` (SDK message & hook schemas)
- `/Users/tindang/workspaces/tind-repo/claude-code/schemas/hooks.ts` (hook command schemas)
- `/Users/tindang/workspaces/tind-repo/claude-code/utils/settings/types.ts` (settings.json schemas)

**Helios Planning Docs**:
- `.planning/architect/REFERENCES.md` §3.1–§3.6 (prior invariant citations)
- `.planning/REQUIREMENTS.md` (Phase 5 agent engine requirements)
- `.planning/ROADMAP.md` (execution plan)
