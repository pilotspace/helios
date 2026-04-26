# STAGE 05 — `helios-hooks` with Command Handler

**Paste into Claude Code after Stage 04 is green.**

---

You are the **Principal Rust Engineer** continuing Helios. Stage 04 shipped the four built-in tools. Now we build the hook engine — but only the `Command` handler for this stage. `Http`, `Prompt`, and `Wasm` handlers come later.

## What exists

- `helios-core`: `HookEvent` enum, `HookEnvelope`, `HookOutcome`, `HookHandler` enum (variants).
- `helios-tools`: tools that fire events this engine will handle.

Read `helios-blueprint.md` §8 (hooks) before planning. Read §8.1 (Wasm handler) for context on what's coming later but **do not implement Wasm in this stage**.

## Your mission for this stage

Build `helios-hooks`:

1. **`HookEngine` trait impl** (`CommandHookEngine`) that fires hook events to registered handlers.
2. **`Command` handler** — spawn a subprocess, feed JSON envelope on stdin, parse JSON outcome from stdout.
3. **`settings.json` parser** matching Claude Code's format so users can bring their existing configs.

## Why only Command?

80% of Claude Code users have Command-style hooks (shell scripts, Python one-liners). Shipping Command alone gives us coverage for most real-world configs. `Http`, `Prompt`, `Wasm` are enhancements that slot in behind the same `Handler` trait later without touching the engine.

## Explicit scope

### `crates/helios-hooks/src/lib.rs`
Module declarations, public re-exports.

### `crates/helios-hooks/src/engine.rs`

```rust
#[async_trait]
pub trait Handler: Send + Sync + 'static {
    async fn run(&self, envelope: HookEnvelope) -> Result<HookOutcome, HookError>;
    fn kind(&self) -> &'static str; // "command" | "http" | "prompt" | "wasm"
}

pub struct CommandHookEngine {
    matchers: Vec<HookMatcher>,   // (event, match_pattern, handler)
}

struct HookMatcher {
    event:    HookEvent,
    matcher:  MatchRule,             // by tool name, by regex, or always
    handler:  Arc<dyn Handler>,
    priority: i32,                   // lower = runs first
}

pub enum MatchRule {
    Always,
    ToolName(String),
    ToolPattern(regex::Regex),
}

impl CommandHookEngine {
    pub fn new() -> Self;
    pub fn register(&mut self, event: HookEvent, matcher: MatchRule, handler: Arc<dyn Handler>);
    pub fn from_settings(settings: &Settings) -> Result<Self, HookError>;
}

#[async_trait]
impl HookEngine for CommandHookEngine {
    async fn fire(&self, event: HookEvent, envelope: HookEnvelope) -> Vec<HookOutcome> { /* ... */ }
}
```

