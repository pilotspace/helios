# Helios — Claude Code Build Prompts

This folder contains **12 staged prompts** for implementing Helios using Claude Code. Each prompt produces a working, testable milestone. Each prompt assumes the previous stage is complete.

## How to use these prompts

1. **Open Claude Code** in an empty directory where you want the Helios monorepo.
2. **Copy `STAGE_00_bootstrap.md` contents** into Claude Code as the first message.
3. **Review Claude Code's plan** (ExitPlanMode). Approve or iterate.
4. **Let Claude Code execute.** It will use its own Edit, Write, Bash, Read tools.
5. **Run the acceptance check** at the bottom of each prompt (always `cargo test -p <crate>` or similar).
6. **If green, move to the next stage.** If red, paste the error back and Claude Code iterates.

## The 12 stages

| Stage | Scope | Why this order | Time estimate |
|---|---|---|---|
| 00 | Workspace + `helios-core` types | Everything depends on types. Nothing else compiles without this. | 1 day |
| 01 | `helios-wire` NDJSON codec | Isolated, pure serde. No dependencies. Tests prove it works. | 0.5 day |
| 02 | `helios-model` + Anthropic adapter | Mock-first. Real API second. Agent loop needs a `Model` to drive. | 2 days |
| 03 | `helios-memory` with fake in-memory Lunaris | Loop needs memory but we don't have real Lunaris yet. Stub it cleanly. | 1 day |
| 04 | `helios-tools` built-ins (Read/Write/Bash/Grep) | Four tools enough to prove the loop. Rest added later. | 2 days |
| 05 | `helios-hooks` Command handler only | Wasm/Http deferred. Command covers 90% of use cases. | 1 day |
| 06 | `helios-policy` five-layer cascade | Pure function. Heavy unit tests. | 1 day |
| 07 | `helios-sandbox` bubblewrap + local-pty | Linux default + macOS fallback. Docker/Firecracker later. | 1.5 days |
| 08 | `helios-engine` agent loop (the big one) | Now we have every trait impl it needs. Typestate + watchdog + dispatch. | 3 days |
| 09 | `helios-cli` headless mode | `helios -p "prompt"` — non-interactive. Proves end-to-end. | 1 day |
| 10 | `helios-tui` ratatui renderer | Interactive UX. Non-critical but completes the product. | 2 days |
| 11 | `helios-sdk-py` bindings | Python SDK via PyO3. Ships Helios to most users. | 1.5 days |

**Total: ~17 days of Claude Code work for one engineer to drive.** In practice expect 3–4 weeks with review, iteration, and the occasional rollback.

## What's deliberately deferred

- **MCP client/server** (`helios-mcp`) — stage 12+, after the agent loop is solid. Can stub tool schemas manually during early stages.
- **Real Lunaris integration** — stage 13, once Lunaris's own `cargo add lunaris` is published. Until then, the `MemoryPort` trait is backed by an in-memory HashMap that satisfies the contract.
- **TypeScript SDK** — stage 14, after Python SDK proves the NAPI-RS pattern.
- **Control plane** (`helios-cp`) — separate 4-week workstream. The SDK + self-hosted binary ships first.
- **Firecracker / E2B sandboxes** — stage 15+. Bubblewrap + Docker cover the first production deployments.
- **Wasm hooks** — stage 16. Command hooks ship first.

## Prompt engineering decisions

Every prompt in this folder follows the same template:

1. **Role prime** — puts Claude Code in the Senior Rust Engineer mode.
2. **Context** — exactly what exists already, where the blueprint lives, what's in scope.
3. **Out of scope** — explicit list of things NOT to build yet. This is the most important section for keeping Claude Code focused.
4. **Acceptance tests** — `cargo test` / `cargo build` commands that must pass before the stage is "done."
5. **Handoff notes** — what the next stage will need from this one.

These are **not** single-shot prompts. They're conversational starters. Claude Code will use its ExitPlanMode, ask clarifying questions, and iterate — that's desired. The prompt's job is to bound the scope, not script the implementation.

## Before you start

