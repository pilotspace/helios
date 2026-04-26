# STAGE 08 — `helios-engine` Agent Loop (The Big One)

**Paste into Claude Code after Stage 07 is green. This is the most complex stage.**

---

You are the **Principal Rust Engineer** continuing Helios. All infrastructure (`model`, `memory`, `tools`, `hooks`, `policy`, `sandbox`) is shipped. Now we tie it together with the agent loop.

**This is the single most important crate in the project.** Spend extra time. Over-test. When in doubt, read `helios-blueprint.md` §5 again.

## What exists

- `helios-core`: `Session<S>` typestate, trait contracts.
- `helios-wire`: NDJSON codec.
- `helios-model`: `Model` trait, `MockModel`, `Anthropic`.
- `helios-memory`: `InMemoryPort`, `MemoryPort` trait.
- `helios-tools`: `ToolRegistry`, four built-in tools.
- `helios-hooks`: `CommandHookEngine`, `Handler` trait.
- `helios-policy`: `FiveLayerCascade`.
- `helios-sandbox`: `Sandbox` trait, `BubblewrapSandbox`, `LocalPtySandbox`.

Read `helios-blueprint.md` §5 (agent loop), §5.3 (stream consumer with watchdog), §5.4 (dispatcher), and §25 (why the type system is the architecture).

## Your mission for this stage

Build `helios-engine` with:

1. **`AgentContext`** — the generic struct carrying all seven dependencies (model, dispatcher, policy, hooks, memory, sink, cancel token).
2. **`run()`** — the typestate-driven agent loop.
3. **`consume_stream_with_watchdog()`** — the Claude Code hang fix.
4. **`dispatch_parallel()`** — parallel tool dispatch with policy + hooks.
5. **`compose_system()`** — builds the system prompt from HELIOS.md hierarchy + tool descriptions + dynamic context.
6. **`Spawner` trait** with `InProcessSpawner` impl for subagents (the `Task` tool will use this).

## Hard constraints — non-negotiable

- **Generic over all deps.** `run<M, D, P, H, Mem, E, Sb>(ctx: AgentContext<M, D, P, H, Mem, E, Sb>, ...)` — monomorphized at compile time, zero vtable overhead in the hot path.
- **Typestate on `Session<S>`.** Every transition is a method that consumes `self`. Illegal transitions are compile errors.
- **`tokio::select!` with `biased`** in the stream consumer — cancellation wins over new events.
- **Watchdog fires on every event including `:ping`.** 45-second default, configurable via `AgentContext::watchdog_idle`.
- **No `.await` while holding locks.** The compiler helps here; clippy's `await_holding_lock` must be `deny`.
- **Subagent depth cap = 3.** Enforced in `Spawner::spawn()`. Hard-coded; configurable is a future feature.

## Explicit scope

### `crates/helios-engine/src/lib.rs`
Public re-exports of `run`, `AgentContext`, `Spawner`, `InProcessSpawner`, `EngineError`.

### `crates/helios-engine/src/context.rs`

```rust
pub struct AgentContext<M, D, P, H, Mem, E, Sb>
where
    M: Model, D: Dispatcher, P: Policy, H: HookEngine,
    Mem: MemoryPort, E: EventSink, Sb: Sandbox,
{
    pub model:     Arc<M>,
    pub dispatch:  Arc<D>,
    pub policy:    Arc<P>,
    pub hooks:     Arc<H>,
    pub memory:    Arc<Mem>,
    pub sink:      Arc<E>,
    pub sandbox:   Arc<Sb>,
    pub cancel:    CancellationToken,
    pub watchdog:  Duration,       // default 45s
    pub compact_threshold: f32,    // default 0.80
    pub max_turns: u32,            // default 50
}
```

### `crates/helios-engine/src/loop.rs`

```rust
#[instrument(skip_all, fields(session_id = %session.id()))]
pub async fn run<M, D, P, H, Mem, E, Sb>(
    session: Session<session::state::Idle>,
    initial_prompt: String,
    ctx: AgentContext<M, D, P, H, Mem, E, Sb>,
) -> HeliosResult<Session<session::state::Finished>>
where /* all seven bounds */
{
    // 1. Fire SessionStart hook. Memory.project the initial prompt.
    // 2. Build context messages from memory.
    // 3. Enter loop:
    //    a. Compose system prompt (HELIOS.md + tool descriptions + dynamic).
    //    b. session.begin_stream()
    //    c. model.stream(...) → consume_stream_with_watchdog
    //    d. Memory.project the assistant message.
    //    e. Match on stop_reason:
    //       - EndTurn → session.finish(); fire Stop hook; return
    //       - ToolUse → session.await_tools(); dispatch_parallel; session.resume()
    //       - MaxTokens → session.begin_compact(); memory.compact(); session.finish_compact()
    //    f. Check turn counter; if >= max_turns, error TurnLimitExceeded.
}
```

Use `match` on `session` state types to drive state transitions. Each branch consumes the session and produces the next state — the typestate pattern ensures no illegal reads.

### `crates/helios-engine/src/stream.rs`

