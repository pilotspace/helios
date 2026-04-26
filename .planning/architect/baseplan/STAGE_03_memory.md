# STAGE 03 — `helios-memory` with In-Memory Fake

**Paste into Claude Code after Stage 02 is green.**

---

You are the **Principal Rust Engineer** continuing Helios. Stage 02 shipped model adapters. Now we build the memory layer — but with a **fake implementation** that the agent loop can depend on before real Lunaris is available.

## What exists

- `helios-core`: `MemoryPort` trait signature, `AgentEvent`, `SessionId`, `Message`, `CompactionReport`.
- `helios-model`: `Model` trait for use in compaction summarization.

Read `helios-blueprint.md` §15 (`helios-memory`) and `lunaris-blueprint.md` §3 (the six DataPoints and MemoryProtocol verbs) before planning.

## Your mission for this stage

Build `helios-memory` with **two** implementations of `MemoryPort`:

1. **`InMemoryPort`** — a `tokio::sync::RwLock<HashMap<SessionId, SessionBuffer>>` implementation that satisfies the contract with zero external dependencies. Used by tests and early SDK mode.
2. **`LunarisPort`** — a stub that imports `lunaris` (from the sibling repo) and delegates. **Feature-gated behind `lunaris` feature so it doesn't break builds if the Lunaris crate isn't checked out.** Do not implement the methods yet — they're all `todo!()` with a comment pointing to the future Stage-13 work.

The `InMemoryPort` is enough to get Stages 04-11 working end-to-end. Lunaris integration lands later without touching the agent loop.

## Why a fake?

The blueprint's §15 makes Helios's memory "bi-temporal, cross-session, consolidated." Those properties come from Lunaris. We don't have Lunaris ready (separate repo, Stage 13). But the agent loop needs *something* that satisfies `MemoryPort` to compile and run.

**The contract is what matters.** If `InMemoryPort` satisfies the contract, the loop can be tested. When `LunarisPort` is filled in, it slots in as a drop-in replacement — the agent loop doesn't notice.

## Explicit scope

### `crates/helios-memory/src/lib.rs`
Module declarations. Public re-exports of `InMemoryPort`, `LunarisPort` (feature-gated), `MemoryError`, `CompactionReport`.

### `crates/helios-memory/src/in_memory.rs`

```rust
pub struct InMemoryPort {
    sessions: Arc<RwLock<HashMap<SessionId, SessionBuffer>>>,
    summarizer: Option<Arc<dyn Model>>,  // Optional; if present, compact() uses it
    max_buffer_events: usize,            // soft cap before warn-log
}

struct SessionBuffer {
    events: Vec<TimedEvent>,             // append-only log
    compact_count: u32,                  // incremented each compaction
}

struct TimedEvent {
    at: chrono::DateTime<Utc>,
    event: AgentEvent,
}

impl InMemoryPort {
    pub fn new() -> Self;
    pub fn with_summarizer(self, model: Arc<dyn Model>) -> Self;
    pub fn event_count(&self, sid: SessionId) -> usize; // for tests
}

#[async_trait]
impl MemoryPort for InMemoryPort {
    async fn project(&self, sid: SessionId, ev: &AgentEvent) -> Result<(), MemoryError> { /* ... */ }
    async fn build_context(&self, sid: SessionId, budget_tokens: u32) -> Result<Vec<Message>, MemoryError> { /* ... */ }
    async fn compact(&self, sid: SessionId) -> Result<CompactionReport, MemoryError> { /* ... */ }
}
```

**`build_context` semantics for the fake:**
- Pull the session's `events`.
- Filter to just `UserPrompt` and `AssistantMessage` variants (skip `Stream`, `ToolProgress`).
- Estimate tokens via a simple `text.len() / 4` heuristic.
- Trim from the front until under budget. Never truncate a single message mid-way — drop whole messages.
- Return `Vec<Message>` in chronological order.

**`compact` semantics for the fake:**
- If no summarizer, drop the oldest N/2 events and log a warn.
- If summarizer present, send the oldest N/2 events as one concatenated `Message::user("Summarize this conversation history: ...")` to the model, get a single assistant message back, replace the dropped events with a synthetic `AgentEvent::AssistantMessage` containing that summary.
- Return `CompactionReport { before: event_count, after: event_count_after, tokens_saved: estimated }`.

