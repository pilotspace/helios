# STAGE 06 — `helios-policy` Five-Layer Cascade

**Paste into Claude Code after Stage 05 is green.**

---

You are the **Principal Rust Engineer** continuing Helios. Stage 05 shipped the hook engine. Now we build the permission policy — a pure function of state. This is the smallest but most security-critical crate.

## What exists

- `helios-core`: `Policy` trait, `Decision` enum, `PermissionMode` enum, `Rule`, `RuleSet`, `DenyReason`.
- `helios-hooks`: `HookOutcome` with `is_terminal()` method.

Read `helios-blueprint.md` §9 (policy) before planning. The five-layer cascade is the core algorithm.

## Your mission for this stage

Build `helios-policy` with:

1. **`FiveLayerCascade`** — pure-function implementation of the cascade: `deny > hook > allow > mode > ask`.
2. **Rule matching** — glob and regex rules against tool names and argument values.
3. **`settings.json` integration** — parse `permissions.allow`, `permissions.deny`, `permissions.ask` arrays.
4. **Comprehensive unit tests** — the cascade is security-critical; every edge case gets a test.

## Why pure function?

The cascade is deterministic: given `(call, session, hook_outcomes, rules)`, the decision is fixed. This property matters because:

- Security teams can audit by reading one function.
- Tests are trivial (no mocking needed).
- Bugs surface immediately (you can fuzz the inputs and assert invariants).
- The `helios-policy-opa` variant (future) swaps the implementation without changing the interface.

## Explicit scope

### `crates/helios-policy/src/lib.rs`
Module declarations. Public re-exports of `FiveLayerCascade`, `RuleParser`, `PolicyError`.

### `crates/helios-policy/src/cascade.rs`

```rust
pub struct FiveLayerCascade {
    deny_rules:  RuleSet,
    allow_rules: RuleSet,
    ask_rules:   RuleSet,
}

impl FiveLayerCascade {
    pub fn new() -> Self;
    pub fn with_rules(deny: RuleSet, allow: RuleSet, ask: RuleSet) -> Self;
    pub fn from_settings(s: &Settings) -> Result<Self, PolicyError>;
}

#[async_trait]
impl Policy for FiveLayerCascade {
    async fn evaluate(
        &self,
        call: &ToolCall,
        session: &Session,
        hook_outcomes: &[HookOutcome],
    ) -> Decision {
        // Layer 1: deny rules win
        if self.deny_rules.matches(call) {
            return Decision::Deny(DenyReason::Rule("deny rule".into()));
        }

        // Layer 2: hook decisions
        for outcome in hook_outcomes {
            if outcome.is_terminal() {
                return outcome.to_decision();
            }
        }

        // Layer 3: allow rules
        if self.allow_rules.matches(call) {
            return Decision::Allow;
        }

        // Layer 4: mode default
        match session.permission_mode {
            PermissionMode::Bypass => Decision::Allow,
            PermissionMode::DontAsk => Decision::Deny(DenyReason::NotInAllowlist),
            PermissionMode::Plan if !call.is_read_only() => {
                Decision::Deny(DenyReason::PlanMode)
            }
            PermissionMode::AcceptEdits if call.is_edit() => Decision::Allow,
            _ if self.ask_rules.matches(call) => Decision::Ask,
            _ => Decision::Ask,
        }

        // Layer 5 (Ask) resolved upstream via canUseTool / TUI prompt
    }
}
```

### `crates/helios-policy/src/rules.rs`

```rust
pub struct RuleSet {
    rules: Vec<Rule>,
}

pub enum Rule {
    /// Match by tool name, exact or glob. E.g. "Bash", "mcp__*__*", "Read"
    ToolName(GlobPattern),
    /// Match by tool name + argument predicate. E.g. "Bash(command:rm -rf *)"
    ToolNameWithArg {
        name:        GlobPattern,
        arg_key:     String,
        arg_pattern: GlobPattern,
    },
    /// Match by file path prefix for Read/Write/Edit tools. E.g. "Write(/etc/*)"
    FilePathPrefix {
        tools: Vec<String>,       // which tools this applies to
        path_pattern: GlobPattern,
    },
}

impl RuleSet {
    pub fn parse(lines: &[String]) -> Result<Self, PolicyError>;
    pub fn matches(&self, call: &ToolCall) -> bool;
    pub fn push(&mut self, rule: Rule);
}
```

