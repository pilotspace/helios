# Helios Implementation Notes — baseplan harvest + live-code traces, organized by current phase

**Status:** implementation-detail reference. **Scope authority:** `.planning/PROJECT.md` + `.planning/REQUIREMENTS.md` + `.planning/ROADMAP.md` — in any conflict those win.
**Sources:**
- `.planning/architect/baseplan/STAGE_{00..11}.md` — pre-pivot 12-stage plan (historical snapshot; implementation-detail payload harvested here).
- `.planning/architect/traces/lunaris-scratchpad-trace.md` — verified 2026-04-21 against `/Users/tindang/workspaces/tind-repo/lunaris` live code.
- `.planning/architect/traces/claude-code-query-trace.md` — verified 2026-04-21 against `/Users/tindang/workspaces/tind-repo/claude-code` live code.
- `.planning/architect/traces/cubesandbox-api-trace.md` — verified 2026-04-21 against upstream CubeSandbox repo + E2B docs.
- `.planning/architect/REFERENCES.md` — primary-source reference map + drift table.

**Intended audience:** `/gsd-plan-phase 1` through `/gsd-plan-phase 9` planning sessions. Read the section for the phase you are about to plan; read the trace file it points into when you need the full contract.

**Post-pivot reconciliation rules:**
- Baseplan stage shapes that contradict current PROJECT.md scope (e.g. 15-crate structure, MSRV 1.83, drop-in Claude-Code framing, bubblewrap sandbox) are **excised**, not copied forward.
- When a trace found drift from REFERENCES.md, this document reflects the **post-drift reality**, not the pre-drift claim.
- Baseplan `helios-wire` content folds into Phase 1. Baseplan `helios-hooks` / `helios-policy` content folds into Phase 5 as internal modules. Baseplan `helios-memory` stub scope moves under MEM-05 dev-only path.

---

## Phase 1 — Core Types & Typestate (helios-core)

### Module layout (derived from STAGE_00)

- `src/error.rs` — `HeliosError` enum with `thiserror`; sub-error newtypes `ModelError`, `MemoryError`, `SandboxError`, `HookError`, `ToolError`, `VerifyError`, `WireError`; `HeliosResult<T>` alias. Variants required by downstream: `PermissionDenied`, `StreamTimeout`, `ModelError`, `VerifyFailed`, `SandboxError`, `DepthCap`, `MaxTurns`, `Cancelled` (per CORE-02).
- `src/id.rs` — `id_type!` macro producing ID newtypes over UUID v7 (monotonic, better than v4 for episode ordering). Produces at least: `SessionId`, `TaskId`, `AgentId`, `MessageId`, `EpisodeId`, `HlcStamp`, `ToolCallId`, `PlanNodeId`, `VerifyReportId`.
- `src/model.rs` — `ModelSpec`, `Provider` enum (`Anthropic`, `OpenAI`, `Mock`, `Custom(String)`), `StopReason` enum (`EndTurn`, `ToolUse`, `MaxTokens`, `StopSequence`, `Cancelled`), `TokenUsage`, `Pricing`, `ModelRequest` (carries a `Phase` field).
- `src/phase.rs` — `Phase` enum (`Plan`, `Act`, `Reflect`). Used by `TwoTierModel` routing. Serde-compatible.
- `src/permission.rs` — `PermissionMode` (`Default`, `AcceptEdits`, `Plan`, `Bypass`, `DontAsk`), `Decision` (`Allow`, `Deny(DenyReason)`, `Ask`), `DenyReason`, `Rule`, `RuleSet`.
- `src/plan.rs` — `PlanStep { id: PlanNodeId, parent: Option<PlanNodeId>, intent: String, status: PlanStatus, hlc: Hlc }` + `PlanStatus` enum (`Pending`, `Active`, `Verified`, `Failed`, `Superseded`). `PlanTree` newtype.
- `src/verify.rs` — `Verifier` trait + `VerifyArtifacts { produced_files, tool_events, test_command }` + `VerifyReport { outcome, passed, failed, skipped, excerpts, duration_ms }` + `VerifyOutcome::{ Pass, Fail(reason), Skipped(reason), Errored(String) }`.
- `src/session.rs` — `Session<S>` typestate generic over `SessionState: Sealed` trait. State markers in `session::state::{ Idle, Planning, Streaming, AwaitingTool, Verifying, Reflecting, Compacting, Cancelled, Finished }`.
- `src/tool.rs` — `Tool` trait (`name`, `description`, `schema`, `read_only`, async `run`); `ToolCall`, `ToolResult`, `ToolEvent` (`Progress`, `Output`, `Err`, `Done`), `ToolSchema`, `ToolSource` (`Builtin`, `Sdk`, `User`), `ToolCtx`.
- `src/event.rs` — `AgentEvent`, `StreamEvent`, `AssistantMessage`, `ContentBlock`, `Message`, plus Helios-native memory events `Recalled`, `Consolidated`, `AsOfRead`, `Tombstoned` (fallback-tombstone support per claude-code trace §9.2).
- `src/hook.rs` — `HookEvent`, `HookEnvelope`, `HookOutcome`, `HookHandler` (only `Command` kind in v1 per CLAUDE.md; `Http`/`Prompt`/`Wasm` deferred to v0.2.0 and carried as opaque pass-through enums).
- `src/wire.rs` — **folded from baseplan STAGE_01** NDJSON codec for the CLI stream-json output. Zero-copy decode via `serde_json::from_slice`. `WireEvent` is Helios-native, not drop-in Claude-Code compatible.

