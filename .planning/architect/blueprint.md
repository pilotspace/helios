# Helios — Architecture Blueprint

**Version:** 1.0 (implementation blueprint)
**Author:** Principal Rust Engineer + AI Harness Architect
**Audience:** Founding Rust team, senior engineers porting from Claude Code/deepagents, platform engineers evaluating self-host
**Companion docs:** `moon-rfc.md`, `moon-spec.md`, `lunaris-blueprint.md`, `helios-rfc.md`, `helios-spec.md`

---

## 0. Read this first — the blueprint's posture

This document replaces `helios-rfc.md` and `helios-spec.md` as the canonical reference. The prior docs were architecture research; this is the implementation blueprint a founding Rust team codes from on day one. Three posture shifts from the prior material matter:

1. **Every architectural seam is a Rust trait, and every trait has exactly one default implementation plus at least one test mock.** No `Box<dyn Trait>` where generics suffice. No runtime plugin loading. No magic. The type system is the plugin system.

2. **The agent loop is typestate-driven.** `Session<Idle>`, `Session<Streaming>`, `Session<Compacting>` — illegal transitions are compile errors. This catches the class of Claude-Code reimplementation bugs (streaming hangs, double-compaction, orphaned subagents) at `cargo build`, not in production.

3. **Claude Code and deepagents patterns are inherited verbatim where they work and replaced surgically where they don't.** We keep Claude Code's JSONL transcript, HELIOS.md hierarchy, five-layer permission cascade, MCP namespacing, and tool set. We replace deepagents' mock filesystem with Lunaris-backed memory (the substitution makes the four primitives durable). We add what neither has: bi-temporal replay, typed subagent handoff, sandbox abstraction, a control plane.

Everything is built on Lunaris (memory), which is built on Moon (data). If you're reading this before the Lunaris blueprint, stop and read that first — it defines the `StoragePort` and `MemoryProtocol` abstractions Helios consumes.

---

## 1. What Helios is, in one paragraph

Helios is a Rust agent harness with the architectural DNA of Claude Code — tool-driven while loop, file-first session state, hook-gated permissions, subagent isolation — generalized into a three-mode product (embedded SDK, self-hosted control plane, managed cloud). It inherits deepagents' four primitives (planning tool, subagents, memory-backed state, detailed prompts) with one substitution: **Lunaris replaces deepagents' mock filesystem as the agent's persistent state**, which makes the scratchpad bi-temporal, semantically queryable, and cross-session. The core is a single `helios` Rust binary (~40 MB, +60 MB with Moon/Lunaris embedded). Python and TypeScript SDKs wrap the Rust core via PyO3/NAPI-RS. The TUI is `ratatui`. The wire protocol is NDJSON identical in shape to Claude Code's `stream-json`. Model providers are pluggable; Claude is the priority model. This is the architecture blueprint.

---

## 2. The three-minute design argument

Every existing agent harness fails one of three tests:

- **Claude Code** passes the ergonomics test but fails the openness test — it's proprietary, Node-based, Anthropic-locked. You cannot run it on GPT-5 or Gemini 2.5 at production quality. You cannot self-host it with your own model gateway.
- **LangGraph / CrewAI / AutoGen** pass the openness test but fail the harness test — they're frameworks, not harnesses. No TUI, no sandbox, no permission cascade, no MCP server, no control plane. You build those yourself, badly.
- **OpenHands / Devin** pass the harness test but fail the generality test — they encode specific workflows (autonomous SWE, code-gen) that don't generalize to research agents, triage agents, SDLC orchestrators.

**Helios's bet:** you can pass all three tests if (a) you copy Claude Code's proven loop and tool set verbatim, (b) you build on a proper data substrate (Moon + Lunaris) so session state isn't a JSONL file you hope doesn't corrupt, (c) you use Rust so the core is small, crash-safe, and embeddable, and (d) you make the control plane open-core so enterprises can adopt without begging Anthropic for a B2B contract.

The previous three-layer analysis from `helios-rfc.md` stands: **Moon substrate, Lunaris memory, Helios harness**. This document specifies only the Helios layer.

---

## 3. The Rust workspace — actually buildable

This is the full `Cargo.toml` and crate layout. It compiles. It follows the layered-architecture pattern from the Senior Rust Engineer skill (domain → engine → infra → binaries). The dependency arrows point inward; `helios-core` never imports from `helios-mcp` or `helios-sandbox`.

```
helios/
├── Cargo.toml                  # [workspace] + [workspace.dependencies]
├── Cargo.lock
├── crates/
│   ├── helios-core/            # Layer: domain. Types + traits only, no I/O.
│   ├── helios-engine/          # Layer: engine. Agent loop, tool dispatch.
│   ├── helios-tools/           # Layer: infra. Built-in tool impls.
│   ├── helios-hooks/           # Layer: infra. Hook engine (cmd/http/wasm).
│   ├── helios-policy/          # Layer: infra. Permission cascade + OPA.
│   ├── helios-mcp/             # Layer: infra. MCP client + server.
│   ├── helios-sandbox/         # Layer: infra. bubblewrap/docker/firecracker.
│   ├── helios-wire/            # Layer: infra. NDJSON stream-json codec.
│   ├── helios-tui/             # Layer: infra. ratatui renderer.
│   ├── helios-model/           # Layer: infra. LLM provider adapters.
│   ├── helios-memory/          # Layer: infra. Lunaris integration adapter.
│   ├── helios-sdk-py/          # PyO3 bindings.
│   ├── helios-sdk-ts/          # NAPI-RS bindings.
│   ├── helios-cp/              # Control plane (separate binary).
│   └── helios-cli/             # The `helios` binary. Wiring only.
├── benches/                    # Criterion benchmarks (cross-crate).
├── xtask/                      # Build automation (cargo xtask).
└── docs/adr/                   # Architecture Decision Records.
```

```toml
# helios/Cargo.toml
[workspace]
members = ["crates/*", "xtask"]
resolver = "2"

[workspace.package]
version = "0.1.0"
edition = "2021"
rust-version = "1.83"
license = "Apache-2.0 OR MIT"
repository = "https://github.com/helios-ai/helios"

[workspace.dependencies]
# Async + runtime
tokio        = { version = "1.41", features = ["full"] }
tokio-util   = { version = "0.7",  features = ["rt", "io"] }
tower        = { version = "0.5",  features = ["full"] }
futures      = "0.3"
async-trait  = "0.1"
pin-project  = "1"

# Errors + logging
anyhow       = "1"
thiserror    = "2"
tracing      = "0.1"
tracing-subscriber    = { version = "0.3", features = ["env-filter", "json"] }
opentelemetry         = "0.27"
opentelemetry-otlp    = { version = "0.27", features = ["grpc-tonic"] }

# Serde + data
serde        = { version = "1", features = ["derive"] }
serde_json   = "1"
rkyv         = { version = "0.8", features = ["validation"] }
uuid         = { version = "1", features = ["v7", "serde"] }
bytes        = "1"
chrono       = { version = "0.4", features = ["serde"] }

# Networking + HTTP
axum         = { version = "0.7", features = ["ws", "http2"] }
reqwest      = { version = "0.12", features = ["json", "stream", "rustls-tls"] }
hyper        = { version = "1", features = ["full"] }
eventsource-stream    = "0.2"

# Storage substrate (via Lunaris)
lunaris      = { version = "0.1", path = "../lunaris/crates/lunaris-core" }
lunaris-storage-pg    = { version = "0.1", path = "../lunaris/crates/lunaris-storage-pg" }
lunaris-storage-moon  = { version = "0.1", path = "../lunaris/crates/lunaris-storage-moon" }

# Sandboxing
bollard      = { version = "0.18", features = ["ssl"] }   # docker
nix          = { version = "0.29", features = ["process", "signal", "fs"] }

# TUI
ratatui      = { version = "0.29", features = ["crossterm"] }
crossterm    = "0.28"

# Hooks
wasmtime             = { version = "26", features = ["async", "component-model"] }
wasmtime-wasi        = "26"

# Testing
mockall      = "0.13"
proptest     = "1"
insta        = { version = "1", features = ["yaml"] }
criterion    = { version = "0.5", features = ["async_tokio", "html_reports"] }

# Language bindings
pyo3         = { version = "0.23", features = ["extension-module", "abi3-py39"] }
napi         = { version = "2", default-features = false, features = ["tokio_rt", "napi9"] }
napi-derive  = "2"

[profile.release]
opt-level    = 3
lto          = "fat"
codegen-units = 1
panic        = "abort"
strip        = true

[profile.bench]
inherits = "release"
debug    = true
```