`fire()` semantics:
- Find all matchers where `matcher.event == event` and `matcher.matcher.matches(&envelope)`.
- Sort by priority ascending.
- Run sequentially (not parallel — later hooks may need to observe earlier ones' side effects).
- Collect all outcomes.
- If any outcome is `HookOutcome::Deny { ... }`, the remaining handlers still run (for logging) but the caller (agent loop) will see the deny in the list.

### `crates/helios-hooks/src/command.rs`

```rust
pub struct CommandHandler {
    exec:       String,
    args:       Vec<String>,
    timeout:    Duration,
    env:        BTreeMap<String, String>,
}

impl CommandHandler {
    pub fn new(exec: impl Into<String>) -> Self;
    pub fn arg(self, a: impl Into<String>) -> Self;
    pub fn timeout(self, d: Duration) -> Self;
    pub fn env(self, k: impl Into<String>, v: impl Into<String>) -> Self;
}

#[async_trait]
impl Handler for CommandHandler {
    async fn run(&self, envelope: HookEnvelope) -> Result<HookOutcome, HookError> {
        // 1. Spawn process via tokio::process::Command
        // 2. Write serde_json::to_vec(&envelope) to stdin; close stdin
        // 3. Wait with timeout — on timeout, kill and return HookError::Timeout
        // 4. Parse stdout as HookOutcome JSON; on parse fail, return HookError::MalformedOutput
        // 5. Include stderr in error context when exit != 0
    }
    fn kind(&self) -> &'static str { "command" }
}
```

**Process discipline:**
- **Timeouts are mandatory.** Default 30 seconds. Configurable per-handler.
- **stdin must close** before waiting on stdout, or the child may deadlock.
- **kill_on_drop** — use `tokio::process::Command::kill_on_drop(true)` so if the engine is dropped mid-hook, the child process dies.
- **Capture stderr** for debugging but don't parse it for decisions.

### `crates/helios-hooks/src/settings.rs`

Parse Claude-Code-compatible `settings.json`. Schema (subset we support in this stage):

```json
{
  "hooks": {
    "PreToolUse": [
      {
        "matcher": "Bash",
        "hooks": [
          {
            "type": "command",
            "command": "~/scripts/guard-bash.sh",
            "timeout": 5000
          }
        ]
      }
    ],
    "PostToolUse": [ ... ],
    "UserPromptSubmit": [ ... ],
    "Stop": [ ... ]
  }
}
```

**Matcher semantics:**
- Empty string or missing `matcher` → `MatchRule::Always`
- Exact string → `MatchRule::ToolName(name)`
- String containing `|`, `*`, `(` → treat as regex, build `MatchRule::ToolPattern(Regex::new(...)?)`
- This matches Claude Code behavior per public docs.

**Settings layering** (stretch for this stage — if easy, do it; if complex, defer to Stage 09):
- Enterprise → user (`~/.helios/settings.json`) → project (`./.helios/settings.json`) → local (`./.helios/settings.local.json`)
- Later layers override earlier. Merge is array-concat, not replace.

### `crates/helios-hooks/src/envelope.rs`

`HookEnvelope` construction helpers:
```rust
impl HookEnvelope {
    pub fn session(s: &Session) -> Self;
    pub fn tool(call: &ToolCall) -> Self;
    pub fn tool_result(call: &ToolCall, result: &ToolResult) -> Self;
    pub fn user_prompt(text: &str) -> Self;
    pub fn compact(report: &CompactionReport) -> Self;
}
```

Envelope serializes to the exact JSON shape Claude Code hooks expect (web-search for "Claude Code hook input schema" to verify current shape — this has drifted).

## Hard constraints

- **The process spawn must use `kill_on_drop`.** Document this in a comment. If you forget, hung hooks leak zombies.
- **All JSON boundaries are validated.** Never `serde_json::from_slice` without error handling.
- **Hook outcomes can rewrite tool input.** `HookOutcome::AllowWithUpdatedInput { updated_input: Value }` must be honored by the agent loop in Stage 08.
- **Regex compilation is done at settings-load time**, not per-fire. Cache compiled regexes in the matcher.
- **Env variables sent to hook processes** always include `HELIOS_SESSION_ID`, `HELIOS_TOOL_NAME`, `HELIOS_EVENT`.

## Out of scope

- `Http`, `Prompt`, `Wasm` handlers — future stages.
- Hook event `PreCompact`, `PostCompact`, `PreConsolidation`, `PostConsolidation`, `PreBilling`, `TaskGraphNode` — these can be in the enum (they should be, from Stage 00) but aren't fired yet. Agent loop in Stage 08 fires them.
- Async hooks that return before the child process completes (fire-and-forget) — deferred.
- Hook composition / pipelines — deferred.

## Process

1. **ExitPlanMode** with file layout and test plan.
2. Implement `CommandHandler` first with a hermetic test using `/bin/sh -c 'echo {"decision":"allow"}'`.
3. Implement `CommandHookEngine::fire()` with tests that use two handlers and verify ordering.
4. Implement `settings.json` parsing with snapshot tests against 3-4 realistic config files (both valid and malformed).
5. Add matcher regex tests — verify `Bash|Read` matches both, `Bash*` matches `BashTool`, etc.

## Acceptance criteria

```bash
cargo fmt --check
cargo clippy -p helios-hooks -- -D warnings
cargo test -p helios-hooks --all-features
```

Plus:

- ≥15 unit tests across engine/command/settings/matcher.
- Timeout test: spawn `/bin/sleep 10` with a 100 ms timeout, verify it's killed.
- Malformed output test: spawn `/bin/echo not-json`, verify `HookError::MalformedOutput`.
- Deny test: spawn a script that outputs `{"decision":"deny","reason":"test"}`, verify outcome is `Deny`.
- Allow-with-updated-input test: spawn a script that rewrites tool_input JSON, verify the envelope reflects it.
- Settings-parsing test: load a sample Claude Code `settings.json` from `tests/fixtures/`, verify all handlers register correctly.

## Handoff to Stage 06

Stage 06 (`helios-policy`) will consume `Vec<HookOutcome>` from the hook engine as input to the permission cascade. The cascade's second layer is "hook decisions" — if any hook outcome is `Deny` or `Allow` (not `Continue`), it's terminal. Make sure `HookOutcome` has a clean `is_terminal()` method for the policy to call.

Stage 08 (agent loop) will call `engine.fire(PreToolUse, HookEnvelope::tool(&call))` before every tool dispatch. If any outcome is `AllowWithUpdatedInput`, the loop updates `call.input` before executing. Design `HookOutcome` so this merge is unambiguous when multiple hooks rewrite input — last write wins, with a warn log if multiple non-identical rewrites happen.

---

**Begin with ExitPlanMode.**