### Typestate transitions (compile-time enforced, encodes the four-phase loop)

Legal transitions (each consumes `self`; no `&mut self`):

```
Idle -> Planning                    .begin_plan()
Planning -> Streaming               .begin_stream()              (planner model invoked)
Streaming -> AwaitingTool           .await_tools()               (saw_tool_use_block == true)
Streaming -> Verifying              .begin_verify()              (plan step complete, tests to run)
Streaming -> Compacting             .begin_compact()             (StopReason::MaxTokens)
Streaming -> Finished               .finish()                    (StopReason::EndTurn + no follow-up)
Streaming -> Cancelled              .cancel()
AwaitingTool -> Streaming           .resume_after_tools()
Verifying -> Reflecting             .reflect(VerifyReport)       (failed verify → plan revision)
Verifying -> Planning               .replan_after_verify()       (passed but plan has more nodes)
Verifying -> Finished               .finish_after_verify()       (passed + plan empty)
Reflecting -> Planning              .finalize_reflection()       (revised plan ready)
Reflecting -> Cancelled             .cancel()
Compacting -> Idle                  .finish_compact()            (re-enters Plan after context rebuild)
```

`trybuild` compile-fail tests in `tests/compile_fail/` pin ≥ 5 forbidden transitions:
- `Session<Finished>::begin_stream()`
- `Session<Idle>::consume_stream()`
- `Session<Idle>::reflect()`
- `Session<Verifying>::reflect()` without `VerifyReport` arg
- `Session<AwaitingTool>::finish()`
- `Session<Cancelled>::reflect()`

### Trait contracts (`#[async_trait]`, `Send + Sync + 'static`)

Per CORE-04: `Model`, `Dispatcher`, `Policy`, `HookEngine`, `MemoryPort`, `Verifier`, `EventSink`, `Spawner`, `Sandbox`, `Tool`. All `Send + Sync + 'static`, all `#[async_trait]`-decorated.

Memory-first invariant: `MemoryPort::recall(query)` returns `Vec<Episode>` and is the canonical retrieval surface. Verifier invariant: `Verifier::verify` mandatory after every Act phase.

### Wire codec (from STAGE_01, folded here)

- `WireEvent` enum `#[serde(tag = "type", rename_all = "snake_case")]` with Helios-native variants: `Init`, `MessageStart`, `MessageDelta`, `ToolUse`, `ToolProgress`, `ToolResult`, `PlanStep`, `VerifyResult`, `Consolidated`, `AsOfRead`, `Tombstone`, `MessageStop`, `Result`, `Hook`, `Error`, plus `SystemSubtype { subtype, payload }` pass-through.
- `NdjsonEncoder::encode` produces `\n`-terminated line. `NdjsonDecoder::feed` buffers partial lines.
- `EventStream` wrapper implementing `futures::Stream` over `impl AsyncRead`.
- `insta` snapshot tests per variant. `proptest` round-trip over ≥ 1024 cases.
- Not drop-in Claude-Code compatible in v1; v0.2.0 adds adapter for `helios import claude-code`.

### Tests

≥ 25 unit tests across modules. `trybuild` compile-fail tests ≥ 5. `cargo doc -p helios-core --no-deps` clean. `xtask check-layers` enforces layered architecture.

### Cargo deps (latest stable via `cargo add`)

`serde`, `serde_json`, `thiserror`, `uuid` (v7 feature), `chrono` (serde), `async-trait`, `tokio-util` (CancellationToken), `smallvec`, `std::sync::OnceLock`. No I/O libs, no tokio runtime.

---

## Phase 2 — Memory via Lunaris (helios-memory)

### Lunaris API — post-trace-verified (supersedes REFERENCES.md §2 partial claims)

From `.planning/architect/traces/lunaris-scratchpad-trace.md` §5 drift table:

| Claim | Reality (verified 2026-04-21) |
|---|---|
| `lunaris.recall()` returns `RetrievalBuilder` | VERIFIED (`recall.rs:73`) |
| `.filter_session_scope(sid)` on `RetrievalBuilder` | DOES NOT EXIST. Use `.filter_str("source LIKE 'helios:fs/<sid>/%'")` |
| `.fuse_rrf()` on `RetrievalBuilder` | NOT ON BUILDER. It's on the Retriever operator: `Vector.and(Keyword).fuse_rrf(60)` |
| `.k(n)` | DOES NOT EXIST. Use `.top(n)` (`builder.rs:162`) |
| `.rerank(Arc<dyn Reranker>)` | VERIFIED (`builder.rs:171`) |
| `.as_of(Hlc)` | VERIFIED (`builder.rs:142`) |
| `BgeRerankerV2M3` default reranker | VERIFIED (fallback to `NoopReranker` if cache missing; override via `Lunaris::with_reranker`) |
| `Episode::user_turn/assistant_turn/tool_result/new_scratchpad` factories | NONE EXIST. Only `Episode::new(source, content, clock)` |
| `lunaris.recent_turns(sid, n)` | DOES NOT EXIST |
| `lunaris.consolidate(sid)` | DOES NOT EXIST — consolidation is pipeline-scoped (global). Emit to topic `__lunaris_consolidate__` |
| `ConsolidatorPipelineHandle::enable()` | VERIFIED (`consolidator_pipeline.rs:123`) |

### `HeliosScratchpad` public API (9 symbols, enforced ≤ 50 LOC surface)

Consume directly; do not reimplement Episode construction.

```rust
HeliosScratchpad::new(lunaris: Arc<Lunaris>, session_id: &str) -> Self
scratchpad.write(path, content).await -> Result<Lsn>        // ingest Episode under helios:fs/<sid>/<path>
scratchpad.read(path).await -> Result<String>               // recall_with_degraded_check + concat
scratchpad.edit(path, _old, new).await -> Result<Lsn>       // plain write; MVCC supersedes
scratchpad.grep(pattern, k).await -> Result<Vec<Hit>>       // hybrid Vector+BM25+RRF+rerank, scoped
scratchpad.ls(prefix?).await -> Result<Vec<String>>         // storage().scan_range
scratchpad.forget().await -> Result<()>                     // Lunaris::forget(ScopeSpec::BySource)
scratchpad.as_of(hlc).await -> AsOfScratchpad<'_>           // time-travel view
AsOfScratchpad::read(path).await                             // time-travel read
```

`HeliosScratchpad::read` / `grep` use `recall_with_degraded_check()` — surfaces `Hit::degraded = true` for verifier-queue backpressure (free for Helios tools).

### `LunarisPort` (default `MemoryPort`) — MEM-01..04

```rust
pub struct LunarisPort {
    lunaris:       Arc<Lunaris>,
    scratchpad:    Arc<DashMap<SessionId, HeliosScratchpad>>,   // per-session lazy
    consolidator:  Option<ConsolidatorPipelineHandle>,
}
```

`build_context` composition (trace-verified):

```rust
let hits = lunaris.recall()
    .filter_str(&format!(
        "source LIKE 'helios:transcript/{sid}/%' OR source LIKE 'helios:fs/{sid}/%'"
    ))
    .rerank(self.reranker.clone())       // defaults to BgeRerankerV2M3
    .top(n as usize)
    .retriever(
        Vector::default()
            .and(Keyword::default())
            .fuse_rrf(60)                // RRF on operator tree
    )
    .await?;
```

`compact` emits onto `__lunaris_consolidate__` via auto-publish inside `Lunaris::ingest()` — short path. No per-session consolidate method exists; don't fake one.

`project` constructs `Episode::new(source, content, clock)` with `source = "helios:transcript/<sid>/<msg_id>"` (outbound) or `"helios:fs/<sid>/<path>"` (tool-produced). BiTemporal `bt` is server-stamped by the chunker; do not set caller-side.

### MEM-04 `MockMemoryPort` vs MEM-05 dev-only `InMemoryPort`

- `MockMemoryPort` in `helios-core/src/memory.rs` under `#[cfg(test)]` — test-only, never in downstream crates.
- `InMemoryPort` in `helios-memory/src/in_memory.rs` behind off-by-default feature `dev-no-lunaris`. `BTreeMap<EpisodeId, Episode>` + naive BM25. `compact()` no-op. `as_of()` BTreeMap range scan. `compile_error!` guard in `helios-cli` + `helios-sdk-py` build scripts for release profile. WARN log on constructor; yellow CLI banner.

### Cargo deps

```toml
lunaris = { path = "../lunaris/crates/lunaris" }    # default-features = ["candle"] gives real reranker
dashmap, parking_lot, tokio, async-trait, thiserror, serde, tracing
```

No direct `lunaris-storage-*` — storage wired at Lunaris open time. No direct `moon = { path = "../moon" }` — consumed over RESP wire.

### Tests

≥ 12 unit + ≥ 3 integration (gated `HELIOS_LUNARIS_INTEGRATION=1`). ≥ 6 for `InMemoryPort`. Criterion: p99 recall ≤ 200 ms over 10 k-episode corpus. Integration: ingest 500 episodes → `compact()` → fact observable within 60 s.

---

