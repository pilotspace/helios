# STAGE 04 — `helios-tools` Built-in Tools

**Paste into Claude Code after Stage 03 is green.**

---

You are the **Principal Rust Engineer** continuing Helios. Stage 03 shipped `InMemoryPort`. Now we build the first four tools — `Read`, `Write`, `Bash`, `Grep`. These four are enough to prove the agent loop works end-to-end in Stage 08.

## What exists

- `helios-core`: `Tool` trait signature, `ToolCall`, `ToolResult`, `ToolEvent`, `ToolSchema`, `ToolCtx`.
- `helios-memory`: `InMemoryPort` for Write/Read/Grep to delegate into.

Read `helios-blueprint.md` §6 (tools) and §6.1 (the Write tool example) before planning.

## Your mission for this stage

Four tools, plus a `ToolRegistry` that resolves names to implementations.

**The names must match Claude Code exactly** — `Read`, `Write`, `Bash`, `Grep`. This is load-bearing: users will have `settings.json` from Claude Code with permission rules referencing these names. We inherit Claude Code's prompt training by preserving tool names and descriptions.

## Explicit scope

### `crates/helios-tools/src/lib.rs`
Module declarations, public re-exports.

### `crates/helios-tools/src/registry.rs`
```rust
pub struct ToolRegistry {
    builtins: HashMap<String, Arc<dyn Tool>>,
    sdk:      HashMap<String, Arc<dyn Tool>>,
    user:     HashMap<String, Arc<dyn Tool>>,
    // mcp: ArcSwap<HashMap<...>> — Stage 12
}

impl ToolRegistry {
    pub fn new() -> Self;
    pub fn with_builtins(self) -> Self;  // registers the four tools from this stage
    pub fn register_sdk(&mut self, tool: Arc<dyn Tool>);
    pub fn register_user(&mut self, tool: Arc<dyn Tool>);
    pub fn resolve(&self, name: &str) -> Option<Arc<dyn Tool>>;
    pub fn schemas(&self) -> Vec<ToolSchema>;
    pub fn has_tool(&self, name: &str) -> bool;
}
```

### `crates/helios-tools/src/builtins/`

Each tool gets its own file: `read.rs`, `write.rs`, `bash.rs`, `grep.rs`.

#### `Read` tool
- **Input schema:** `{ path: string, offset?: integer, limit?: integer }`
- **Behavior:** Query `MemoryPort` (via `ToolCtx::memory()`) for episodes where `source == format!("helios:fs/{}", path)`. Reconstruct the content. If `offset`/`limit` given, slice lines. Return with `cat -n` style line numbers.
- **Read-only** — `read_only()` returns `true`. No permission prompt needed in `default` mode.
- **Fallback:** If no such episode exists in memory, fall back to reading the actual filesystem via `tokio::fs`. This lets the agent read source files it didn't write itself. The filesystem path is sandboxed to `ToolCtx::cwd()` — reject absolute paths outside cwd with `ToolError::PathEscape`.

#### `Write` tool
- **Input schema:** `{ path: string, content: string }`
- **Behavior:** Create an `AgentEvent::ToolProduced { tool: "Write", path, content }`, project to `MemoryPort`. Also write to real filesystem under `ToolCtx::cwd()`.
- **Side-effecting** — `read_only()` returns `false`. Requires approval in `default` mode (policy cascade handles this in Stage 06).
- **Atomicity:** Use `tokio::fs::write` + `File::sync_all` before returning. If the memory projection succeeds but the FS write fails, log a warn but return the memory-side success — the next Read will reconstruct from memory.

#### `Bash` tool
- **Input schema:** `{ command: string, timeout_ms?: integer, run_in_background?: boolean, cwd?: string }`
- **Behavior (Stage 04 scope):** Execute via `tokio::process::Command` in `ToolCtx::cwd()` (or provided `cwd`), capture stdout+stderr, return combined output. Timeout via `tokio::time::timeout`.
- **Sandbox-aware** — check `ToolCtx::sandbox()`. If present, delegate execution to it (implemented in Stage 07). If not (local-dev mode), run directly with a log warn about "unsandboxed execution."
- **No background jobs yet** — `run_in_background = true` returns `ToolError::NotYetImplemented`. Stage 07 or later.
- **Side-effecting** — always requires approval.

