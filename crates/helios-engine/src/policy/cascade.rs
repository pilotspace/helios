//! Pure five-layer cascade — no I/O, no tokio runtime.
//!
//! Layer order per CONTEXT D-15: `deny > hook > allow > mode > ask`. Layer 5
//! falls through to [`Decision::Allow`] when no rule matched anywhere
//! (default-allow per RESEARCH §3.5 final branch).
//!
//! Exposed as a `pub` sync function so:
//! 1. The Criterion bench can call it without spinning a tokio runtime inside
//!    the timing window.
//! 2. Module-internal tests can assert cascade order without `#[tokio::test]`.
//!
//! The async [`helios_core::traits::Policy::evaluate`] implementation in
//! `policy/mod.rs` is a thin `Ok(resolve(..))` wrapper.

use helios_core::hook::{HookDecision, HookOutcome};
use helios_core::permission::{Decision, DenyReason};
use helios_core::tool::ToolCall;

use super::{Policy, Rule};

/// Evaluate the five-layer cascade for `call` against `policy` and the
/// outcomes produced by the `PreToolUse` hook fire (`hook_outcomes`).
///
/// Allocation profile: zero allocs on the hot path when rules don't match
/// (most calls). A matched `deny` clones the rule identifier (1 `String`) into
/// the denial reason; matched hook blocks clone the hook's reason string.
#[must_use]
pub fn resolve(policy: &Policy, call: &ToolCall, hook_outcomes: &[HookOutcome]) -> Decision {
    // Layer 1 — explicit deny. First match wins; rule identifier surfaces in
    // the denial reason so users can locate the offending rule.
    if let Some(rule) = policy.deny.iter().find(|r| rule_matches(r, call)) {
        return Decision::Deny {
            reason: DenyReason::PolicyDeny {
                rule: rule.identifier(),
            },
        };
    }

    // Layer 2 — terminal hook outcome. `is_terminal()` covers both
    // `decision: Some(Block)` and `continue_: Some(false)`. A `Block` outcome
    // produces `DenyReason::HookBlock`; `continue_=Some(false)` without
    // `Block` surfaces as a generic hook-stop denial.
    if let Some(outcome) = hook_outcomes.iter().find(|o| o.is_terminal()) {
        if matches!(outcome.decision, Some(HookDecision::Block)) {
            return Decision::Deny {
                reason: DenyReason::HookBlock {
                    reason: outcome.reason.clone().unwrap_or_default(),
                },
            };
        }
        // continue_ = Some(false) without explicit Block
        return Decision::Deny {
            reason: DenyReason::HookBlock {
                reason: outcome
                    .reason
                    .clone()
                    .unwrap_or_else(|| "hook requested stop".into()),
            },
        };
    }

    // Layer 3 — explicit allow.
    if policy.allow.iter().any(|r| rule_matches(r, call)) {
        return Decision::Allow;
    }

    // Layer 4 — mode layer. Conservative `is_read_only` predicate: only
    // `Read` and `Grep` are considered read-only by name. The dispatcher
    // could plumb per-tool schemas through a future `ToolIntrospector`
    // trait, but for ENG-07 the name-based heuristic matches claude-code's
    // `Tool.isReadOnly = true` set (`Read`, `Grep`).
    let is_read_only = matches!(call.name.as_str(), "Read" | "Grep");
    if let Some(d) = policy.mode.resolve(call, is_read_only) {
        return d;
    }

    // Layer 5 — ask.
    if policy.ask.iter().any(|r| rule_matches(r, call)) {
        return Decision::Ask;
    }

    // Default-allow fallthrough (RESEARCH §3.5).
    Decision::Allow
}

/// Whether `rule` matches `call`. Pure predicate — never panics.
fn rule_matches(rule: &Rule, call: &ToolCall) -> bool {
    match rule {
        Rule::ToolName(g) => g.matches(&call.name),
        Rule::ToolNameWithArg {
            name,
            arg_key,
            arg_pattern,
        } => {
            if call.name != *name {
                return false;
            }
            call.input
                .get(arg_key)
                .and_then(serde_json::Value::as_str)
                .is_some_and(|s| arg_pattern.matches(s))
        },
        Rule::FilePathPrefix {
            tools,
            path_pattern,
        } => {
            if !tools.iter().any(|t| t == &call.name) {
                return false;
            }
            call.input
                .get("path")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|p| path_pattern.matches(p))
        },
    }
}