## Phase 3 — Providers & Two-Tier (helios-provider)

### `ProviderRegistry` + `MockModel`

```rust
pub struct ProviderRegistry {
    providers: HashMap<Provider, ProviderFactory>,
}
```

`MockModel`: scripted `VecDeque<Vec<StreamEvent>>`; stream pops front. `NoScriptedResponse` error on empty queue. `call_count()` for assertions.

### Anthropic SSE adapter

Client via `reqwest` with rustls-tls. API key in `secrecy::SecretString`. Translates Anthropic SSE events → `StreamEvent` variants: `message_start` → `MessageStart`, `content_block_start (tool_use)` → `ToolUseStart`, `content_block_delta` variants → `TextDelta`/`InputJsonDelta`/`ThinkingDelta`, `:ping` → `Ping`, `message_stop` → `MessageStop { stop_reason, usage }`.

Cancellation: `tokio::select!` between stream and `CancellationToken::cancelled()`. Back-pressure: yield per-SSE-frame. `cache_control` on system + tool definitions for prompt caching.

### OpenAI SSE adapter (new vs STAGE_02)

Translates `chat.completion.chunk`: `delta.content` → `TextDelta`, `delta.tool_calls[]` → `ToolUseStart` + `InputJsonDelta`, `delta.reasoning_content` → `ThinkingDelta`, `[DONE]` → `MessageStop`.

### `TwoTierModel<P, E>` (PROV-05) — memory-first differentiator

```rust
pub struct TwoTierModel<P: Model, E: Model> {
    planner:  Arc<P>,
    executor: Arc<E>,
}

#[async_trait]
impl<P: Model, E: Model> Model for TwoTierModel<P, E> {
    async fn stream(&self, req: ModelRequest) -> ModelStream {
        match req.phase {
            Phase::Plan | Phase::Reflect => self.planner.stream(req).await,
            Phase::Act                    => self.executor.stream(req).await,
        }
    }
}
```

Default: `TwoTierModel<Anthropic("claude-opus-4-7"), Anthropic("claude-haiku-4-5-20251001")>`. Swappable via config.

### Tests

≥ 10 `MockModel` tests. ≥ 8 `wiremock` integration tests split Anthropic/OpenAI (happy / tool use / thinking / reasoning / keepalive / network error / malformed SSE). 1 unit test `test_two_tier_dispatches_to_correct_model`. Zero live API calls.

---

## Phase 4 — Memory-First Tools & Verifier (helios-tools)

### Tool naming

Helios-native names: `Read`, `Write`, `Edit`, `Grep`, `Bash`. settings.json permission rules reference these strings.

### `ToolRegistry` (three-tier lookup)

```rust
pub struct ToolRegistry {
    builtins: HashMap<String, Arc<dyn Tool>>,
    sdk:      HashMap<String, Arc<dyn Tool>>,
    user:     HashMap<String, Arc<dyn Tool>>,
}
```

Lookup order: `user > sdk > builtins`. Every tool `Send + Sync + 'static`, returns `BoxStream<'static, ToolEvent>`, validates input via JSON Schema draft-07 (`jsonschema` crate).

### Memory-first tool pattern

For `Read`/`Write`/`Edit`/`Grep`: delegate to `HeliosScratchpad::<method>` **first**, filesystem **second**.

- `Read`: `HeliosScratchpad::read(path)`. Fallback → `tokio::fs::read_to_string` under `ToolCtx::cwd()` with `ToolCtx::resolve_path()` rejecting `..`, absolute paths, symlink escapes. `read_only() = true`. Schema `{path, offset?, limit?}`; output cat -n style.
- `Write`: project via `HeliosScratchpad::write` (returns `Lsn`); filesystem write under cwd via `tokio::fs::write` + `File::sync_all`. Memory success + FS failure = WARN log, return success.
- `Edit`: `HeliosScratchpad::edit(path, old, new)` — plain write; MVCC supersedes. Fallback filesystem patch.
- `Grep`: `HeliosScratchpad::grep(pattern, k)` — hybrid Vector+BM25+RRF+rerank, session-scoped. Fallback: shell to `rg`. Output modes `files|content|count`.
- `Bash`: runs only via `ToolCtx::sandbox()`. No direct `tokio::process::Command` fallback in production. Schema `{command, timeout_ms?, cwd?}`. Always requires approval.

### `Verifier` trait — **defined in helios-core per CORE-04**; default impl in helios-tools

```rust
pub struct TestRunnerVerifier {
    strategy: VerifyStrategy,  // CargoTest | Pytest | Custom(Vec<String>)
    timeout:  Duration,
}
```

Runs `cargo test` / `pytest` / configurable command via `ToolCtx::sandbox()`, parses output into `VerifyReport`.

### Path-traversal defense

`ToolCtx::resolve_path()` rejects `..` components, absolute paths outside cwd, symlink escapes. Unit tests per attack variant.

### Tests