#### `Grep` tool
- **Input schema:** `{ pattern: string, path?: string, glob?: string, output_mode?: "files" | "content" | "count" }`
- **Behavior:** Two modes:
  1. **Memory-first** — query `MemoryPort::build_context(session_id, unlimited)` and regex-match against episode contents. Return matching episodes.
  2. **Filesystem fallback** — if `path` or `glob` is given and no memory hits, shell out to `rg` (ripgrep) via `tokio::process::Command`. Fail with `ToolError::RipgrepNotFound` if `rg` isn't on PATH.
- **Read-only**.

### `crates/helios-tools/src/prompts/`
Four Markdown files containing the verbose tool descriptions. **Copy these verbatim from publicly available Claude Code documentation** (or from the `yasasbanukaofficial/claude-code` reverse engineering repo — web-search for the current URL). These prompts are load-bearing. Don't rewrite them; the model's training expects this exact language.

If you can't find the exact prompts, use web search to locate documentation of Claude Code's Read/Write/Bash/Grep tool descriptions. Cite the source in a comment at the top of each file. **Never paste copyrighted blocks longer than 15 words verbatim** — instead, reference-link and reconstruct the *shape* of the prompt in your own words while preserving the critical technical details (e.g., "Read tool reads files with cat -n style line numbers, handles offset/limit parameters, accepts PDFs and images, auto-approved in default mode"). This is a copyright-safe paraphrase.

## Hard constraints

- **Every tool is `Send + Sync + 'static`.**
- **Every tool returns `BoxStream<'static, ToolEvent>`** — streaming from the start. For tools that produce one output, wrap in `futures::stream::once`.
- **No `.unwrap()` in tool code** — all failures return `ToolEvent::Err { message }`.
- **Schemas are JSON Schema draft-07** compatible. Validate the input against the schema before executing. Use `jsonschema = "0.28"` (add to workspace deps).
- **Path traversal defense** — every path input goes through `ToolCtx::resolve_path(&self, p: &str) -> Result<PathBuf, ToolError>` which rejects `..`, absolute paths outside cwd, and symlinks that escape cwd. Write unit tests that try to break it (fuzz with `cargo-fuzz` is a bonus).

## Out of scope

- All other built-in tools (`Edit`, `MultiEdit`, `Glob`, `Task`, `WebFetch`, `WebSearch`, `TodoWrite`, `AskUserQuestion`, `ExitPlanMode`, `Memory`, `Checkpoint`) — future stages or after alpha.
- MCP tools — Stage 12.
- User-registered SDK tools — Stage 11.
- Sandbox execution — the interface is stubbed here; implementation lands in Stage 07.
- Progress streaming for long-running Bash commands — Stage 08 will show it works end-to-end but real streaming UX is a TUI concern.

## Process

1. **ExitPlanMode** with file layout and test plan.
2. Build `ToolRegistry` first — it's the simplest and everything else plugs into it.
3. Build tools in order: `Read` → `Write` → `Grep` → `Bash`. Each one gets its own unit tests before moving on.
4. Path-traversal tests come before happy-path tests. Prove the defense first.
5. Schema validation is tested against hand-crafted bad inputs.

## Acceptance criteria

```bash
cargo fmt --check
cargo clippy -p helios-tools -- -D warnings
cargo test -p helios-tools --all-features
```

Plus:

- ≥20 unit tests across the four tools (5+ each).
- Path-traversal test coverage: `../../../etc/passwd`, `/etc/passwd`, symlink escapes all rejected.
- Bash tool test uses `echo hello` — verify stdout captured, exit code 0.
- Grep tool test verifies both memory-first and filesystem fallback paths.
- Schema validation catches missing `path` on Read, non-string `content` on Write.

## Handoff to Stage 05

Stage 05 (`helios-hooks`) will wrap tool execution with `PreToolUse`/`PostToolUse` events. The hook engine expects `ToolCall` (input) and `ToolResult` (output). Make sure your `ToolEvent` stream ends with a terminal event that the agent loop (Stage 08) can convert into a `ToolResult` for hook consumption.

Stage 06 (`helios-policy`) will gate tool execution. The `read_only()` method you implement here feeds directly into policy decisions — `Plan` mode rejects non-readonly tools.

---

**Begin with ExitPlanMode.**