### `crates/helios-policy/src/glob.rs`

Glob patterns: `*` matches any single segment, `**` matches any number of segments, literal otherwise.

Use the `globset` crate — it's faster than `regex` for this use case and has the right semantics.

```rust
pub struct GlobPattern {
    matcher: globset::GlobMatcher,
    original: String, // for debug/error messages
}

impl GlobPattern {
    pub fn new(pat: &str) -> Result<Self, PolicyError>;
    pub fn matches(&self, s: &str) -> bool;
}
```

### `crates/helios-policy/src/parser.rs`

Claude Code rules have syntax like:
- `"Read"` — match any Read call
- `"Bash(ls *)"` — match Bash with first arg matching glob
- `"Bash(command:rm -rf *)"` — match Bash where `command` arg matches glob
- `"Write(./src/**/*.rs)"` — match Write to any .rs file under src/
- `"mcp__github__*"` — match any GitHub MCP tool
- `"*"` — match all tools (dangerous; only in deny rules usually)

Build a parser that converts these strings to `Rule` variants. Unit-test each syntax form.

## Hard constraints

- **Pure function.** `evaluate()` does no I/O, no async work, no locking. Take what you need as params.
- **Deny always wins.** Order of deny > hook > allow > mode is non-negotiable; test that inversion attempts fail.
- **Rule compilation happens once at load time.** Don't re-parse globs on every call.
- **Fuzz-test the parser** with `cargo-fuzz` — malformed rule strings must never panic.
- **No `.unwrap()`** anywhere, including tests. Tests use `.expect()` with context strings.

## Out of scope

- OPA/Rego integration — future `helios-policy-opa` crate, separate stage.
- Multi-tenant policy resolution — control-plane concern.
- YAML frontend for Rego — defer.
- Conditional rules based on session depth, time of day, etc. — defer; add a `RuleContext` field if needed but don't implement the logic.

## Process

1. **ExitPlanMode** with file layout and test plan.
2. Implement `GlobPattern` first with fuzz tests.
3. Implement `Rule` and `RuleSet::matches()` with tests covering each `Rule` variant.
4. Implement the rule parser with snapshot tests against the Claude Code rule syntax examples.
5. Implement `FiveLayerCascade::evaluate()` last with tests covering all 5 layers + combinations.

## Acceptance criteria

```bash
cargo fmt --check
cargo clippy -p helios-policy -- -D warnings
cargo test -p helios-policy --all-features
```

Plus these specific tests must exist:

- **Deny always wins** — call matches both `deny` and `allow` rules; decision is Deny.
- **Hook terminal beats allow rule** — hook outcome is Deny; even though allow rule matches, decision is Deny.
- **Plan mode blocks writes** — session in Plan mode, Write call with no deny/allow rule; decision is Deny.
- **AcceptEdits mode allows Edit** — session in AcceptEdits mode, Edit call; decision is Allow.
- **Bypass mode** doesn't skip deny rules — Deny rule + Bypass mode; decision is still Deny.
- **DontAsk mode** requires allow rule — DontAsk mode, no allow rule matches; decision is Deny.
- **Rule parser** handles every example from the blueprint.
- **Fuzz test** runs ≥10,000 cases without panics.
- Cascade evaluation completes in <10 µs p99 (criterion benchmark).

## Handoff to Stage 07

Stage 07 (`helios-sandbox`) implements the `Sandbox` trait. Policy decisions lead to either execution (Allow) or denial (Deny). The sandbox is only invoked after policy passes. Make sure `Decision::Allow` carries no additional state — the cascade's output is enough.

Stage 08 (agent loop) calls `policy.evaluate()` for every tool call, passing the current `Session` and all `HookOutcome`s from the `PreToolUse` fire. The loop's behavior for each `Decision` variant:
- `Allow` → proceed to sandbox execution
- `Deny(reason)` → return synthetic `ToolResult::denied(call, reason)` to the model
- `Ask` → call `EventSink::ask_user(&call)` and block until response; convert `bool` to Allow/Deny

Make sure these three paths are cleanly typed.

---

**Begin with ExitPlanMode.**