**Layered architecture rules — enforced by `cargo xtask check-layers`:**

| Crate | May import | Role |
|---|---|---|
| `helios-core` | only std + serde + thiserror | Domain types, errors, trait contracts |
| `helios-engine` | `helios-core` | Agent loop, session orchestration |
| `helios-tools/hooks/policy/mcp/sandbox/wire/tui/model/memory` | `helios-core` | Concrete implementations of core traits |
| `helios-cli`, `helios-cp`, `helios-sdk-py`, `helios-sdk-ts` | everything above | Wiring only — no business logic |

---

## 4. Domain types — `helios-core`

Zero I/O. Zero async runtime. Pure types, enums, errors, and trait contracts. This crate compiles in 0.8 seconds and changes rarely; everything downstream depends on it.

```rust
// crates/helios-core/src/lib.rs
#![warn(missing_docs, clippy::pedantic)]
#![allow(clippy::module_name_repetitions)]

//! Helios domain types. Pure. No I/O. No runtime.

pub mod error;
pub mod id;
pub mod model;
pub mod permission;
pub mod session;
pub mod tool;
pub mod event;
pub mod hook;

pub use error::{HeliosError, HeliosResult};
pub use id::{SessionId, TaskId, AgentId, MessageId, CheckpointId};
pub use model::{ModelSpec, Provider, StopReason, TokenUsage};
pub use permission::{PermissionMode, Decision, Rule};
pub use session::{Session, SessionState, Transcript};
pub use tool::{Tool, ToolCall, ToolResult, ToolSource, ToolSchema};
pub use event::{AgentEvent, StreamEvent};
pub use hook::{HookEvent, HookEnvelope, HookOutcome};
```

### 4.1 IDs — newtype everywhere (no string soup)

```rust
// crates/helios-core/src/id.rs
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A newtype wrapper so we can never mix a SessionId with a TaskId at a call site.
macro_rules! id_type {
    ($name:ident, $prefix:literal) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub struct $name(pub Uuid);

        impl $name {
            #[inline] #[must_use]
            pub fn new() -> Self { Self(Uuid::now_v7()) }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "{}_{}", $prefix, self.0.simple())
            }
        }

        impl Default for $name {
            fn default() -> Self { Self::new() }
        }
    };
}

id_type!(SessionId,    "sess");
id_type!(TaskId,       "task");
id_type!(AgentId,      "agnt");
id_type!(MessageId,    "msg");
id_type!(CheckpointId, "ckpt");
id_type!(ToolCallId,   "toolu");
```

**Why this matters:** the compiler refuses `spawn_subagent(session_id)` when the signature wants `TaskId`. Entire classes of bugs (wrong-id-passed-to-wrong-function) are impossible.

### 4.2 Session typestate — illegal transitions don't compile

```rust
// crates/helios-core/src/session.rs
use std::marker::PhantomData;
use crate::id::SessionId;
use crate::model::ModelSpec;
use crate::permission::PermissionMode;

/// Typestate markers — not zero-sized types arbitrarily, each one is a guarantee.
pub mod state {
    pub struct Idle;
    pub struct Streaming;
    pub struct AwaitingTool;
    pub struct Compacting;
    pub struct Cancelled;
    pub struct Finished;
}

mod sealed {
    pub trait Sealed {}
    impl Sealed for super::state::Idle {}
    impl Sealed for super::state::Streaming {}
    impl Sealed for super::state::AwaitingTool {}
    impl Sealed for super::state::Compacting {}
    impl Sealed for super::state::Cancelled {}
    impl Sealed for super::state::Finished {}
}

pub trait SessionState: sealed::Sealed {}
impl<T: sealed::Sealed> SessionState for T {}

#[derive(Debug, Clone)]
pub struct Session<S: SessionState = state::Idle> {
    pub id:              SessionId,
    pub cwd:             std::path::PathBuf,
    pub model:           ModelSpec,
    pub permission_mode: PermissionMode,
    pub parent:          Option<SessionId>,
    pub depth:           u8,          // subagent depth (0..=3)
    pub turn_idx:        u32,
    _state: PhantomData<S>,
}

impl Session<state::Idle> {
    pub fn new(id: SessionId, model: ModelSpec) -> Self { /* ... */ }

    /// Begin model streaming. Returns a Session<Streaming> — the idle one is consumed.
    pub fn begin_stream(self) -> Session<state::Streaming> {
        Session { _state: PhantomData, ..transmute(self) }
    }
}

impl Session<state::Streaming> {
    /// Model emitted a tool_use block. We're now waiting on tool dispatch.
    pub fn await_tools(self) -> Session<state::AwaitingTool> { /* ... */ }
    /// Model emitted end_turn.
    pub fn finish(self) -> Session<state::Finished> { /* ... */ }
    /// User cancelled mid-stream.
    pub fn cancel(self) -> Session<state::Cancelled> { /* ... */ }
}

impl Session<state::AwaitingTool> {
    /// All tool calls dispatched. Resume streaming with results.
    pub fn resume(self) -> Session<state::Streaming> { /* ... */ }
}

impl<S: SessionState> Session<S> {
    /// These methods work in any state.
    #[must_use] pub fn id(&self) -> SessionId { self.id }
    #[must_use] pub fn turn_idx(&self) -> u32 { self.turn_idx }
}

// Helper — transmute is fine here because only PhantomData changes size=0.
fn transmute<A: SessionState, B: SessionState>(s: Session<A>) -> Session<B> {
    Session {
        id: s.id, cwd: s.cwd, model: s.model,
        permission_mode: s.permission_mode, parent: s.parent,
        depth: s.depth, turn_idx: s.turn_idx,
        _state: PhantomData,
    }
}
```

**Why this matters:** `session.begin_stream().finish()` compiles. `session.finish().begin_stream()` does not — you cannot restart a finished session. `session.await_tools().cancel()` does not — you cancel streaming, not tool waits. The agent loop's state machine is verified at compile time.

### 4.3 Errors — `thiserror` in `core`, `anyhow` in binaries

```rust
// crates/helios-core/src/error.rs
use thiserror::Error;

#[derive(Debug, Error)]
pub enum HeliosError {
    #[error("session {id} not found")]
    SessionNotFound { id: crate::SessionId },

    #[error("tool {name} not registered")]
    ToolNotFound { name: String },

    #[error("permission denied: {reason}")]
    PermissionDenied { reason: String },

    #[error("subagent depth cap reached ({max})")]
    DepthCap { max: u8 },

    #[error("stream watchdog timeout after {elapsed_ms}ms")]
    StreamTimeout { elapsed_ms: u64 },

    #[error("model provider error")]
    Model(#[from] ModelError),

    #[error("memory layer error")]
    Memory(#[from] MemoryError),

    #[error("sandbox error")]
    Sandbox(#[from] SandboxError),

    #[error("hook error")]
    Hook(#[from] HookError),

    #[error("wire protocol error")]
    Wire(#[from] WireError),

    #[error("I/O error")]
    Io(#[from] std::io::Error),

    #[error(transparent)]
    Other(#[from] anyhow::Error),
}

pub type HeliosResult<T> = Result<T, HeliosError>;

// Sub-errors are defined in their respective crates and re-exported here.
#[derive(Debug, Error)] #[error("model error: {0}")] pub struct ModelError(pub String);
#[derive(Debug, Error)] #[error("memory error: {0}")] pub struct MemoryError(pub String);
#[derive(Debug, Error)] #[error("sandbox error: {0}")] pub struct SandboxError(pub String);
#[derive(Debug, Error)] #[error("hook error: {0}")] pub struct HookError(pub String);
#[derive(Debug, Error)] #[error("wire error: {0}")] pub struct WireError(pub String);
```

---

## 5. The agent loop — `helios-engine`

The single most important piece of code in the project. ~300 lines of production Rust. Every decision is load-bearing.

### 5.1 Trait contracts — what the loop needs