```rust
async fn consume_stream_with_watchdog<S, E>(
    stream: &mut S,
    sink: &E,
    cancel: &CancellationToken,
    watchdog_idle: Duration,
) -> HeliosResult<(AssistantMessage, StopReason)>
where S: Stream<Item = StreamEvent> + Unpin, E: EventSink,
{
    let mut builder = AssistantMessage::builder();
    let mut last_tick = Instant::now();
    loop {
        let deadline = watchdog_idle.saturating_sub(last_tick.elapsed());
        if deadline.is_zero() {
            return Err(HeliosError::StreamTimeout { elapsed_ms: watchdog_idle.as_millis() as u64 });
        }
        tokio::select! {
            biased;
            () = cancel.cancelled() => return Err(HeliosError::Cancelled),
            ev = timeout(deadline, stream.next()) => match ev {
                Err(_) => return Err(HeliosError::StreamTimeout { elapsed_ms: watchdog_idle.as_millis() as u64 }),
                Ok(None) => return Ok((builder.finish(), StopReason::EndTurn)),
                Ok(Some(event)) => {
                    last_tick = Instant::now();
                    sink.emit(AgentEvent::Stream(event.clone())).await;
                    // match event variants into builder
                    if let StreamEvent::MessageStop { stop_reason, usage } = &event {
                        builder.set_usage(usage.clone());
                        return Ok((builder.finish(), *stop_reason));
                    }
                    // ... other variants
                }
            }
        }
    }
}
```

Reproduce the logic from `helios-blueprint.md` §5.3 exactly.

### `crates/helios-engine/src/dispatch.rs`

```rust
async fn dispatch_parallel<M, D, P, H, Mem, E, Sb>(
    assistant: &AssistantMessage,
    ctx: &AgentContext<M, D, P, H, Mem, E, Sb>,
    session: &Session<session::state::AwaitingTool>,
) -> Vec<ToolResult>
where /* bounds */
{
    let calls = assistant.tool_uses();
    let futures = calls.into_iter().map(|call| {
        let ctx = ctx.clone(); // Arc clones are cheap
        let sid = session.id();
        async move { dispatch_one(call, ctx, sid).await }
    });
    join_all(futures).await
}

async fn dispatch_one<...>(call: ToolCall, ctx: ..., sid: SessionId) -> ToolResult {
    // 1. Fire PreToolUse hooks
    let pre_outcomes = ctx.hooks.fire(HookEvent::PreToolUse, HookEnvelope::tool(&call)).await;
    let call = apply_input_rewrites(call, &pre_outcomes);

    // 2. Evaluate policy
    let session_snapshot = /* reconstruct from ctx.memory or pass as param */;
    let decision = ctx.policy.evaluate(&call, &session_snapshot, &pre_outcomes).await;

    match decision {
        Decision::Deny(reason) => return ToolResult::denied(call, reason),
        Decision::Ask => {
            if !ctx.sink.ask_user(&call).await {
                return ToolResult::denied(call, DenyReason::UserDenied);
            }
        }
        Decision::Allow => {}
    }

    // 3. Execute via dispatcher (streaming)
    let mut stream = ctx.dispatch.dispatch(call.clone(), ToolCtx::new(sid, &ctx)).await;
    let mut result = ToolResult::pending(&call);
    while let Some(ev) = stream.next().await {
        if ctx.cancel.is_cancelled() { result.mark_cancelled(); break; }
        ctx.sink.emit(AgentEvent::ToolProgress { call_id: call.id, event: ev.clone() }).await;
        result.apply(ev);
    }

    // 4. Fire PostToolUse hooks
    ctx.hooks.fire(HookEvent::PostToolUse, HookEnvelope::tool_result(&call, &result)).await;

    result
}
```

### `crates/helios-engine/src/system_prompt.rs`

```rust
pub async fn compose_system<...>(session: &Session<impl SessionState>, ctx: &AgentContext<...>) -> String {
    let mut parts = Vec::new();
    parts.push(load_base_prompt());
    parts.extend(load_helios_md_hierarchy(&session.cwd)?);
    parts.push(format_tool_descriptions(ctx.dispatch.schemas()));
    parts.push(format_dynamic(&session));
    parts.join("\n\n")
}
```

HELIOS.md hierarchy: enterprise (`/etc/helios/HELIOS.md`) → user (`~/.helios/HELIOS.md`) → project (`./HELIOS.md`) → subdirectory (walk up from `cwd`). Last wins; merge is concatenation with headers.

### `crates/helios-engine/src/spawner.rs`

