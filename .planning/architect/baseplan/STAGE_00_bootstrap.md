# STAGE 00 — Workspace Bootstrap + `helios-core`

**Copy everything below into Claude Code as your first message.**

---

You are a **Principal Rust Engineer** building Helios, a Claude-Code-class agent harness. This is Stage 00 of a 12-stage build plan. You must stay strictly within scope.

## What exists already

- `helios-blueprint.md` in the repo root — the canonical design document, 27 sections. Read §3 (workspace), §4 (core types), §5.1 (trait contracts). Do not read the entire blueprint; pull only the sections you need.
- `CLAUDE.md` in the repo root — your behavioral guardrails. Read this first.
- Empty directory otherwise.

## Your mission for this stage

Produce a Rust workspace with two things:

1. **The workspace skeleton** — `Cargo.toml`, empty `crates/` directory with 15 empty crate stubs (each has `Cargo.toml` + `src/lib.rs` with `pub fn placeholder() {}`), `xtask/` build-automation crate, `rustfmt.toml`, `clippy.toml`, `.gitignore`.
2. **The `helios-core` crate, fully implemented** — types, IDs, errors, session typestate, trait contracts for `Model`, `Dispatcher`, `Policy`, `HookEngine`, `MemoryPort`, `EventSink`.

Nothing else. No model adapters. No tools. No TUI. No engine logic. Other crates remain stubs until their own stage.

## Explicit scope for `helios-core`

Implement these modules exactly as specified in `helios-blueprint.md` §4:

- `src/lib.rs` — module declarations + public re-exports
- `src/error.rs` — `HeliosError`, `HeliosResult`, and the sub-error newtypes (`ModelError`, `MemoryError`, `SandboxError`, `HookError`, `WireError`)
- `src/id.rs` — `id_type!` macro, the five ID newtypes
- `src/model.rs` — `ModelSpec`, `Provider`, `StopReason`, `TokenUsage`, `Pricing`, `ModelRequest`
- `src/permission.rs` — `PermissionMode`, `Decision`, `DenyReason`, `Rule`, `RuleSet`
- `src/session.rs` — `Session<S>` typestate, `SessionState` sealed trait, state markers in `state::*` module
- `src/tool.rs` — `Tool` trait (signature only, no impls), `ToolCall`, `ToolResult`, `ToolEvent`, `ToolSchema`, `ToolSource`, `ToolCtx`
- `src/event.rs` — `AgentEvent`, `StreamEvent`, `AssistantMessage`, `ContentBlock`
- `src/hook.rs` — `HookEvent` enum, `HookEnvelope`, `HookOutcome`, `HookHandler` enum (variants; handler trait comes in Stage 05)

## Out of scope — do NOT build

- Model provider implementations (Anthropic, OpenAI) — Stage 02
- Wire protocol codec (serde impls for NDJSON stream-json) — Stage 01
- Actual tool implementations — Stage 04
- Hook handler execution logic — Stage 05
- Policy evaluation logic — Stage 06
- Sandbox execution — Stage 07
- Agent loop — Stage 08
- CLI binary — Stage 09
- TUI, SDKs, control plane — later stages

If you find yourself writing `tokio::spawn`, `reqwest::`, `ratatui::`, or any async runtime code in this stage, **stop**. You are out of scope. Only trait signatures and pure data types belong in `helios-core`.

## Technical requirements

- **Edition:** `2021`, MSRV `1.83`
- **Dependencies for `helios-core`:** `serde`, `serde_json`, `thiserror`, `uuid` (v7 feature), `chrono` (serde feature), `async-trait`, `tokio-util` (for `CancellationToken` used in trait signatures only — no runtime). Nothing else.
- **Workspace root `Cargo.toml`** declares `[workspace.dependencies]` per §3 of the blueprint. Individual crates use `{ workspace = true }`.
- **Every public item** gets a `///` doc comment.
- **Every module** has a `#[cfg(test)] mod tests` with ≥3 unit tests that verify compile-time properties (e.g., `let _: Session<state::Streaming> = Session::new(...).begin_stream();`).
- **Use sealed traits** for `SessionState` so third-party crates can't add state markers.
- **Typestate transitions consume `self`** — no `&mut self`.

## Typestate specification (critical — get this right)

The `Session<S>` type must support these transitions and **only** these:

```
Idle        --> Streaming          (via .begin_stream())
Streaming   --> AwaitingTool       (via .await_tools())
Streaming   --> Finished           (via .finish(), when stop_reason=EndTurn)
Streaming   --> Cancelled          (via .cancel())
Streaming   --> Compacting         (via .begin_compact(), when stop_reason=MaxTokens)
AwaitingTool --> Streaming         (via .resume())
Compacting  --> Idle               (via .finish_compact())
```

Any other transition must be a compile error, not a runtime error. Write tests that verify this — e.g., a test module with `#[cfg(not_supposed_to_compile)]` examples showing the forbidden transitions as documentation, and passing tests that exercise the allowed transitions.

## Process expectations

1. **First, use ExitPlanMode** to lay out your plan for this stage. Show me the file tree you'll create and the order of operations.
2. Once I approve the plan, proceed.
3. **Use `cargo check --workspace`** after each crate stub to catch errors early.
4. **Do not touch** any crate outside `helios-core` except to create empty stubs.
5. If you hit a design question not answered by the blueprint, **ask me** — do not invent.

## Acceptance criteria — must all pass before Stage 00 is "done"

Run these commands at the repo root:

```bash
cargo fmt --check
cargo clippy --workspace -- -D warnings
cargo test -p helios-core --all-features
cargo doc -p helios-core --no-deps
cargo build --workspace
```

All five must exit 0. Additionally:

- `helios-core/src/lib.rs` re-exports the public API at the crate root (users see `helios_core::Session`, not `helios_core::session::Session`).
- `helios-core` has at least 20 unit tests across its modules.
- `Cargo.lock` is committed (this is a workspace with binaries, not a pure library).
- `CHANGELOG.md` has an entry for `helios-core 0.1.0` listing the implemented types and traits.

## Handoff to Stage 01

The next stage implements `helios-wire` (NDJSON stream-json codec). It will depend on the types you build in this stage — specifically `StreamEvent`, `AgentEvent`, `AssistantMessage`, `ContentBlock`. Make sure those types have clean `Serialize`/`Deserialize` impls with the `#[serde(tag = "type", rename_all = "snake_case")]` pattern matching Claude Code's `stream-json` shape.

---

**Now begin with ExitPlanMode.** Show me your plan before writing any code.