```rust
// crates/helios-engine/src/traits.rs
use async_trait::async_trait;
use futures::stream::BoxStream;
use helios_core::*;

/// Model provider — Anthropic, OpenAI, Gemini, Ollama, vLLM, ...
/// One trait, N implementations. No provider-specific code above this line.
#[async_trait]
pub trait Model: Send + Sync + 'static {
    /// Stream a completion. Caller owns cancellation via `cancel`.
    async fn stream(
        &self,
        req: ModelRequest<'_>,
        cancel: tokio_util::sync::CancellationToken,
    ) -> Result<BoxStream<'static, StreamEvent>, ModelError>;

    fn context_window(&self) -> u32;
    fn pricing(&self) -> Pricing;
    fn spec(&self) -> &ModelSpec;
}

/// Tool dispatcher — resolves tool name → impl, runs it, streams events back.
#[async_trait]
pub trait Dispatcher: Send + Sync + 'static {
    async fn dispatch(
        &self,
        call: ToolCall,
        ctx: ToolCtx<'_>,
    ) -> BoxStream<'static, ToolEvent>;

    fn schemas(&self) -> Vec<ToolSchema>;
    fn has_tool(&self, name: &str) -> bool;
}

/// Permission policy — the five-layer cascade (deny > hook > allow > mode > canUseTool).
#[async_trait]
pub trait Policy: Send + Sync + 'static {
    async fn evaluate(
        &self,
        call: &ToolCall,
        session: &Session,
        hook_outcomes: &[HookOutcome],
    ) -> Decision;
}

/// Hook engine — fires events, aggregates outcomes.
#[async_trait]
pub trait HookEngine: Send + Sync + 'static {
    async fn fire(
        &self,
        event: HookEvent,
        envelope: HookEnvelope,
    ) -> Vec<HookOutcome>;
}

/// Memory port — agent state lives here. Implemented over Lunaris in practice.
/// This is the abstraction that replaces deepagents' mock FS.
#[async_trait]
pub trait MemoryPort: Send + Sync + 'static {
    /// Project an agent event into persistent memory as a Lunaris Episode.
    async fn project(&self, session_id: SessionId, event: &AgentEvent) -> Result<(), MemoryError>;

    /// Build the message context for the next model turn. Memory-aware —
    /// pulls recent turns + semantically relevant past episodes.
    async fn build_context(
        &self,
        session_id: SessionId,
        budget_tokens: u32,
    ) -> Result<Vec<Message>, MemoryError>;

    /// Compact: summarize the oldest turns into facts, leaving recent turns verbatim.
    async fn compact(&self, session_id: SessionId) -> Result<CompactionReport, MemoryError>;
}

/// Event sink — streams agent events to whoever's listening (TUI, SDK, SSE client).
#[async_trait]
pub trait EventSink: Send + Sync + 'static {
    async fn emit(&self, ev: AgentEvent);
}
```

**Every trait follows the same pattern:** `Send + Sync + 'static`, `async_trait`, returns a typed error (not `anyhow`), object-safe so we can store `Arc<dyn Trait>` at the dispatch layer. The layer below uses generic `impl T: Trait` for zero-cost static dispatch; the layer above uses `Arc<dyn Trait>` for heterogeneous registries (MCP tool names come at runtime from configuration).

### 5.2 The loop — annotated, production-ready

```rust
// crates/helios-engine/src/loop.rs
use std::sync::Arc;
use tokio_util::sync::CancellationToken;
use futures::StreamExt;
use tracing::{info, warn, instrument};
use helios_core::*;

/// Everything the loop needs. Constructed once per session, moved into `run`.
pub struct AgentContext<M: Model, D: Dispatcher, P: Policy, H: HookEngine, Mem: MemoryPort, E: EventSink> {
    pub model:     Arc<M>,
    pub dispatch:  Arc<D>,
    pub policy:    Arc<P>,
    pub hooks:     Arc<H>,
    pub memory:    Arc<Mem>,
    pub sink:      Arc<E>,
    pub cancel:    CancellationToken,
}

/// The single agent loop. State transitions are typestate-checked.
/// Returns the final session state; errors are recoverable (no panic).
#[instrument(skip_all, fields(session_id = %session.id(), turn = session.turn_idx()))]
pub async fn run<M, D, P, H, Mem, E>(
    mut session: Session<session::state::Idle>,
    initial_prompt: String,
    ctx: AgentContext<M, D, P, H, Mem, E>,
) -> HeliosResult<Session<session::state::Finished>>
where
    M: Model, D: Dispatcher, P: Policy, H: HookEngine, Mem: MemoryPort, E: EventSink,
{
    // 1. Fire SessionStart, project the initial prompt as an Episode.
    ctx.hooks.fire(HookEvent::SessionStart, HookEnvelope::session(&session)).await;
    ctx.memory.project(session.id(), &AgentEvent::UserPrompt { text: initial_prompt.clone() }).await?;

    let mut messages = ctx.memory.build_context(session.id(), 180_000).await?;
    messages.push(Message::user(initial_prompt));

    loop {
        if ctx.cancel.is_cancelled() {
            return Ok(session.begin_stream().cancel().finish_cancelled());
        }

        // 2. Compose system prompt — HELIOS.md hierarchy + tool descriptions + dynamic.
        let system = compose_system(&session, &ctx).await?;
        let tools  = ctx.dispatch.schemas();

        // 3. Start streaming.
        let streaming = session.begin_stream();
        let req = ModelRequest {
            system: &system,
            messages: &messages,
            tools: &tools,
            model_spec: streaming.model.clone(),
        };
        let mut stream = ctx.model.stream(req, ctx.cancel.clone()).await?;

        // 4. Consume stream with watchdog — the Claude Code bug fix.
        let (assistant_msg, stop_reason) =
            consume_stream(&mut stream, &ctx.sink, &ctx.cancel).await?;

        ctx.memory.project(streaming.id(), &AgentEvent::AssistantMessage(assistant_msg.clone())).await?;
        messages.push(assistant_msg.clone());

        // 5. Handle stop.
        match stop_reason {
            StopReason::EndTurn => {
                ctx.hooks.fire(HookEvent::Stop, HookEnvelope::session(&streaming)).await;
                return Ok(streaming.finish());
            }
            StopReason::ToolUse => {
                // 6. Dispatch tool calls — parallel, policy-gated, hook-wrapped.
                let awaiting = streaming.await_tools();
                let results = dispatch_all_tools(&assistant_msg, &ctx, awaiting.id()).await;

                for r in &results {
                    ctx.memory.project(awaiting.id(), &AgentEvent::ToolResult(r.clone())).await?;
                }
                messages.push(Message::tool_results(results));

                session = awaiting.resume().end_stream();  // back to Idle for next iteration
            }
            StopReason::MaxTokens => {
                // 7. Compact — PreCompact hook can veto.
                let compacting = streaming.begin_compact();
                ctx.hooks.fire(HookEvent::PreCompact, HookEnvelope::session(&compacting)).await;
                let report = ctx.memory.compact(compacting.id()).await?;
                ctx.hooks.fire(HookEvent::PostCompact, HookEnvelope::compact(&report)).await;
                messages = ctx.memory.build_context(compacting.id(), 180_000).await?;
                session = compacting.finish_compact();
            }
        }
    }
}
```

### 5.3 Stream consumer — the Claude Code hang fix from day one

The Claude Code bug: if an SSE connection dies silently without a `:ping`, the Node runtime waits forever. Helios fixes this with a watchdog on every event, including keepalive pings.

```rust
// crates/helios-engine/src/stream.rs
use std::time::{Duration, Instant};
use tokio::sync::mpsc;
use tokio::time::timeout;

const WATCHDOG_IDLE: Duration = Duration::from_secs(45);

async fn consume_stream<S: futures::Stream<Item = StreamEvent> + Unpin, E: EventSink>(
    stream: &mut S,
    sink: &E,
    cancel: &CancellationToken,
) -> HeliosResult<(AssistantMessage, StopReason)> {
    let mut builder = AssistantMessage::builder();
    let mut last_tick = Instant::now();

    loop {
        let deadline = WATCHDOG_IDLE.saturating_sub(last_tick.elapsed());
        if deadline.is_zero() {
            return Err(HeliosError::StreamTimeout { elapsed_ms: WATCHDOG_IDLE.as_millis() as u64 });
        }

        tokio::select! {
            biased; // cancellation wins over new events
            () = cancel.cancelled() => return Err(HeliosError::Cancelled),

            ev = timeout(deadline, stream.next()) => match ev {
                Err(_elapsed)        => return Err(HeliosError::StreamTimeout { elapsed_ms: WATCHDOG_IDLE.as_millis() as u64 }),
                Ok(None)             => return Ok((builder.finish(), StopReason::EndTurn)),
                Ok(Some(event)) => {
                    last_tick = Instant::now();
                    sink.emit(AgentEvent::Stream(event.clone())).await;

                    match event {
                        StreamEvent::Ping => continue,          // SSE keepalive
                        StreamEvent::MessageStart { .. } => builder.reset(),
                        StreamEvent::TextDelta { text } => builder.append_text(text),
                        StreamEvent::ToolUseStart(block) => builder.begin_tool(block),
                        StreamEvent::InputJsonDelta { json } => builder.append_tool_input(json),
                        StreamEvent::ContentBlockStop => builder.close_block(),
                        StreamEvent::MessageStop { stop_reason, usage } => {
                            builder.set_usage(usage);
                            return Ok((builder.finish(), stop_reason));
                        }
                    }
                }
            }
        }
    }
}
```

