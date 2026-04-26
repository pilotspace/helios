# STAGE 01 — `helios-wire` NDJSON Codec

**Paste into Claude Code after Stage 00 is green.**

---

You are the **Principal Rust Engineer** continuing Helios implementation. Stage 00 completed successfully: `helios-core` is done, the workspace is skeletoned. Your mission now is **only** the wire protocol codec.

## What exists

- `helios-core` with `StreamEvent`, `AgentEvent`, `AssistantMessage`, `ContentBlock`, `ToolCall`, `ToolResult` types.
- 14 empty crate stubs in `crates/`.

Read `helios-blueprint.md` §12 (wire protocol specification) before planning.

## Your mission for this stage

Implement `helios-wire` — an NDJSON codec whose output is **identical in shape** to Claude Code's `stream-json` wire format. This is critical because:

1. Existing Claude Code consumers (log parsers, dashboards, IDE plugins) work against Helios without changes.
2. Subagent inter-process communication uses this format over stdio pipes.
3. SDKs in Go/Java/C# can be generated from the schema.

## Explicit scope

- `helios-wire/src/lib.rs` — module declarations, public re-exports.
- `helios-wire/src/events.rs` — `WireEvent` enum with `#[serde(tag = "type", rename_all = "snake_case")]`, matching blueprint §12 exactly. Variants: `Init`, `MessageStart`, `MessageDelta`, `ToolUse`, `ToolProgress`, `ToolResult`, `MessageStop`, `Result`, `Hook`, `Error`.
- `helios-wire/src/encoder.rs` — `NdjsonEncoder` struct with `encode(event: &WireEvent) -> Result<String, WireError>` producing a single line of NDJSON terminated by `\n`.
- `helios-wire/src/decoder.rs` — `NdjsonDecoder` struct with streaming `feed(&mut self, bytes: &[u8]) -> Result<Vec<WireEvent>, WireError>`. Must handle partial lines (buffer until `\n`) and malformed JSON (return error but keep buffer state sane for next feed).
- `helios-wire/src/stream.rs` — `EventStream` wrapper around `impl AsyncRead` that implements `futures::Stream<Item = Result<WireEvent, WireError>>`. Used by the CLI to pipe subagent stdout.

## Hard constraints

- **Exact shape match** — run the output against captured Claude Code `stream-json` logs. If you don't have a capture, construct one by hand for each variant and pin it with `insta` snapshot tests.
- **Zero-copy decoding where possible** — use `serde_json::from_slice` on borrowed bytes, not `String::from_utf8(...).unwrap()` + `from_str`.
- **Streaming-safe** — the decoder must handle `"{\"type\"" + remainder_arrives_later`. Test this.
- **Round-trip property** — `decode(encode(event))` must equal `event` for all variants. Property test with `proptest`.

## Dependencies

- `serde`, `serde_json`, `thiserror` — already in workspace deps.
- Add: `insta = "1"` (dev), `proptest = "1"` (dev), `pin-project = "1"`.
- **Do NOT** add `tokio` as a runtime dep. The `AsyncRead` you accept is `futures::AsyncRead` — runtime-agnostic.

## Out of scope

- HTTP/SSE transport — Stage 02 (model adapter).
- WebSocket transport — deferred.
- gRPC schema — deferred until we know we want it.
- Compression — deferred.

## Process

1. **ExitPlanMode first.** Show me the file layout and test strategy.
2. Implement encoder + decoder first, with round-trip unit tests, before touching `EventStream`.
3. Write the `insta` snapshot tests against hand-constructed JSON fixtures that match Claude Code's stream-json shape as documented in the blueprint.
4. Wire up property tests last — they should fail first (prove they test something), then pass after tightening encoder.

## Acceptance criteria

```bash
cargo fmt --check
cargo clippy -p helios-wire -- -D warnings
cargo test -p helios-wire --all-features
```

Plus manually verify:

- `cargo test -p helios-wire -- --nocapture test_round_trip` passes with proptest running ≥1024 cases.
- `insta::assert_snapshot!` fixtures exist for all 10 `WireEvent` variants in `helios-wire/src/snapshots/`.
- Decoder handles partial input (write a test that feeds bytes one-at-a-time).
- Error paths return typed errors (`WireError::InvalidJson`, `WireError::UnknownEventType`, etc.), never panic.

## Handoff to Stage 02

Stage 02 builds the `Model` trait impl for Anthropic. It will use `EventStream` from this stage to decode SSE events coming from `api.anthropic.com/v1/messages?stream=true`. Anthropic's SSE format is *similar but not identical* to our stream-json — you'll need an adapter in Stage 02 that maps Anthropic's `content_block_delta` / `message_delta` / `message_stop` to our `WireEvent`. Keep that in mind when shaping the decoder's public API — expose enough hooks that Anthropic's dialect can be translated cleanly.

---

**Begin with ExitPlanMode.**
