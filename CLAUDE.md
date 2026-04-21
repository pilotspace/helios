# Helios Development Guidelines

**For Claude Code when working in this repository.** These guardrails are load-bearing. Read before writing any code.

---

## Project posture

Helios is a Rust agent harness with the architectural DNA of Claude Code — tool-driven while loop, file-first session state, hook-gated permissions, subagent isolation — generalized into a three-mode product (embedded SDK, self-hosted control plane, managed cloud). Memory is backed by Lunaris (bi-temporal) over Moon (data substrate).

**Canonical references (read these, don't invent alternatives):**
- Master design: `.planning/architect/blueprint.md` — 27 sections. Workspace layout §3, core types §4, agent loop §5, tools §6, subagents §7, hooks §8, policy §9, MCP §10, sandbox §11, wire §12, TUI §13, model §14, memory §15, SDKs §16.
- Build plan: `.planning/architect/baseplan/README.md` — 12 stages, each with scope + acceptance criteria.
- Corrections (baseplan vs. reference reality): `.planning/architect/CORRECTIONS.md` — read after blueprint; it overrides where they conflict.

When a stage prompt and the blueprint conflict, prefer the blueprint. When reality (the sibling `lunaris`/`moon`/`claude-code` repos) conflicts with the blueprint, prefer reality and update CORRECTIONS.md.

## Architecture

- **Rust workspace, 15 crates, layered architecture** (`core → engine → infra → binaries`). Dependency arrows always point inward.
- `helios-core` is **pure** — no I/O, no async runtime, no external deps beyond `serde`, `serde_json`, `thiserror`, `uuid`, `chrono`, `async-trait`, `tokio-util` (for `CancellationToken` in trait signatures only).
- Every trait is `Send + Sync + 'static`. Every async trait uses `#[async_trait]`.
- Prefer generics + static dispatch. `Box<dyn Trait>` / `Arc<dyn Trait>` only where runtime polymorphism is genuinely required (tool registries, hook handlers, model registry).
- The **`Session<S>` typestate** is mandatory — illegal state transitions must be compile errors, not runtime errors. See blueprint §4.2.

## Code standards

- `cargo fmt --check` and `cargo clippy --workspace -- -D warnings` must pass before every commit.
- `#![warn(missing_docs)]` on every public crate root. Every public item has `///` doc comment.
- Every crate has `#[cfg(test)] mod tests` with ≥3 unit tests per module.
- **No `.unwrap()` or `.expect()` in library code.** Use `?` and `.context()`. Tests may use `.expect("reason")`.
- **No `panic!()` in library code** except truly unrecoverable invariants (corrupted state).
- **Every `unsafe` block has a `// SAFETY:` comment** explaining the upheld invariant. Default posture: `#![forbid(unsafe_code)]` unless a crate documents why it needs unsafe.
- **No `.await` while holding locks.** Enforce via clippy `await_holding_lock = "deny"`.

## Toolchain

- **MSRV:** `1.94` — matches sibling `lunaris` and `moon` workspaces. (Original blueprint said 1.83; bumped to 1.94 so we can embed lunaris without fork. See CORRECTIONS.md §MSRV.)
- **Edition:** `2024`.
- **Release profile:** `opt-level = 3`, `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `strip = true`.

## Dependency versions

- **Use the latest stable version** of every library. The version pins in `blueprint.md` §3 are illustrative snapshots from blueprint authoring time — do **not** copy them verbatim. At STAGE_00 run `cargo add <crate>` (which resolves to latest) or `cargo search <crate>` and pick the newest `0.x` / `1.x` that compiles under MSRV 1.94.
- When a breaking release lands upstream, bump. Don't pin to an old minor to avoid migration work — pay the migration cost once, not every PR.
- **Exceptions** (require explicit justification in PR):
  - `lunaris = { path = "../lunaris/crates/lunaris" }` — local path dep, version is whatever that workspace exposes.
  - `pyo3` / `pyo3-async-runtimes` / `napi` — bindings; match the paired `maturin` / `napi-rs` CLI version in `pyproject.toml` / `package.json`.
  - Any crate with a CVE or known soundness issue pinned to the patched version.
- After every `Cargo.lock` change: `cargo audit` must pass. Add to pre-commit if you find yourself forgetting.

## Naming

- Crate names: `helios-<layer>`, kebab-case. E.g. `helios-core`, `helios-engine`, `helios-sdk-py`.
- Module names: `snake_case`.
- Type / trait names: `PascalCase`.
- Functions / methods: `snake_case`.
- Constants: `SCREAMING_SNAKE_CASE`.
- ID newtypes via the `id_type!` macro in `helios-core/src/id.rs` (once it exists after STAGE_00).
- Lifetimes: `'a`, `'conn`, `'static` — lowercase, descriptive when non-trivial.

## Testing discipline

- **Unit tests** per crate inline in `#[cfg(test)] mod tests`.
- **Integration tests** in `tests/` for cross-crate behavior.
- **Property tests** (`proptest`) for codec (`helios-wire`) and policy (`helios-policy`).
- **Snapshot tests** (`insta`) for wire event fixtures, settings.json parsing, CLI output.
- **Criterion benchmarks** in `benches/` for any hot-path code (`helios-engine` agent loop, `helios-wire` codec, `helios-policy` cascade).
- **`trybuild` compile-fail tests** in `tests/compile_fail/` for typestate guarantees.
- Tests that require network: **use `wiremock`**. No live API calls in `cargo test`.

## PR discipline

- **One crate per PR during initial build.** Stages are atomic — don't ship half of `helios-engine`.
- PR must pass `cargo test --all-features -p <crate>` and `cargo clippy -p <crate> -- -D warnings` before merge.
- Acceptance criteria come from the stage prompt. If you add or relax a criterion, explain why in the PR description.
- `cargo xtask check-layers` enforces the layered-architecture rules (blueprint §3). Run before pushing.

## Git commit format

```
<type>(<scope>): <short summary>

<body — detailed description, motivation, context>

<footer — references to issues, breaking changes>
author: Tin Dang
```

Types: `feat`, `fix`, `refactor`, `docs`, `test`, `chore`, `perf`, `ci`, `build`, `style`, `revert`.
Scope: `core`, `engine`, `tools`, `hooks`, `policy`, `mcp`, `sandbox`, `wire`, `tui`, `model`, `memory`, `sdk-py`, `sdk-ts`, `cli`, `cp`.

## Hard rules

- **MUST use `mcp__serena`** for code search/browse/symbols when working inside the Helios repo after STAGE_00. Before STAGE_00 (empty repo), use Grep/Glob.
- **MUST design for failure** in every IO path: timeouts, cancellation propagation, retries with backoff, circuit breakers where appropriate. The `StreamWatchdog` in `helios-engine` is the canonical example — reproduce that pattern.
- **MUST validate new features** via red/green TDD. Write the failing test first.
- **NEVER `--no-verify`** on git commits or pushes unless the user explicitly authorized it.
- **NEVER `Box<dyn Trait>`** where generics suffice. Static dispatch first; dynamic only at the configuration boundary.

## Reference codebases

These are sibling checkouts, **read-only from Helios's perspective**:

- `/Users/tindang/workspaces/tind-repo/moon` — Redis-compatible data substrate. Helios consumes transitively via `lunaris-storage-moon`. Moon is a single binary+library crate (not a workspace).
- `/Users/tindang/workspaces/tind-repo/lunaris` — bi-temporal memory layer. Helios's `MemoryPort` adapter wraps `lunaris::Lunaris` and `lunaris::recipes::HeliosScratchpad`. Facade crate is at `lunaris/crates/lunaris/` (not `lunaris-core`).
- `/Users/tindang/workspaces/tind-repo/claude-code` — reference TypeScript harness. Helios's wire protocol, hook envelope, and settings.json shape match it for drop-in compatibility. Authoritative schemas: `entrypoints/sdk/coreSchemas.ts`, `schemas/hooks.ts`, `utils/settings/types.ts`.

**Do not import from these repos directly.** Consume lunaris via `Cargo.toml` path dep. Port claude-code concepts by reading its TS and reimplementing in Rust.