**Upload these files into your Claude Code project directory first:**

- `moon-rfc.md`, `moon-spec.md` (for substrate context — Helios doesn't implement Moon but depends on it conceptually)
- `lunaris-blueprint.md` (Helios's memory substrate)
- `helios-blueprint.md` (the canonical Helios design — all 27 sections)

Claude Code will reference these via its `Read` tool. Don't paste them into prompts; let Claude Code pull the sections it needs.

**Create a `CLAUDE.md` at the repo root** with this content before running stage 00:

```markdown
# Helios Development Guidelines

## Architecture
- Rust workspace, 15 crates, layered architecture (core → engine → infra).
- `helios-core` is pure: no I/O, no async runtime, no external deps beyond serde + thiserror.
- Every trait is `Send + Sync + 'static`. Every async trait uses `#[async_trait]`.
- Prefer generics + static dispatch. `Box<dyn Trait>` only where runtime polymorphism is genuinely required.

## Code standards
- `cargo fmt --check` and `cargo clippy -- -D warnings` must pass.
- Every public item has `///` doc comment.
- Every crate has `#[cfg(test)] mod tests` with ≥5 unit tests.
- No `unwrap()` or `expect()` outside tests — use `?` and `.context()`.
- No `panic!()` in library code.

## Naming
- Crate names: `helios-<layer>` kebab-case.
- Module names: snake_case.
- Type names: PascalCase.
- ID newtypes via the `id_type!` macro (see helios-core/src/id.rs when it exists).

## Reference blueprint
- Master design: `helios-blueprint.md` (in repo root).
- Layered architecture rules, trait contracts, and workspace structure come from §3-§7 of that document.
- When in doubt, read the blueprint. Don't invent new patterns.

## Testing discipline
- Unit tests per crate (inline `#[cfg(test)]`).
- Integration tests in `tests/` for cross-crate behavior.
- Criterion benchmarks in `benches/` for any hot-path code.
- Property tests (proptest) for codec and policy logic.

## PR discipline
- One crate per PR during initial build.
- PR must pass `cargo test --all-features -p <crate>` before merge.
- Acceptance criteria come from the stage prompt.
```

This `CLAUDE.md` is what Claude Code reads at session start. It sets the behavioral guardrails for every stage.

---

## The stage files

- [`STAGE_00_bootstrap.md`](./STAGE_00_bootstrap.md) — Workspace + helios-core
- [`STAGE_01_wire.md`](./STAGE_01_wire.md) — NDJSON codec
- [`STAGE_02_model.md`](./STAGE_02_model.md) — Model trait + Anthropic adapter
- [`STAGE_03_memory.md`](./STAGE_03_memory.md) — MemoryPort with in-memory fake
- [`STAGE_04_tools.md`](./STAGE_04_tools.md) — Built-in tools (Read/Write/Bash/Grep)
- [`STAGE_05_hooks.md`](./STAGE_05_hooks.md) — Hook engine (Command handler)
- [`STAGE_06_policy.md`](./STAGE_06_policy.md) — Permission cascade
- [`STAGE_07_sandbox.md`](./STAGE_07_sandbox.md) — Bubblewrap + local-pty
- [`STAGE_08_engine.md`](./STAGE_08_engine.md) — Agent loop (the big one)
- [`STAGE_09_cli.md`](./STAGE_09_cli.md) — Headless CLI
- [`STAGE_10_tui.md`](./STAGE_10_tui.md) — ratatui interactive mode
- [`STAGE_11_sdk_py.md`](./STAGE_11_sdk_py.md) — Python SDK via PyO3

## Using a single prompt vs staged prompts

**Single-prompt approach (not recommended):**
Pasting the whole `helios-blueprint.md` into Claude Code and saying "build this" will produce: broken code, missing types, incomplete tests, hallucinated dependencies, and a frustrated engineer. Don't do this.

**Staged approach (this folder):**
Each stage is ~1-3 days of bounded work. Claude Code can finish a stage, you review, tests pass, move on. Compounding small wins beats one heroic attempt.

---

*Start with STAGE_00. Don't skip ahead.*