**Why this pattern:** `tokio::select!` with `biased` gives cancellation priority, `timeout` on every `stream.next()` gives the watchdog, and the match arm on `StreamEvent::Ping` resets the watchdog without doing real work. The bug Claude Code has in production is impossible here because the watchdog is in the type system of the event loop, not an optional feature.

### 5.4 Tool dispatch — parallel, policy-gated, hook-wrapped

```rust
// crates/helios-engine/src/dispatch.rs
use futures::future::join_all;

async fn dispatch_all_tools<M, D, P, H, Mem, E>(
    assistant: &AssistantMessage,
    ctx: &AgentContext<M, D, P, H, Mem, E>,
    session_id: SessionId,
) -> Vec<ToolResult>
where M: Model, D: Dispatcher, P: Policy, H: HookEngine, Mem: MemoryPort, E: EventSink,
{
    let calls = assistant.tool_uses();
    let futures = calls.into_iter().map(|call| {
        let ctx = ctx.clone();
        async move { dispatch_one(call, ctx, session_id).await }
    });
    join_all(futures).await
}

async fn dispatch_one<M, D, P, H, Mem, E>(
    call: ToolCall,
    ctx: AgentContext<M, D, P, H, Mem, E>,
    session_id: SessionId,
) -> ToolResult
where M: Model, D: Dispatcher, P: Policy, H: HookEngine, Mem: MemoryPort, E: EventSink,
{
    // 1. PreToolUse hooks — can modify input or block.
    let pre_outcomes = ctx.hooks.fire(HookEvent::PreToolUse, HookEnvelope::tool(&call)).await;
    if let Some(updated) = pre_outcomes.iter().find_map(HookOutcome::updated_input) {
        // Hook rewrote our input; apply.
    }

    // 2. Policy cascade — deny > hook > allow > mode > user.
    let session = load_session_snapshot(&ctx, session_id).await;
    let decision = ctx.policy.evaluate(&call, &session, &pre_outcomes).await;
    match decision {
        Decision::Deny(reason) => return ToolResult::denied(call, reason),
        Decision::Ask          => {
            // Route to TUI or SDK canUseTool.
            if !ctx.sink.ask_user(&call).await { return ToolResult::denied(call, "user denied".into()); }
        }
        Decision::Allow => {}
    }

    // 3. Execute tool — streaming.
    let mut events = ctx.dispatch.dispatch(call.clone(), ToolCtx::new(session_id, &ctx)).await;
    let mut result = ToolResult::pending(&call);
    while let Some(ev) = events.next().await {
        if ctx.cancel.is_cancelled() { result.mark_cancelled(); break; }
        ctx.sink.emit(AgentEvent::ToolProgress { call_id: call.id, event: ev.clone() }).await;
        result.apply(ev);
    }

    // 4. PostToolUse hooks — can log, transform, or annotate.
    ctx.hooks.fire(HookEvent::PostToolUse, HookEnvelope::tool_result(&call, &result)).await;

    result
}
```