```rust
#[async_trait]
pub trait Spawner: Send + Sync + 'static {
    async fn spawn(
        &self,
        spec: &SubagentSpec,
        description: &str,
        depth: u8,
    ) -> HeliosResult<SubagentResult>;
}

pub struct InProcessSpawner<M, D, P, H, Mem, E, Sb> {
    parent_ctx: AgentContext<M, D, P, H, Mem, E, Sb>,
    parent_session_id: SessionId,
}

#[async_trait]
impl<M, D, P, H, Mem, E, Sb> Spawner for InProcessSpawner<M, D, P, H, Mem, E, Sb>
where /* Clone bounds */
{
    async fn spawn(&self, spec: &SubagentSpec, description: &str, depth: u8) -> HeliosResult<SubagentResult> {
        if depth >= 3 { return Err(HeliosError::DepthCap { max: 3 }); }

        let child_session = Session::new(SessionId::new(), spec.model.clone())
            .with_parent(self.parent_session_id)
            .with_depth(depth);

        let child_ctx = AgentContext {
            dispatch: Arc::new(FilteredDispatcher::new(
                self.parent_ctx.dispatch.clone(), spec.tool_allowlist.clone()
            )),
            sink: Arc::new(NullSink),  // parent doesn't see child stream events
            cancel: self.parent_ctx.cancel.child_token(),
            ..self.parent_ctx.clone()
        };

        let finished = run(child_session, description.to_string(), child_ctx).await?;
        let final_msg = ctx.memory.fetch_final_assistant(finished.id()).await?;
        Ok(SubagentResult { text: final_msg.text, turns: finished.turn_idx(), cost: finished.cost_usd() })
    }
}
```

A `FilteredDispatcher` wraps a base dispatcher and denies any tool not in the allowlist. Trivial to implement.

## Test strategy

This is where most of the engineering time goes. **Over-test the loop.**

1. **Unit tests per module** — watchdog triggers on timeout, parses MessageStop correctly, dispatcher handles empty tool_calls, etc.
2. **Integration test `test_end_to_end_bash`** — Use `MockModel` with scripted responses to drive a full session: user asks to run `echo hello`, model emits tool_use for Bash, loop dispatches to Bash tool, Bash tool runs via LocalPtySandbox, stdout captured, model receives tool_result, emits EndTurn. Assert transcript contents.
3. **Integration test `test_watchdog_hangs`** — Use a `MockModel` that returns a stream that emits one delta then hangs forever. Assert the loop times out and returns `HeliosError::StreamTimeout`.
4. **Integration test `test_permission_deny`** — Policy denies Bash tool. Assert the loop sends a synthetic `tool_result` with error back to model, doesn't execute.
5. **Integration test `test_hook_rewrites_input`** — PreToolUse hook modifies `command` argument. Assert the modified command runs, not the original.
6. **Integration test `test_subagent_depth_cap`** — Spawn a subagent that tries to spawn another that tries to spawn another. Assert 4th spawn fails with `DepthCap`.
7. **Integration test `test_typestate_compile_errors`** — In `tests/compile_fail/`, use `trybuild` to verify that `session.finish().begin_stream()` fails to compile. This is critical for the typestate guarantee.
8. **Chaos test `test_cancel_mid_stream`** — Cancel the token 50 ms into a streaming response. Assert the loop exits cleanly and doesn't leave orphan tasks.
9. **Benchmark `loop_overhead`** — Measure agent-loop overhead excluding the model call. Target: p50 ≤ 20 ms per tool dispatch.

## Out of scope

- MCP integration — Stage 12.
- TUI — Stage 10.
- CLI — Stage 09.
- Real Lunaris integration — Stage 13.
- Process-spawned subagents (vs in-process) — Stage 14.
- Time-travel replay — Stage 15.
- Control plane integration — separate workstream.

## Process

1. **ExitPlanMode with extreme care.** Show the order of implementation and test coverage plan. I expect this plan to be longer than the plans for previous stages.
2. Implement `AgentContext` and helpers first.
3. Implement `consume_stream_with_watchdog` with unit tests — this must be rock-solid before the loop uses it.
4. Implement `dispatch_parallel` and `dispatch_one` with unit tests against `MockModel`.
5. Implement `run()` — start with the simplest case (no tools, just text), expand to tool use, expand to compaction.
6. Implement `compose_system`.
7. Implement `InProcessSpawner` last.
8. Write integration tests 1-9.

## Acceptance criteria

```bash
cargo fmt --check
cargo clippy -p helios-engine --all-targets -- -D warnings -A clippy::pedantic
cargo test -p helios-engine --all-features
cargo test -p helios-engine --test compile_fail
cargo bench -p helios-engine --bench loop_overhead
```

All must pass. Plus:

- ≥30 tests total across unit + integration.
- `trybuild` compile-fail tests prove typestate invariants.
- Benchmark shows p50 ≤ 20 ms / tool dispatch, p99 ≤ 60 ms (excluding model call).
- No `tokio::spawn` that isn't awaited somewhere — no fire-and-forget tasks.
- No `unwrap()` outside tests.
- Docs compile cleanly with `cargo doc -p helios-engine --no-deps`.

## Handoff to Stage 09

Stage 09 (`helios-cli`) wires everything into the `helios` binary: `helios -p "..."` invokes `run()`, `helios replay --session ID --as-of T` (placeholder for now — real replay needs Lunaris), `helios eval`, etc. The `EventSink` for headless mode writes NDJSON to stdout via the `helios-wire` codec.

---

**Begin with ExitPlanMode. Be thorough.**