≥ 20 total. Per tool: happy, traversal defense, schema validation, timeout (Bash), ripgrep-absent (Grep), memory-first hit (integration). `TestRunnerVerifier`: pass / fail / timeout / sandbox-error ≥ 4.

---

## Phase 5 — Agent Engine (helios-engine, keystone)

### Load-bearing invariants from claude-code trace

**1. `saw_tool_use_block` — not `stop_reason`** (query.ts:554–556)

Stream consumer accumulates `Vec<ToolUseBlock>` during the stream. Loop-exit signal is `tool_use_blocks.len() > 0`, independent of `stop_reason`. Regression test `test_unreliable_tool_use_stop_reason`: MockModel emits `ToolUseStart` then `MessageStop { stop_reason: EndTurn }`; tools must still dispatch.

**2. Streaming-executor parallelism decision point** (query.ts:562–568, 838–844, 851–861)

Claude-code spins up a `StreamingToolExecutor` processing tool_use blocks concurrently with ongoing streaming. **Phase 5 decision at `/gsd-plan-phase 5`**:
- Option A (parity): port concurrent executor. More throughput, harder to reason about.
- Option B (simpler): collect all tool_use blocks, end stream, `join_all` dispatch, re-enter stream. Sequential phase gates.
- **Default: Option B.** Memory-first + Verifier already add phase gates; extra streaming concurrency buys little. Revisit in v0.2.0 if SWE-Bench latency demands it.

**3. Tombstoning on fallback** (query.ts:712–741)

If the model API rotates to a fallback mid-stream, previous assistant messages + tool results must be tombstoned. Helios emits `AgentEvent::Tombstoned { message_ids }`; Lunaris accepts tombstone ingests as new Episodes with `source = "helios:tombstone/<sid>/<msg_id>"` (MVCC supersedes).

**4. Thinking-block signature stripping on retry** (query.ts:924–929)

Protected thinking blocks carry model-specific signatures. On retry with different model, strip signatures with `strip_signature_blocks(messages)` or get HTTP 400.

**5. No 45 s watchdog in claude-code — Helios adds this**

`StreamWatchdog { idle: Duration }` default 45 s (ENG-03). `tokio::select! { biased; }` cancellation wins. `:ping` resets `last_tick`. 10 k chaos runs, zero false positives.

### `AgentContext` (generic, monomorphized)

```rust
pub struct AgentContext<M, D, P, H, Mem, V, E, Sb>
where
    M: Model, D: Dispatcher, P: Policy, H: HookEngine,
    Mem: MemoryPort, V: Verifier, E: EventSink, Sb: Sandbox,
{
    pub model:             Arc<M>,           // usually TwoTierModel<Opus, Haiku>
    pub dispatcher:        Arc<D>,
    pub policy:            Arc<P>,
    pub hooks:             Arc<H>,
    pub memory:            Arc<Mem>,
    pub verifier:          Arc<V>,
    pub sink:              Arc<E>,
    pub sandbox:           Arc<Sb>,
    pub cancel:            CancellationToken,
    pub watchdog:          Duration,         // default 45 s
    pub compact_threshold: f32,              // default 0.80
    pub max_turns:         u32,              // default 50
}
```

Zero vtable in hot path. `Arc<dyn Trait>` only at registry boundaries.

### `run()` state machine

```
run(Session<Idle>, prompt, ctx) -> HeliosResult<Session<Finished>>

  Idle -> Planning                         begin_plan()
  Planning:
    fire SessionStart hook
    memory.project(initial prompt)
    model.stream(req { phase: Plan })       --> planner
    consume_stream_with_watchdog -> plan_tree: Vec<PlanStep>
    persist plan_tree (source = helios:plan/<sid>/)
    -> Streaming
  Streaming (Act):
    model.stream(req { phase: Act, plan_step })    --> executor
    consume_stream_with_watchdog -> (assistant_msg, tool_use_blocks, stop_reason)
    memory.project(assistant_msg)
    if tool_use_blocks.len() > 0:
      -> AwaitingTool
      dispatch_parallel(tool_use_blocks)
      memory.project(tool_results)
      -> Streaming
    elif stop_reason == MaxTokens:
      -> Compacting
      memory.compact() [short-path]
      -> Idle
    else:
      -> Verifying
  Verifying:
    verify_report = verifier.verify(plan_step, artifacts)
    memory.project(VerifyResult)
    if verify_report.outcome == Pass:
      if plan has more steps -> Planning (next step)
      else -> Finished
    else:
      -> Reflecting
  Reflecting:
    model.stream(req { phase: Reflect, verify_report })   --> planner
    revised plan persists as new HLC-versioned episodes
    -> Planning
```

### `consume_stream_with_watchdog`

- `biased` select: cancel first, then `timeout(deadline, stream.next())`.
- Every event (incl. `Ping`) resets `last_tick`.
- `saw_tool_use_block` flips true on `ToolUseStart` arrival; struct accumulates `Vec<ToolUseBlock>`.
- On idle expiry → `HeliosError::StreamTimeout`.