### `crates/helios-memory/src/lunaris.rs` (feature-gated)

```rust
#[cfg(feature = "lunaris")]
pub struct LunarisPort {
    client: Arc<lunaris::Lunaris>,
}

#[cfg(feature = "lunaris")]
impl LunarisPort {
    pub fn new(client: Arc<lunaris::Lunaris>) -> Self { Self { client } }
}

#[cfg(feature = "lunaris")]
#[async_trait]
impl MemoryPort for LunarisPort {
    async fn project(&self, _sid: SessionId, _ev: &AgentEvent) -> Result<(), MemoryError> {
        todo!("Stage 13: delegate to lunaris.ingest()")
    }
    async fn build_context(&self, _sid: SessionId, _budget: u32) -> Result<Vec<Message>, MemoryError> {
        todo!("Stage 13: call lunaris.recall() + recent_turns() and merge")
    }
    async fn compact(&self, _sid: SessionId) -> Result<CompactionReport, MemoryError> {
        todo!("Stage 13: trigger lunaris consolidator")
    }
}
```

## Hard constraints

- **`InMemoryPort` is thread-safe.** `Arc<RwLock<...>>` around the hashmap. Multiple concurrent `project()` calls for different sessions must not block each other. Use `RwLock::write()` for the outer map insertion; once a session exists, operations on its buffer can use `tokio::sync::Mutex` inside the `SessionBuffer` struct for fine-grained locking. Benchmark with criterion — 10k `project` calls across 100 sessions should complete in under 50 ms.
- **No locks held across `.await`.** Enforce this — if you find yourself doing `let buf = map.read().await; something.await; buf.push(...)`, refactor.
- **Deterministic** — no random IDs, no wall-clock time in observable behavior. `chrono::Utc::now()` can be used for timestamps but not for ordering decisions.
- **Feature flag enforcement** — `cargo build -p helios-memory --no-default-features` must succeed and skip the Lunaris module entirely.

## Out of scope

- Real Lunaris integration — Stage 13.
- Bi-temporal queries — wait for Lunaris.
- Cross-session memory recall — wait for Lunaris. `InMemoryPort` is per-session only.
- Consolidation worker — wait for Lunaris.
- Embeddings, vector search, graph traversal — wait for Lunaris.

When real Lunaris arrives in Stage 13, all of these appear "for free" without changing the agent loop. That's the point.

## Process

1. **ExitPlanMode** with file layout and test plan.
2. Implement `SessionBuffer` + `TimedEvent` first — these are private data types, test them in isolation.
3. Implement `project()` and `build_context()` — these can be tested against `MockModel` from Stage 02 by running a fake session.
4. Implement `compact()` — requires `MockModel` to return a canned summary.
5. Add `LunarisPort` stub last. Verify `cargo build -p helios-memory --no-default-features` works.

## Acceptance criteria

```bash
cargo fmt --check
cargo clippy -p helios-memory --all-features -- -D warnings
cargo test -p helios-memory --all-features
cargo build -p helios-memory --no-default-features
cargo build -p helios-memory --features lunaris
```

Plus:

- ≥10 unit tests covering: empty session, single event, budget-capped context, compaction without summarizer, compaction with summarizer, concurrent project calls across sessions.
- ≥1 criterion benchmark in `benches/` measuring `project` throughput.
- Doc tests on `InMemoryPort::new()` and `with_summarizer()` showing typical usage.
- No `unwrap()` outside tests.

## Handoff to Stage 04

Stage 04 (tools) will use `MemoryPort::project()` heavily — every `Write`/`Edit`/`Read` tool call projects an event. The `ToolCtx` passed to tools will hold `Arc<dyn MemoryPort>`. Make sure your `InMemoryPort` is `Send + Sync + 'static` so it can be wrapped in `Arc<dyn MemoryPort>`.

Stage 08 (agent loop) will call `compact()` when context usage exceeds 80% of the model's window. Make sure `CompactionReport` tells the loop how much was reclaimed so it can log correctly.

---

**Begin with ExitPlanMode.**