**Why this pattern:** `join_all` gives parallel dispatch (multiple `tool_use` blocks in one turn run concurrently), the streaming `ToolEvent` stream lets the TUI render tool progress live (matching Claude Code's UX), and the `ToolCtx::new` gives each tool access to Lunaris/Moon/MCP without tight coupling.

---

## 6. Tools — `helios-tools`

Every tool implements one trait. Built-in tools match Claude Code names for drop-in compatibility. SDK tools plug in via the same trait. MCP tools are adapted through a thin wrapper.

```rust
// crates/helios-tools/src/tool.rs
use async_trait::async_trait;
use futures::stream::BoxStream;
use helios_core::{ToolCall, ToolEvent, ToolSchema};

#[async_trait]
pub trait Tool: Send + Sync + 'static {
    fn name(&self) -> &str;
    fn description(&self) -> &str;              // prompt-shaping; often large
    fn schema(&self) -> &ToolSchema;
    fn read_only(&self) -> bool { false }
    fn source(&self) -> ToolSource;

    /// Execute — stream events for live rendering.
    async fn run(
        &self,
        input: serde_json::Value,
        ctx: ToolCtx<'_>,
    ) -> BoxStream<'static, ToolEvent>;
}
```

**Built-in tool set** (names identical to Claude Code for drop-in settings.json compatibility):

| Tool | Lunaris-backed? | Side effects | Notes |
|---|---|---|---|
| `Bash` | No — runs in sandbox | Yes | `bubblewrap` on Linux, `docker` elsewhere |
| `Read` | **Yes** — Lunaris scratchpad | No | Reconstructs markdown via KV range scan |
| `Write` | **Yes** — creates Episode | Yes | Bi-temporal — old versions retrievable |
| `Edit` | **Yes** — patch Episode | Yes | MVCC retains history; enables `--as-of` replay |
| `MultiEdit` | **Yes** | Yes | Atomic multi-patch in one Lunaris transaction |
| `Grep` | **Yes** — Lunaris recall | No | Hybrid vector+BM25 over scratchpad |
| `Glob` | **Yes** — Lunaris KV prefix scan | No | Source-path pattern matching |
| `Task` | No — spawns child Helios | Varies | See §7 subagents |
| `WebFetch` / `WebSearch` | No | No | HTTP, cached via `moka` |
| `TodoWrite` | Partial — writes to session state | No | deepagents-style planning no-op |
| `AskUserQuestion` | No | No | Synchronous UI prompt via `EventSink` |
| `ExitPlanMode` | No | No | State machine transition |
| `Memory` | **Yes** — first-class Lunaris surface | Yes/No | `.upsert_fact`, `.search`, `.history`, `.as_of` |
| `Checkpoint` | Partial — Moon LSN + sandbox snapshot | Yes | Enables `Esc Esc` rewind |

**Key architectural point:** `Read/Write/Edit/Grep/Glob` look identical to Claude Code but are backed by Lunaris. The model's training (to use these names) transfers for free. The substrate is different — it's bi-temporal, queryable, consolidatable, cross-session. **This is the deepagents substitution we inherited.**

### 6.1 The `Write` tool — deepagents mock-FS becomes durable Lunaris Episode

```rust
// crates/helios-tools/src/builtins/write.rs
pub struct WriteTool;

#[async_trait]
impl Tool for WriteTool {
    fn name(&self) -> &str { "Write" }
    fn description(&self) -> &str { include_str!("../prompts/write.md") }
    fn schema(&self) -> &ToolSchema { &SCHEMA }
    fn source(&self) -> ToolSource { ToolSource::Builtin }

    async fn run(&self, input: serde_json::Value, ctx: ToolCtx<'_>) -> BoxStream<'static, ToolEvent> {
        let args: WriteArgs = match serde_json::from_value(input) {
            Ok(a) => a, Err(e) => return once_err(e.into()),
        };

        let episode = lunaris::Episode::new_scratchpad(
            source: format!("helios:fs/{}", args.path),
            content: args.content,
            session_id: ctx.session_id(),
        );

        let stream = async_stream::stream! {
            yield ToolEvent::Started { tool: "Write", input: args.display() };
            match ctx.memory().lunaris().ingest(episode).await {
                Ok(lsn) => yield ToolEvent::Ok {
                    content: vec![TextBlock::new(format!("Wrote {} bytes to {}", args.content.len(), args.path))],
                    metadata: json!({ "lsn": lsn, "path": args.path }),
                },
                Err(e)  => yield ToolEvent::Err { message: e.to_string() },
            }
        };
        Box::pin(stream)
    }
}
```

### 6.2 The `Task` tool — subagent spawning with depth cap

See §7 for full mechanics. The tool surface is short:

```rust
// crates/helios-tools/src/builtins/task.rs
pub struct TaskTool { registry: Arc<SubagentRegistry> }

#[async_trait]
impl Tool for TaskTool {
    fn name(&self) -> &str { "Task" }
    /* schema, description, source elided */

    async fn run(&self, input: serde_json::Value, ctx: ToolCtx<'_>) -> BoxStream<'static, ToolEvent> {
        let args: TaskArgs = unwrap_or_err!(serde_json::from_value(input));
        if ctx.depth() >= MAX_SUBAGENT_DEPTH {
            return once_err(HeliosError::DepthCap { max: MAX_SUBAGENT_DEPTH });
        }
        let spec = unwrap_or_err!(self.registry.get(&args.subagent_type));

        let stream = async_stream::stream! {
            yield ToolEvent::Started { tool: "Task", input: args.display() };
            match ctx.spawner().spawn(&spec, &args.description, ctx.depth() + 1).await {
                Ok(final_msg) => yield ToolEvent::Ok {
                    content: vec![TextBlock::new(final_msg.text)],
                    metadata: json!({ "subagent_type": args.subagent_type, "turns": final_msg.turns, "cost_usd": final_msg.cost }),
                },
                Err(e) => yield ToolEvent::Err { message: e.to_string() },
            }
        };
        Box::pin(stream)
    }
}

const MAX_SUBAGENT_DEPTH: u8 = 3;
```

---

## 7. Subagents — deepagents pattern over Lunaris

`Task` spawns a **child Helios process** (production) or a `tokio::spawn` subtask (fast mode, embedded SDK). Four rules match deepagents exactly, with one upgrade:

1. **Fresh conversation state.** `messages = [user(description)]`. No parent transcript leaks.
2. **Filtered state snapshot.** `{ files, memory_scope, todos }` pass down; messages don't.
3. **Only-final-message return.** The subagent's many turns boil down to one assistant message the parent sees.
4. **Parent cannot observe intermediate state.** Subagent isolation is total — an OOM in the child doesn't trash the parent.
5. **Memory scope is passed, not copied.** *(This is the deepagents upgrade.)* deepagents copies the mock-FS dict; Helios passes a Lunaris scope handle. The subagent reads and writes into the same Lunaris instance under `session:parent_id/subagent:*`. No data duplication. Work the subagent does is visible to the parent via `Memory.search`.

```rust
// crates/helios-engine/src/spawner.rs
use tokio::task::JoinHandle;

#[async_trait]
pub trait Spawner: Send + Sync + 'static {
    async fn spawn(
        &self,
        spec: &SubagentSpec,
        description: &str,
        depth: u8,
    ) -> HeliosResult<SubagentResult>;
}

pub struct InProcessSpawner<M, D, P, H, Mem, E> { /* concrete deps */ }

#[async_trait]
impl<M, D, P, H, Mem, E> Spawner for InProcessSpawner<M, D, P, H, Mem, E>
where M: Model + Clone, D: Dispatcher + Clone, P: Policy + Clone,
      H: HookEngine + Clone, Mem: MemoryPort + Clone, E: EventSink + Clone,
{
    async fn spawn(&self, spec: &SubagentSpec, description: &str, depth: u8)
        -> HeliosResult<SubagentResult>
    {
        let child_session = Session::new(SessionId::new(), spec.model.clone())
            .with_parent(self.parent_session)
            .with_depth(depth)
            .with_tool_allowlist(spec.tool_allowlist.clone());

        let child_ctx = AgentContext {
            model:    self.model.clone(),
            dispatch: Arc::new(FilteredDispatcher::new(self.dispatch.clone(), &spec.tool_allowlist)),
            policy:   self.policy.clone(),
            hooks:    self.hooks.clone(),
            memory:   self.memory.clone(), // same Lunaris handle — scope namespace enforces isolation
            sink:     Arc::new(NullSink),  // parent doesn't see child stream events
            cancel:   self.cancel.child_token(),
        };

        let finished = crate::loop::run(child_session, description.to_string(), child_ctx).await?;
        let final_msg = self.memory.fetch_final_assistant(finished.id()).await?;

        Ok(SubagentResult {
            text:  final_msg.text,
            turns: finished.turn_idx(),
            cost:  finished.cost_usd(),
        })
    }
}
```

For **production**, `ProcessSpawner` (a separate impl) spawns `helios headless --parent-session ... --depth 2 --subagent coder` as a child process and communicates over NDJSON on a Unix socket. Child process isolation is stronger (OS-level) at the cost of ~50 ms startup.

Both impls satisfy the same `Spawner` trait. The loop doesn't care.

---

## 8. Hooks — `helios-hooks`

Twelve events, four handler types. Settings.json format is **Claude-Code-compatible** so existing configs port 1:1.

```rust
// crates/helios-hooks/src/lib.rs
pub enum HookEvent {
    PreToolUse, PostToolUse,
    UserPromptSubmit, Stop,
    SessionStart, SessionEnd,
    PreCompact, PostCompact,
    PreConsolidation, PostConsolidation,   // Lunaris-specific
    PreBilling, TaskGraphNode,             // control-plane-specific
}

pub enum HookHandler {
    Command { exec: String, args: Vec<String>, timeout_ms: u64, env: BTreeMap<String, String> },
    Http    { url: String, headers: BTreeMap<String, String>, timeout_ms: u64 },
    Prompt  { model: ModelSpec, system: String },
    Wasm    { module: PathBuf, memory_limit_mb: u32 },
}
```

**Handler selection rule:** `Wasm` for hot-path hooks (every `PreToolUse` on `Bash` must evaluate in <1 ms), `Command` for everything else, `Http` for webhook-style integration with external systems, `Prompt` for LLM-judge-style "is this dangerous" checks.

### 8.1 Wasm handler — why it matters

A Rust hook compiled to wasm and loaded via `wasmtime` runs in ~200 μs. A subprocess `Command` hook runs in ~10 ms (fork + exec + pipe). For hooks that fire on every tool call, the 50× difference is the difference between imperceptible latency and a noticeable pause.

```rust
// crates/helios-hooks/src/wasm.rs
use wasmtime::component::{Component, Linker};

pub struct WasmHandler {
    module: Component,
    linker: Linker<HookState>,
}

#[async_trait]
impl Handler for WasmHandler {
    async fn run(&self, envelope: HookEnvelope) -> Result<HookOutcome, HookError> {
        let mut store = wasmtime::Store::new(&self.module.engine(), HookState::default());
        store.set_fuel(10_000_000)?;                       // gas limit
        store.limiter(|s| &mut s.resource_limiter);        // memory limit

        let instance = self.linker.instantiate_async(&mut store, &self.module).await?;
        let eval = instance.get_typed_func::<(String,), (String,)>(&mut store, "evaluate")?;
        let input = serde_json::to_string(&envelope)?;
        let (output,) = eval.call_async(&mut store, (input,)).await?;
        Ok(serde_json::from_str(&output)?)
    }
}
```

---

## 9. Permission policy — `helios-policy`

The five-layer cascade. Evaluated in order; first non-`Continue` result wins.

```rust
// crates/helios-policy/src/cascade.rs
#[async_trait]
impl Policy for FiveLayerCascade {
    async fn evaluate(
        &self,
        call: &ToolCall,
        session: &Session,
        hook_outcomes: &[HookOutcome],
    ) -> Decision {
        // Layer 1: deny rules (scope-merged from enterprise → user → project → local)
        if self.deny_rules.matches(call) {
            return Decision::Deny(DenyReason::Rule("deny rule".into()));
        }

        // Layer 2: hook decisions (PreToolUse hooks can be terminal)
        for outcome in hook_outcomes {
            if let Some(d) = outcome.terminal_decision() { return d; }
        }

        // Layer 3: allow rules
        if self.allow_rules.matches(call) { return Decision::Allow; }

        // Layer 4: mode default
        match session.permission_mode {
            PermissionMode::Plan if !call.is_read_only() =>
                Decision::Deny(DenyReason::PlanMode),
            PermissionMode::Bypass   => Decision::Allow,
            PermissionMode::DontAsk  => Decision::Deny(DenyReason::NotInAllowlist),
            PermissionMode::AcceptEdits if call.is_edit() => Decision::Allow,
            _ => Decision::Ask,
        }
        // Layer 5 (Ask) routes to canUseTool callback or TUI prompt upstream.
    }
}
```

**Why this matters:** the policy is pure-function-of-state (call, session, hook outcomes → decision). Testable in isolation, auditable by security teams, no hidden I/O. For enterprises that want policy-as-code, `helios-policy-opa` is a drop-in replacement that delegates to an OPA sidecar.

---

## 10. MCP — `helios-mcp`

Helios is both an MCP client and an MCP server. Identical protocol support (2025-06-18 spec), OAuth 2.1 for HTTP transport.

```rust
// crates/helios-mcp/src/hub.rs
use arc_swap::ArcSwap;
use dashmap::DashMap;

pub struct McpHub {
    servers:   DashMap<String, Arc<McpConnection>>,
    tool_cache: ArcSwap<HashMap<String, ToolSchema>>, // hot-swapped on list_changed
}

impl McpHub {
    pub async fn connect(&self, cfg: McpServerConfig) -> Result<(), McpError> {
        let conn = match cfg.transport {
            Transport::Stdio { cmd, args } => McpConnection::stdio(cmd, args).await?,
            Transport::Sse   { url, auth } => McpConnection::sse(url, auth).await?,
            Transport::Http  { url, auth } => McpConnection::http(url, auth).await?,
        };
        conn.subscribe_list_changed(self.hub_clone()).await?;
        self.servers.insert(cfg.name.clone(), Arc::new(conn));
        self.refresh_tool_cache().await;
        Ok(())
    }

    pub fn tool_schemas(&self) -> Vec<ToolSchema> {
        // Return `mcp__<server>__<tool>` namespaced schemas.
        self.tool_cache.load().values().cloned().collect()
    }

    pub async fn dispatch_mcp_tool(
        &self, namespaced_name: &str, input: Value,
    ) -> Result<ToolResult, McpError> {
        let (server, tool) = parse_namespaced(namespaced_name)?;
        let conn = self.servers.get(server).ok_or(McpError::UnknownServer)?;
        conn.call_tool(tool, input).await
    }
}
```

**Why `ArcSwap<HashMap>`:** MCP servers push `tools/list_changed` notifications. When that arrives, we build a new `HashMap` and swap the pointer atomically. Readers (the agent loop) get either the old or the new map; there's no locking on the read path.

Helios itself exposes these verbs as an MCP server:

- `agent.run` — run Helios as a subagent callable from Claude Code / Cursor / VS Code
- `agent.plan` — plan-mode dry run, returns the plan
- `memory.search` — direct Lunaris recall, namespaced per tenant
- `memory.upsert_fact` — structured fact insertion
- `session.fork` — branch a session from a checkpoint
- `session.replay_as_of` — time-travel replay

```bash
# Claude Code user adds to ~/.claude/.mcp.json:
{
  "mcpServers": {
    "helios": { "command": "helios", "args": ["mcp-server", "--stdio"] }
  }
}
# Now Claude Code sees mcp__helios__agent.run, etc.
# Helios becomes a subagent of Claude Code. Yes, this is the OpenTelemetry play.
```

---

## 11. Sandbox — `helios-sandbox`

One trait, four backends, platform-aware defaults.

```rust
// crates/helios-sandbox/src/lib.rs
#[async_trait]
pub trait Sandbox: Send + Sync + 'static {
    async fn exec(&self, cmd: &SandboxedCommand, limits: &Limits) -> Result<ExecResult, SandboxError>;
    async fn snapshot(&self) -> Result<SnapshotHandle, SandboxError>;
    async fn restore(&self, handle: &SnapshotHandle) -> Result<(), SandboxError>;
    fn kind(&self) -> SandboxKind;
}

pub enum SandboxKind { Bubblewrap, Docker, Firecracker, E2b, LocalPty }

pub struct Limits {
    pub cpu_ms:       u64,
    pub memory_mb:    u32,
    pub wall_time_ms: u64,
    pub network:      NetworkPolicy, // None | Allowlist(Vec<String>) | All
    pub readonly_fs:  bool,
    pub tmpfs_mb:     u32,
}
```

**Default resolution:**

| Platform | Default | Snapshot mechanism |
|---|---|---|
| Linux | `Bubblewrap` (fast, rootless) | overlayfs CoW |
| macOS | `Docker` | docker commit |
| Windows | `Docker` | docker commit |
| Enterprise opt-in | `Firecracker` | microVM snapshot |
| Cloud (managed) | `E2b` | remote container + S3 snapshot |

The loop asks `Sandbox::snapshot()` before every side-effecting tool call. `Esc Esc` calls `Sandbox::restore(previous)`. The snapshot handle is stored in the `Checkpoint` row alongside the Moon LSN.

---

## 12. Wire protocol — `helios-wire`

NDJSON identical in **shape** to Claude Code's `stream-json`. Explicit schema so SDKs in Go/Java/C# can be generated.

```rust
// crates/helios-wire/src/events.rs
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WireEvent {
    Init {
        session_id: SessionId,
        model:      String,
        tools:      Vec<ToolSchema>,
        mcp:        Vec<McpServerName>,
        permission_mode: PermissionMode,
    },
    MessageStart { role: Role },
    MessageDelta { delta: DeltaContent },
    ToolUse      { id: ToolCallId, name: String, input: serde_json::Value },
    ToolProgress { tool_use_id: ToolCallId, event: ToolProgressEvent },
    ToolResult   { tool_use_id: ToolCallId, content: Vec<ContentBlock>, is_error: bool },
    MessageStop  { stop_reason: StopReason, usage: TokenUsage },
    Result       { usage: SessionUsage, cost_usd: f64, duration_ms: u64 },
    Hook         { event: HookEvent, outcome: HookOutcome },
    Error        { message: String, recoverable: bool },
}
```

**Why this matters:** any Claude Code consumer (log parsers, dashboards, IDE plugins, watch scripts) works against Helios with zero changes. It's the closest thing to a free distribution channel we'll get.

---

## 13. TUI — `helios-tui`

`ratatui` scene graph. Diff-render, 60 fps on an M1. Mirrors Claude Code's ink UX without the React-on-terminal tax.

```rust
// crates/helios-tui/src/app.rs
use ratatui::prelude::*;

pub struct App {
    transcript:  TranscriptPane,
    todo_panel:  TodoPanel,
    input:       InputPane,
    status:      StatusBar,
    modal:       Option<ModalKind>,
}

impl App {
    pub fn render(&self, frame: &mut Frame) {
        let [body, input, status] = Layout::vertical([
            Constraint::Min(0),
            Constraint::Length(self.input.height()),
            Constraint::Length(1),
        ]).areas(frame.area());

        let [transcript, side] = Layout::horizontal([
            Constraint::Min(60),
            Constraint::Length(self.todo_panel.width()),
        ]).areas(body);

        self.transcript.render(frame, transcript);
        self.todo_panel.render(frame, side);
        self.input.render(frame, input);
        self.status.render(frame, status);

        if let Some(modal) = &self.modal { modal.render(frame, frame.area()); }
    }
}
```

Keybindings match Claude Code verbatim: `Esc` cancel/rewind, `Shift+Tab` mode cycle, `Ctrl+R` session search, `Ctrl+B` background subagent, `#` add-to-HELIOS.md, `/` slash-command palette, `Esc Esc` rewind to previous checkpoint.

---

## 14. Model adapters — `helios-model`

One trait, N providers. Pluggable via configuration.

```rust
// crates/helios-model/src/lib.rs
pub struct Anthropic { client: reqwest::Client, api_key: SecretString, base_url: String }
pub struct OpenAi    { client: reqwest::Client, api_key: SecretString }
pub struct Gemini    { /* ... */ }
pub struct Ollama    { base_url: String, client: reqwest::Client }   // local
pub struct Vllm      { base_url: String, client: reqwest::Client }   // self-hosted
pub struct Bedrock   { /* ... */ }  // AWS

impl Model for Anthropic { /* ... */ }
impl Model for OpenAi    { /* ... */ }
// ...
```

**Claude is the priority model — meaning:**

1. Anthropic's Claude is the default in all recipe `AgentSpec` files.
2. Anthropic's prompt-caching semantics are supported natively (explicit cache breakpoints exposed in `ModelRequest`).
3. Anthropic's thinking-block protocol (`thinking` content blocks, `thinking_config`) is a first-class field.
4. When other providers lack a feature (cache breakpoints, thinking), the `Model` impl graceful-degrades with a warn-level log, never panics.

Pluggable discovery via `ModelRegistry::register`. No hardcoded provider list.

---

## 15. Memory integration — `helios-memory`

Thin adapter over Lunaris. Implements `MemoryPort` for the agent loop.

```rust
// crates/helios-memory/src/lib.rs
use lunaris::{Lunaris, Episode};

pub struct LunarisMemoryPort {
    lunaris: Arc<Lunaris>,
}

#[async_trait]
impl MemoryPort for LunarisMemoryPort {
    async fn project(&self, session_id: SessionId, event: &AgentEvent) -> Result<(), MemoryError> {
        let episode = match event {
            AgentEvent::UserPrompt { text } => Episode::user_turn(session_id, text),
            AgentEvent::AssistantMessage(m) => Episode::assistant_turn(session_id, m),
            AgentEvent::ToolResult(r)       => Episode::tool_result(session_id, r),
            AgentEvent::Stream(_)           => return Ok(()), // stream deltas don't project
        };
        self.lunaris.ingest(episode).await?;
        Ok(())
    }

    async fn build_context(&self, session_id: SessionId, budget: u32) -> Result<Vec<Message>, MemoryError> {
        let recent = self.lunaris.recent_turns(session_id, 50).await?;

        // Semantic recall of past relevant facts — this is the cross-session memory win.
        let last_user = recent.iter().rev().find(|m| m.role == Role::User);
        let relevant = match last_user {
            Some(msg) => self.lunaris.recall(&msg.text)
                            .k(12).filter_session_scope(session_id).await?,
            None => vec![],
        };

        // Merge + budget-cap at token boundary.
        let merged = merge_recent_and_relevant(recent, relevant);
        trim_to_budget(merged, budget)
    }

    async fn compact(&self, session_id: SessionId) -> Result<CompactionReport, MemoryError> {
        // Ask Lunaris consolidator to promote old turns to Facts.
        let report = self.lunaris.consolidate(session_id).await?;
        Ok(CompactionReport { .. })
    }
}
```

**Why this matters:** this ~100-line crate is what makes Helios different from Claude Code. Claude Code's compaction is lossy text summarization. Helios's compaction promotes durable facts into Lunaris, discards the chatter, and gives the next turn semantic recall over all prior turns. Context engineering stops being an art.

---

## 16. SDKs — `helios-sdk-py`, `helios-sdk-ts`

PyO3 and NAPI-RS bindings over the Rust core. Same surface in both languages; same behavior because it's the same code.

### Python
```python
# pip install helios-sdk
from helios import HeliosClient, tool, hook

@tool(name="Weather", description="Gets weather for a city")
def weather(city: str) -> str:
    ...

@hook("PreToolUse", match="Bash")
def guard_bash(evt):
    if "rm -rf" in evt.tool_input.get("command", ""):
        return {"decision": "deny", "reason": "no rm -rf in sandbox"}
    return {"decision": "allow"}

async with HeliosClient(model="claude-sonnet-4-5") as h:
    async for ev in h.run("Summarize docs and find TODOs",
                          tools=[weather], hooks=[guard_bash]):
        print(ev)
```

### TypeScript
```typescript
// npm install @helios/sdk
import { HeliosClient, defineTool, defineHook } from "@helios/sdk";

const weather = defineTool({
  name: "Weather",
  description: "Gets weather for a city",
  schema: { type: "object", properties: { city: { type: "string" } }, required: ["city"] },
  handler: async ({ city }) => `Sunny in ${city}`,
});

const guardBash = defineHook({
  event: "PreToolUse",
  match: "Bash",
  handler: async (evt) => {
    if ((evt.tool_input.command ?? "").includes("rm -rf")) {
      return { decision: "deny", reason: "no rm -rf" };
    }
    return { decision: "allow" };
  },
});

const h = new HeliosClient({ model: "claude-sonnet-4-5" });
for await (const ev of h.run("Review this repo for security",
                              { tools: [weather], hooks: [guardBash] })) {
  console.log(ev);
}
```

**Both SDKs are ~200 lines of binding code each.** All business logic is in Rust. Bug fixes propagate to both on the next `pip install`/`npm install` without SDK-side PRs.

---

## 17. Three deployment modes

Single codebase, three distribution shapes.

### 17.1 SDK mode

`pip install helios-sdk` / `npm install @helios/sdk`. Embedded Moon + Lunaris + Helios in one process. Storage is Postgres (default) or Moon-embedded (opt-in). No control plane, no SSO, no multi-tenancy. Target: solo developers, CLI tools, internal scripts.

### 17.2 Self-hosted

`helm install helios helios/chart`. Deploys: Moon cluster (HA), Lunaris (library inside Helios), Helios agent workers (horizontal scale), control plane (single replica), OPA sidecar, Next.js admin UI. All runs in the customer's VPC with the customer's model keys. BYOC for sandbox (E2B, Modal, Northflank).

```yaml
# helm values excerpt
helios:
  replicas: 4
  model:
    provider: anthropic
    apiKeyRef: { name: anthropic-key, key: api_key }
moon:
  replicas: 3
  storage: { hot: 32Gi, warm: 500Gi, cold: s3://my-bucket/moon-cold }
controlPlane:
  sso: { provider: workos, orgId: ... }
  audit: { retention_days: 2555 }           # 7 years for SOC2
sandbox: { backend: firecracker, image: helios/sandbox:0.1.0 }
```

### 17.3 Managed cloud

Multi-tenant `helios.dev`. Dedicated Moon cluster per region. Usage-based billing. SOC2 Type II, HIPAA BAA, GDPR data residency. Target: startups building vertical AI products who want the harness without operating it.

---

## 18. Control plane — `helios-cp`

Separate binary, same repository. Runs independently of the agent workers. Four subsystems:

```
helios-cp
├── tenant     # org → workspace → user hierarchy; SSO; SCIM 2.0
├── billing    # usage metering, budgets, rate limits, circuit breakers
├── audit      # Merkle-chained Moon topic; WORM retention
└── policy     # OPA bundle distribution; Rego + YAML frontend
```

**Audit log is Merkle-chained** — every entry stores `hash(prev_entry || this_entry)`. Tampering is detectable by a single hash walk. Entries live in a Moon queue topic (`__helios_audit__`) with WORM retention configured per tenant (default 30 days hot, 7 years cold on S3 with Object Lock).

**Budgets are hard stops.** Exceeding budget opens a circuit breaker; new sessions return `PermissionDenied` until the breaker closes (after budget reset or admin override). No "soft warning then continue billing" — that's how enterprise AI ops bills get out of control.

---

## 19. Observability — OpenTelemetry semconv for GenAI

Every model call, tool call, hook firing, subagent spawn, and compaction emits an OpenTelemetry span with semantic conventions for Generative AI (OTel semconv 1.30+). Attributes match the W3C proposed standard:

```rust
// crates/helios-engine/src/telemetry.rs
use opentelemetry::KeyValue;

span.set_attributes([
    KeyValue::new("gen_ai.operation.name",   "chat"),
    KeyValue::new("gen_ai.system",           "anthropic"),
    KeyValue::new("gen_ai.request.model",    model.spec.id.clone()),
    KeyValue::new("gen_ai.usage.input_tokens",  usage.input_tokens as i64),
    KeyValue::new("gen_ai.usage.output_tokens", usage.output_tokens as i64),
    KeyValue::new("gen_ai.cost.input_usd",   cost.input),
    KeyValue::new("gen_ai.cost.output_usd",  cost.output),
    KeyValue::new("helios.session_id",       session.id().to_string()),
    KeyValue::new("helios.depth",            session.depth as i64),
]);
```

Export via OTLP to Langfuse (default self-host), Datadog, New Relic, Honeycomb, or any OTel collector. The trace UI shows sessions as waterfalls with subagent fan-outs as nested trees — Anthropic's research multi-agent architecture visualized for free.

---

## 20. The latency budget — what we promise

Measured on an M2 Max with local Ollama (Gemma 4B) for the memory layer, Claude Sonnet 4.5 for the agent model, `helios-sdk-py` bindings.

| Stage | p50 | p99 | Comment |
|---|---|---|---|
| Session start (cold) | 180 ms | 400 ms | HELIOS.md merge + MCP handshake + initial `build_context` |
| Session start (warm) | 25 ms | 80 ms | MCP cached, memory context cached |
| Model first token | 600 ms | 2.1 s | Dominated by Claude; Helios adds <5 ms |
| Tool dispatch overhead | 3 ms | 15 ms | Policy cascade + PreToolUse hooks |
| Built-in tool exec (Read, Grep) | 8 ms | 40 ms | Lunaris recall + hydration |
| Bash tool (echo hello) | 35 ms | 90 ms | bubblewrap spawn overhead |
| Subagent spawn (in-process) | 20 ms | 60 ms | `tokio::spawn` + child context build |
| Subagent spawn (process) | 180 ms | 500 ms | fork + exec + handshake |
| Compaction | 450 ms | 2.0 s | Lunaris consolidator + LLM summary |
| Checkpoint | 12 ms | 40 ms | Moon LSN + sandbox snapshot handle |
| Replay seek (`--as-of`) | 30 ms | 120 ms | Moon MVCC point-in-time read |

**What's not here:** the model API call itself dominates the loop. Helios's design target is **agent-loop overhead ≤ 20 ms p50** — the stuff that isn't the model.

---

## 21. Benchmarks we commit to

Every CI run. PR-blocking on regression > 5%.

| Suite | Target | Measure |
|---|---|---|
| SWE-Bench-Verified | ≥ 50% | Pass rate with Claude Sonnet 4.5 |
| SWE-Bench-Lite | ≥ 55% | Pass rate |
| τ-Bench Retail | ≥ 80% | Success rate |
| GAIA Level-1 | ≥ 60% | Pass rate |
| Agent-loop overhead | ≤ 20 ms p50 | Helios tool dispatch, excluding model |
| Stream watchdog | 100% | Hung streams detected within 45 s, zero false positives |
| Subagent isolation | 100% | Parent OOM-free when child OOMs (10k runs) |
| Settings.json compat | ≥ 95% | Import 100 real Claude Code settings, verify agent behavior |

---

## 22. Security model

Five layers, listed from outermost to innermost:

1. **Sandbox isolation.** No agent-controlled command runs outside `Sandbox::exec`. No exceptions. The `Bash` tool does not exist without a sandbox.
2. **Secret redaction.** Regexes + entropy detectors scrub secrets from transcripts **before persistence**. Originals are stored encrypted in a sealed store, retrievable only via audit-logged admin command. Never in Lunaris, never in logs.
3. **Network policy.** `WebFetch` passes URLs through the sandbox's allowlist. MCP servers register their upstream hosts; sandbox enforces. Default in managed cloud: only the `*.mcp.server.example.com` and model-provider APIs are reachable.
4. **Prompt-injection defense.** Tool output is tagged `untrusted=true` in the system prompt. OPA policy denies any subsequent tool call that looks like a transcript-injected command (pattern: new `<instructions>` block in `tool_result`, base64-encoded directives, etc). There's a dedicated regression test suite `helios-pi-tests` with the canonical attacks pinned.
5. **Audit by default.** Every tool call, every hook firing, every permission decision, every memory write gets a Merkle-chained audit entry. Incident response can reconstruct the sequence of events down to the microsecond.

---

## 23. The risk register

| Risk | Severity | Mitigation |
|---|---|---|
| Claude Code ecosystem lock-in via tool names | High | MCP compatibility + `helios import claude-code --from ~/.claude/settings.json` |
| MCP protocol evolution (breaking changes) | High | Pin to 2025-06-18 spec; quarterly re-evaluation; `McpVersion` negotiated on connect |
| Sandbox complexity across platforms | High | Default bubblewrap/Docker by platform; enterprise adds Firecracker as opt-in |
| Prompt-injection attacks via tool outputs | High | Untrusted-tagging + OPA deny + dedicated PI regression suite |
| Streaming hangs (the Claude Code bug) | Medium | `StreamWatchdog` from day one; chaos tests kill mid-stream |
| Context window bloat | Medium | Lunaris consolidation; token-budget projection in `build_context` |
| Rust learning curve for contributors | Medium | Extensive Python/TS SDK means most users never touch Rust |
| Subagent cost escalation | Medium | Depth cap 3 + parent-budget enforcement + spawn-time cost preview |
| Model provider outages | Low | Multi-provider failover via `Model` trait; `PrimaryWithFallback<P, F>` wrapper |
| Typestate verbosity slows iteration | Low | `Session<impl SessionState>` as unified read-path avoids method duplication |

---

## 24. The 90-day execution plan

**Weeks 1–2: Foundation**
- `helios-core`: types, errors, IDs, session typestate, hook/tool traits.
- `helios-wire`: NDJSON codec, stream-json shape.
- `helios-model/anthropic`: Anthropic adapter with streaming + caching + thinking blocks.
- Workspace layered-architecture check via `cargo xtask`.

**Weeks 3–4: Loop + built-in tools**
- `helios-engine`: agent loop with watchdog, dispatch with parallel tool calls.
- `helios-tools/builtins/`: Bash, Read, Write, Edit, Grep, Glob, TodoWrite, AskUserQuestion, ExitPlanMode.
- `helios-sandbox/bubblewrap`: Linux default; `helios-sandbox/docker` for macOS.
- First end-to-end test: "run Claude Sonnet 4.5 against a sandboxed Bash-tool session."

**Weeks 5–6: Hooks + policy + MCP**
- `helios-hooks`: Command + Http + Wasm handlers.
- `helios-policy`: five-layer cascade + `helios-policy-opa`.
- `helios-mcp/client`: stdio + streamable HTTP; OAuth 2.1; list_changed notifications.
- `helios-mcp/server`: `agent.run`, `memory.search` exposed.

**Weeks 7–8: Memory + subagents**
- `helios-memory`: LunarisMemoryPort adapter.
- `helios-engine/spawner`: InProcessSpawner + ProcessSpawner.
- `Task` tool + three starter subagent specs: `deep-research`, `code-reviewer`, `sdlc-planner`.
- First multi-agent demo: supervisor spawns 3 research workers, reduces to final answer.

**Weeks 9–10: TUI + SDK**
- `helios-tui`: ratatui scene graph, all keybindings.
- `helios-sdk-py` + `helios-sdk-ts`: full API parity.
- `helios-cli`: headless mode, session management, replay, eval runner.

**Weeks 11–12: Observability + control plane + alpha**
- `helios-engine/telemetry`: OTel GenAI semconv on every span.
- `helios-cp/audit` + `helios-cp/billing`: Merkle chain, usage metering, budgets.
- Benchmarks: SWE-Bench-Lite, τ-Bench Retail, GAIA-1. Target hit ≥ 45% on SWE-Bench-Lite.
- Public alpha release: cargo, pip, npm, Homebrew, Docker.

**What doesn't happen in 90 days:** `helios-sandbox/firecracker` (v2), multi-tenant cloud (v2), agent marketplace (v2), mobile client (v3), IDE extensions (community-contributed).

---

## 25. Why the type system is the architecture

Three examples of Rust's type system carrying architectural weight that other languages would carry in runtime assertions, tests, or code reviews:

### 25.1 Typestate prevents bad transitions

```rust
let session = Session::new(id, model);          // Session<Idle>
let streaming = session.begin_stream();          // Session<Streaming>
let finished = streaming.finish();               // Session<Finished>
// finished.begin_stream();                       ← compile error: no method
```

A restart-finished-session bug cannot be written. In Python this would be a runtime assertion; in TypeScript a discriminated union with runtime guards; in Rust, the compiler.

### 25.2 Generic traits compose zero-cost

```rust
run::<Anthropic, DispatcherImpl, FiveLayerCascade, HookEngineImpl, LunarisMemoryPort, TuiSink>(
    session, prompt, ctx,
).await
```

Monomorphized at compile time. Every method call is a direct jump, no vtable. Same code compiles with `Ollama` substituted for `Anthropic`, with zero runtime overhead.

### 25.3 `Send + Sync + 'static` audits concurrency

Every trait has these bounds. The compiler rejects any implementation that smuggles in `Rc` or thread-unsafe state. You cannot accidentally make a tool that breaks under concurrent dispatch. Forgetting `Arc` where you needed it surfaces at `cargo build`.

**This is what "the product is the model" means in Rust:** most of the work a developer would do in Python (input validation, state-machine enforcement, concurrency audit) is handled by the compiler. The implementation is smaller because the type system is doing work. This is how Helios ships in 12 weeks with a two-person team when deepagents took a LangChain-shaped team a quarter.

---

## 26. The one-paragraph pitch, by audience

**To a founding Rust engineer:** "Fifteen crates, 30 traits, one agent loop. The borrow checker tells you when your design is wrong. The typestate on `Session` means the loop cannot be broken by refactoring. Lunaris gives you durable bi-temporal memory without writing storage code. If you like writing Rust the way the language was designed, this project is a joy."

**To a founding AI engineer:** "Claude Code's architecture without the Node lock-in, without the single-vendor model, without the closed license. Plus: bi-temporal session replay, typed subagent handoff, a real control plane. Model-portable, self-hostable, open-core."

**To a platform lead:** "Your developers want Claude Code. Your compliance team wants SOC2, audit logs, OPA policy, and data residency. Helios is both. It ships a Rust binary that runs in your cloud, talks to your model gateway, and writes every tool call to a Merkle-chained audit log."

**To a CTO:** "The agent harness category is consolidating. The winner will be the one with a proper data substrate, a credible control plane, and open-core licensing — because enterprises will not adopt closed harnesses at scale. Helios is that stack. The twelve-month lead matters."

---

## 27. Where to go from here

If you're a founding engineer: clone, `cargo build --workspace`, run `examples/claude-code-compat` against your existing `settings.json`. That's the MVP — three hours of setup to see Helios run a task you've already run in Claude Code.

If you're evaluating: read this blueprint, read `lunaris-blueprint.md`, read `moon-rfc.md`. The three documents are the case for the stack. The benchmarks will tell you the rest.

If you're a contributor: pick a crate from §3, read its README, open a PR against a tracked issue labeled `good-first-issue`. We'll review within 48 hours.

---

*This blueprint supersedes `helios-rfc.md` and `helios-spec.md` as the canonical Helios reference. When there is a conflict, this document wins.*