### `dispatch_parallel`

`futures::future::join_all` over `dispatch_one(block)`. `dispatch_one` sequence: PreToolUse hooks → apply `AllowWithUpdatedInput` rewrites → `policy.evaluate` → branch on decision → dispatch → PostToolUse hooks. Cancellation check between stream events.

### `InProcessSpawner` (ENG-06)

Depth cap 3. Child session: fresh `SessionId`, parent link, incremented depth, `FilteredDispatcher` scoped to `spec.tool_allowlist`, `NullSink`, `cancel.child_token()`, **shared Lunaris scope** (child writes to `helios:fs/<child_sid>/`; parent recall spans both via source LIKE prefix disjunction).

### Hooks (ENG-07, internal module)

`HookMatcher { event, matcher, handler, priority }`. `MatchRule::{ Always, ToolName(String), ToolPattern(Regex) }`. `CommandHandler` spawns child process with `kill_on_drop(true)`; writes envelope JSON to stdin; closes stdin; waits stdout with timeout; parses `HookOutcome`; env includes `HELIOS_SESSION_ID`, `HELIOS_TOOL_NAME`, `HELIOS_EVENT`.

Fire: matchers sorted priority ascending, run sequentially. Terminal outcomes stop dispatch-path decisions but all hooks still run for observability.

v1 ships Helios-native hook envelope shape. `prompt`/`http`/`agent` handler kinds carried as opaque `UnsupportedHandler` pass-throughs. Additional claude-code hook events `Notification`, `SessionEnd`, `StopFailure`, `SubagentStop`, `PostCompact`, `Setup`, `WorktreeCreate`, `FileChanged` (discovered by trace §3) — forward-compatible pass-through variants, not emitted in v1.

### Policy (ENG-07, internal module)

`FiveLayerCascade` pure function, ≤ 10 µs p99:

```
Layer 1 (deny):   deny_rules.matches(&call) -> Decision::Deny
Layer 2 (hook):   HookOutcome::is_terminal() -> outcome.to_decision()
Layer 3 (allow):  allow_rules.matches(&call) -> Decision::Allow
Layer 4 (mode):   Bypass -> Allow; DontAsk -> Deny; Plan if !read_only -> Deny; AcceptEdits if edit -> Allow
Layer 5 (ask):    ask_rules.matches(&call) -> Decision::Ask; else fallthrough Ask
```

`Rule` variants: `ToolName(GlobPattern)`, `ToolNameWithArg { name, arg_key, arg_pattern }`, `FilePathPrefix { tools, path_pattern }`. `globset` crate. Rule compilation at load time.

### HELIOS.md hierarchy composer (ENG-08)

Enterprise → user → project → cwd subdirectories. Merges by concatenation with `## <path>` headers; last wins.

### Tests (≥ 30)

`test_end_to_end_bash`, `test_watchdog_hangs`, `test_permission_deny`, `test_hook_rewrites_input`, `test_subagent_depth_cap`, `test_cancel_mid_stream`, `test_plan_act_verify_reflect_full_cycle`, `test_verify_failure_triggers_reflect`, `test_unreliable_tool_use_stop_reason`, `test_tombstone_after_fallback`, trybuild proofs ≥ 5. Criterion: p50 ≤ 15 ms, p99 ≤ 40 ms excluding model call + sandbox cold-start.

---

## Phase 6 — Sandbox (helios-sandbox)

### CubeSandbox HTTP protocol — post-trace-verified

From `.planning/architect/traces/cubesandbox-api-trace.md`:

**Install**: one-click bash installer bundles all components. Requires OpenCloud OS 9 or Ubuntu 22.04+. KVM + nested virtualization mandatory. API listens on `0.0.0.0:3000` by default. See `.planning/architect/CUBESANDBOX_INSTALL.md` for validation runbook.

**`POST /sandboxes` create**:
- Request: `templateId` (required), `timeout` (ms, optional), `envs` (map), `mounts` (host/sandbox path pairs with read-only flag), `allowInternetAccess` (bool), `networkConfig` (egress/ingress CIDR rules)
- Response: `{ sandboxId, clientId, accessToken, state, createdAt }`

**Blocker**: snapshot/restore is "coming soon" upstream, not implemented. **Phase 6 cannot use checkpoint-based Verify rollback in v0.1.0-alpha**. Fallback: on verify failure, tear down + recreate sandbox. Tracked as v0.2.0 SAND-09.

**Undocumented rate limits**: start with 5–10 concurrent sandboxes, exponential backoff on HTTP 429.

### Sandbox trait (defined in helios-core, implemented here)

