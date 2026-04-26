# STAGE 02 — `helios-model` + Anthropic Adapter

**Paste into Claude Code after Stage 01 is green.**

---

You are the **Principal Rust Engineer** continuing Helios. Stage 01 shipped the NDJSON codec. Now we wire up the first `Model` implementation.

**Claude is the priority model per the blueprint.** Build Anthropic first, cleanly. Other providers come later.

## What exists

- `helios-core`: `Model` trait signature, `ModelRequest`, `StreamEvent`, `StopReason`, `TokenUsage`, `Pricing`.
- `helios-wire`: `WireEvent` codec.

Read `helios-blueprint.md` §14 (model adapters) and the "Streaming wire protocol" sections of the Anthropic Messages API docs (use web search for current API version — the 2025-06 version supports prompt caching and thinking blocks).

## Your mission for this stage

Implement `helios-model` with:

1. **`MockModel`** — a test double that replays a scripted sequence of `StreamEvent`s. This is critical so Stages 03-08 can test against a deterministic model without API calls.
2. **`Anthropic` adapter** — real SSE streaming against `api.anthropic.com`, with prompt caching, thinking blocks, and tool use.
3. **`ModelRegistry`** — a lookup from `ModelSpec` → `Arc<dyn Model>` so the CLI can resolve `"claude-sonnet-4-5"` to the right adapter at runtime.

## Explicit scope

### `crates/helios-model/src/lib.rs`
Module declarations, public re-exports of `MockModel`, `Anthropic`, `ModelRegistry`, `Pricing`, `ProviderError`.

### `crates/helios-model/src/mock.rs`
```rust
pub struct MockModel {
    spec: ModelSpec,
    scripted: Arc<Mutex<VecDeque<Vec<StreamEvent>>>>, // one Vec per call
    pricing: Pricing,
    context_window: u32,
}

impl MockModel {
    pub fn new(spec: ModelSpec) -> Self { /* empty script */ }
    pub fn with_response(self, events: Vec<StreamEvent>) -> Self { /* push */ }
    pub fn call_count(&self) -> usize;
}
```
Implements `Model`. When `stream()` is called, pops the front of the scripted queue and returns it as a stream. If queue empty, return `ModelError::NoScriptedResponse`. Tests elsewhere rely on this being deterministic.

### `crates/helios-model/src/anthropic/mod.rs`
```rust
pub struct Anthropic {
    client:   reqwest::Client,
    api_key:  SecretString,
    base_url: String,                   // default https://api.anthropic.com
    version:  String,                    // "2023-06-01" with beta header for thinking
    spec:     ModelSpec,
    pricing:  Pricing,
}
```
Implements `Model`. Uses `reqwest` with `rustls-tls` feature. Streams `Server-Sent Events` from `/v1/messages?stream=true`. Translates Anthropic's SSE event shapes into our `StreamEvent` enum. Handles:

- `message_start` → `StreamEvent::MessageStart`
- `content_block_start` with `tool_use` type → `StreamEvent::ToolUseStart`
- `content_block_delta` with `text_delta` → `StreamEvent::TextDelta`
- `content_block_delta` with `input_json_delta` → `StreamEvent::InputJsonDelta`
- `content_block_delta` with `thinking_delta` → `StreamEvent::ThinkingDelta` (add this variant to `helios-core` in this stage — it's an Anthropic-specific addition; other providers get `ThinkingDelta { text: "" }` as a no-op)
- `content_block_stop` → `StreamEvent::ContentBlockStop`
- `message_delta` with `usage` → accumulate token counts
- `message_stop` → `StreamEvent::MessageStop { stop_reason, usage }`
- `:ping` keepalive → `StreamEvent::Ping` (Stage 08's watchdog relies on this)
- `error` event → propagate as `ModelError::ApiError`

### `crates/helios-model/src/anthropic/request.rs`
Struct for the JSON body Anthropic expects, including:
- `model`, `max_tokens`, `messages`, `system`, `tools`
- `thinking` (type + budget_tokens for extended thinking)
- `cache_control` on system messages and tool definitions when caching is enabled

### `crates/helios-model/src/registry.rs`
```rust
pub struct ModelRegistry {
    providers: HashMap<Provider, Arc<dyn Fn(ModelSpec) -> Arc<dyn Model> + Send + Sync>>,
}
impl ModelRegistry {
    pub fn new() -> Self;
    pub fn register<M: Model + 'static>(&mut self, provider: Provider, ctor: impl Fn(ModelSpec) -> M + Send + Sync + 'static);
    pub fn resolve(&self, spec: &ModelSpec) -> Result<Arc<dyn Model>, ModelError>;
    pub fn bootstrap_defaults(&mut self); // registers Anthropic (and MockModel under Provider::Mock)
}
```

## Out of scope

- OpenAI, Gemini, Ollama, Bedrock adapters — future stages (but the trait design must accommodate them without breaking changes).
- Streaming to the UI — Stage 09/10.
- Prompt template engine — Stage 08.
- Rate limiting, retry policies — future infra stage (but log a `TODO` comment noting where they'd slot in).

## Hard constraints

- **No `tokio::runtime::Runtime::new()`** inside library code. We only return futures; the runtime is provided by the binary.
- **`api_key: SecretString`** via the `secrecy` crate — never debug-print the key. Add `secrecy = "0.10"` to workspace deps.
- **Cancellation must be honored.** `tokio::select!` between the stream and `CancellationToken::cancelled()` on every chunk.
- **Back-pressure** — the stream yields events as soon as the SSE buffer has a complete event. Never buffer the whole response.
- **Test with a mock HTTP server.** Use `wiremock = "0.6"` (dev-dep) to serve a recorded SSE stream. No network calls in tests.

## Anthropic SSE format reference

A typical streamed response looks like:

```
event: message_start
data: {"type":"message_start","message":{"id":"msg_...","model":"claude-sonnet-4-5","usage":{"input_tokens":120,"cache_creation_input_tokens":0,"cache_read_input_tokens":0,"output_tokens":0}}}

event: content_block_start
data: {"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}

event: content_block_delta
data: {"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hello"}}

event: content_block_delta
data: {"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":" world"}}

event: content_block_stop
data: {"type":"content_block_stop","index":0}

event: message_delta
data: {"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":15}}

event: message_stop
data: {"type":"message_stop"}
```

Pin at least 3 of these as `insta` fixtures. If you don't have live API access, construct them by hand from the Anthropic docs (use web search to verify current format — API versions drift).

## Process

1. **ExitPlanMode** with your file layout and test strategy.
2. Build `MockModel` first. Write 5 tests against it to prove the `Model` trait is sane.
3. Build the SSE decoder (private to `anthropic::sse` module). Test with wiremock.
4. Build the request builder (`anthropic::request`). Unit-test the JSON produced against Anthropic's expected shape.
5. Wire it all together in `Anthropic::stream()`.
6. Build the registry last.

## Acceptance criteria

```bash
cargo fmt --check
cargo clippy -p helios-model -- -D warnings
cargo test -p helios-model --all-features
```

Plus:

- `MockModel` has ≥8 unit tests covering empty script, single response, multiple responses, cancellation mid-stream.
- `Anthropic` adapter has ≥6 integration tests against wiremock covering: happy path text response, tool-use response, thinking-block response, `:ping` keepalive, network error, malformed SSE.
- `cargo doc -p helios-model --no-deps` renders without warnings.
- **No hardcoded API keys in tests.** All keys via `SecretString::from("test-key")`.
- **No live network calls in `cargo test`.** Use wiremock for everything.

## Handoff to Stage 03

Stage 03 (`helios-memory`) will use `Arc<dyn Model>` indirectly — the agent loop calls `Model::stream()` to generate content, and `MemoryPort::compact()` in Stage 08 will use a *separate* model instance (possibly smaller/cheaper) to summarize old turns. Make sure `ModelRegistry` can hold multiple `Arc<dyn Model>` instances under different `ModelSpec` keys.

---

**Begin with ExitPlanMode.**