```rust
pub struct SandboxedCommand { exec: String, args: Vec<String>, env: BTreeMap<String, String>, cwd: Option<PathBuf> }
pub struct ExecResult { exit_code: i32, stdout: String, stderr: String, wall_ms: u64 }
pub struct Limits { timeout: Duration, network: NetworkPolicy, memory_mb: Option<u32>, cpu_shares: Option<u32> }
pub enum NetworkPolicy { None, All, Allowlist(Vec<String>) }
pub enum SandboxKind { Cube, LocalPty }
```

### `CubeSandbox` (Day-0 backend)

HTTP client over `reqwest` (rustls-tls). `base_url` default `http://127.0.0.1:3000`, configurable via `HELIOS_SANDBOX_URL`. `sandbox_id` lazy-init on first exec via `POST /sandboxes`. `DELETE /sandboxes/<id>` on Drop (fire-and-forget via shared runtime handle). `exec_stream` tails stdout/stderr (WebSocket or chunked HTTP — see trace file for exact shape). `NetworkPolicy` set at create-time via `networkConfig` field. `snapshot`/`restore` return `SandboxError::SnapshotUnsupported` in v1.

### `LocalPtySandbox` (fallback)

No real isolation. Process via `tokio::process::Command` with env allowlist, `kill_on_drop(true)`, timeout via `tokio::time::timeout`. WARN log on `new()`.

### `SandboxFactory::detect()`

Probes `HELIOS_SANDBOX_URL` with 1 s timeout on Linux. On success → `CubeSandbox`. Else `LocalPtySandbox`.

### Tests

≥ 15: `LocalPty` happy path, timeout kill, exit code propagation, stdin closure. `CubeSandbox` integration tests gated `HELIOS_SANDBOX_INTEGRATION=1` + `cfg(target_os = "linux")`: create-exec-destroy, network-none blocks curl, filesystem isolation, streamed stdout lines, cold start ≤ 100 ms p95. Factory detection tests.

### Discarded from baseplan STAGE_07

`BubblewrapSandbox`, `bwrap` args, overlayfs upperdir. Namespace-level isolation is insufficient for untrusted code; KVM microVM is strictly stronger.

---

## Phase 7 — Eval Harness (helios-eval) — no baseplan predecessor

Plan from scratch at `/gsd-plan-phase 7`. Requirements EVAL-01..06. Trace-derived notes:

1. **Session isolation invariant** — each task gets fresh `SessionId`; recall filter `source LIKE 'helios:<sid>/%'`. Unit test `test_session_isolation_in_eval`. Uses Lunaris filter_str pattern verified in trace.
2. **Replay via `lunaris.as_of(Hlc)`** — `RetrievalBuilder::as_of(Hlc)` at `builder.rs:142`. `helios eval replay --session <id> --as-of <hlc>` wires directly.

---

## Phase 8 — CLI & Python SDK (helios-cli + helios-sdk-py)

### CLI (from STAGE_09, reconciled)

Entry flags (Helios-native, not drop-in claude-code):

```rust
#[arg(short, long)] prompt: Option<String>,
#[arg(long, default_value = "two-tier")] model: String,
#[arg(long)] planner: Option<String>,
#[arg(long)] executor: Option<String>,
#[arg(long, default_value = "stream-json")] output_format: OutputFormat,
#[arg(long, default_value = "default")] permission_mode: String,
#[arg(long)] allowed_tools: Option<String>,
#[arg(long, default_value = "50")] max_turns: u32,
#[arg(long)] resume: Option<String>,
#[arg(long)] bare: bool,
#[arg(long)] skip_verify: bool,
#[arg(long)] dangerously_skip_permissions: bool,
```

Subcommands: `session { list|show|fork|delete }`, `eval <suite>`, `replay --session <id> --as-of <hlc>`, `import claude-code --from <path>` (deferred stub in v1).

Config loader: enterprise → user → project → local `settings.json`. Arrays concat (hook entries). `.env` + real env. `--bare` skips. Ctrl+C → `cancel.cancel()`.

Exit codes: 0 Finished, 1 runtime error, 2 cancelled, 3 policy denied, 4 max turns, 5 verify-failed-and-gave-up.

Three `EventSink` impls: `StreamJsonSink` (NDJSON via helios-core wire), `BufferedJsonSink`, `PrettyTextSink` (owo-colors ANSI). `ask_user()` headless returns `false` unless `--dangerously-skip-permissions` + running in container.

### Python SDK (from STAGE_11)

PyO3 abi3-py39 cdylib, single wheel for Python 3.9–3.13. Module `helios._core`.

```rust
#[pyclass(name = "HeliosClient")]
pub struct PyHeliosClient { ... }

#[pymethods]
impl PyHeliosClient {
    #[new] fn new(model: &str, planner: Option<&str>, executor: Option<&str>, permission_mode: &str, ...) -> PyResult<Self>;
    fn run<'py>(&self, py: Python<'py>, prompt: String) -> PyResult<Bound<'py, PyAny>>;
    fn eval<'py>(&self, py: Python<'py>, suite: String, kwargs: ...) -> PyResult<Bound<'py, PyAny>>;
    fn close(&self) -> PyResult<()>;
}
```

Decorators: `@tool`, `@hook`, `@verifier` (new). Wrap Python callables; call under `Python::with_gil`; **never hold GIL across `.await`**. Exception translation: `HeliosError` variants → `PermissionDenied`, `StreamTimeout`, `ModelError`, `VerifyFailed`, `SandboxError` Python classes. `std::panic::catch_unwind` prevents Rust panics from reaching Python.

Build: `maturin build --release --strip` → abi3-py39 wheels for manylinux (x86_64 + aarch64) + macOS (arm64 + x86_64). Type stubs via `pyo3-stub-gen`. `python/helios/py.typed`.

### Tests

CLI: ≥ 12 `assert_cmd` integration tests covering each exit code. SDK: ≥ 10 Rust unit + ≥ 8 Python pytest (`@tool`, `@hook`, `@verifier`, `HeliosClient.run()`, `HeliosClient.eval("swe-pro", subset=3)`). `mypy --strict` passes on smoke-test example.

---

## Phase 9 — TUI & Alpha Ship Gate (helios-tui)

### Scene graph — five panes (plan-tree is new vs STAGE_10)

```
+-------------------------------+---------+---------+
| Transcript (scrollable)       | Plan    | Todos   |
|                               |  Tree   |  Panel  |
|                               | P:...   |  Done   |
|                               | A:...   |  Read   |
|                               | V:+     |  Grep   |
|                               | R:...   |         |
+-------------------------------+---------+---------+
| > input pane (textarea)                            |
+--------------------------------------------------- |
| sid | planner | executor | mode | $cost | wall-ms  |
+--------------------------------------------------- +
```

Layout:
- Vertical: `[Min(0), Length(input_h), Length(1)]`
- Horizontal (top): `[Min(60), Length(plan_tree_w), Length(todo_w)]`

Plan tree renders `PlanStep` episodes by HLC; icons: `P:` Plan, `A:` Act, `V:+/-` Verify, `R:` Reflect.

### `TuiSink`

```rust
pub struct TuiSink {
    tx:      mpsc::UnboundedSender<AgentEvent>,
    ask_tx:  mpsc::UnboundedSender<(ToolCall, oneshot::Sender<bool>)>,
}
```

60 fps event loop: `tokio::select!` across tick / agent events / crossterm input. Tool-use card 2-line block with status icons (pending/success/error/denied). Plan-tree updates on `PlanStep | VerifyResult | Consolidated`.

### Keybindings

Enter submit; Esc cancel; Ctrl+C x2 quit; Shift+Tab cycle modes; `/` slash palette (`/clear`, `/help`, `/model`, `/plan`, `/replay`); Ctrl+R search stub; Ctrl+B background subagent stub; `#` HELIOS.md stub; Esc-Esc rewind stub. Double-press detection ≤ 500 ms.

### Approval modal + shutdown

Modal on `Decision::Ask`; y/n via `oneshot::Sender<bool>`. `Event::Resize` relayout. Bracketed-paste detection. Panic hook restores terminal before backtrace. Mouse off by default.

### Alpha ship-gate (BENCH-01..04)

`helios eval all --output md`:
- SWE-Bench Pro (SEAL standardized) ≥ 50 %.
- τ-Bench Retail ≥ 85 %, Airline ≥ 70 %, GAIA-1 ≥ 65 %.
- Agent-loop overhead p50 ≤ 15 ms, p99 ≤ 40 ms.
- Hybrid RRF recall p99 ≤ 200 ms.
- Consolidation freshness ≤ 60 s.
- Sandbox cold start p95 ≤ 100 ms.
- Stream watchdog 10 k chaos runs 100 %.
- Subagent isolation 10 k OOM runs 100 %.

Regression > 5 % from previous green PR-blocking.

### Tests

≥ 10 `ratatui::TestBackend` incl. `test_plan_tree_updates_on_verify_result`. ≥ 1 scripted MockModel integration → final transcript + plan-tree snapshot. `tests/TUI_MANUAL_TESTS.md` checklist.

---

## Cross-phase integration checklist

- Phase 1 defines contracts; Phases 2–6 implement one contract layer each.
- Phase 5 (engine) ties everything via typestate; no other phase composes dependencies.
- Phase 7 (eval) plugs into Phase 8 CLI as a subcommand; no Phase 1–6 changes.
- Phase 8 CLI + SDK instantiates engine for headless; Phase 9 TUI swaps sink but reuses engine.
- Dependency arrow: `helios-core <- {memory, provider, tools} <- engine <- {sandbox, eval} <- {cli, tui, sdk-py}`. `xtask check-layers` enforces at CI.

---

*Document generated: 2026-04-21 — post-pivot harvest of baseplan STAGE_00–11 + live-code traces.*
*Maintenance: re-verify traces + re-harvest if REFERENCES.md §1–§6 surface new drift.*
