//! Policy module — ENG-07 / plan 05-03 / CONTEXT D-15..D-18.
//!
//! Five-layer cascade `deny > hook > allow > mode > ask` with three rule
//! variants ([`Rule::ToolName`], [`Rule::ToolNameWithArg`],
//! [`Rule::FilePathPrefix`]). Glob patterns are compiled **once** at
//! [`Policy::from_config`] time and cached inside [`CompiledGlob`] as
//! `Arc<glob::Pattern>` so the hot path is allocation-free.
//!
//! # B1 invariant — `Mode` lives in `crate::context`
//!
//! The canonical [`Mode`](crate::context::Mode) enum is defined in plan 05-00's
//! `crate::context` module. This module imports it via
//! `use crate::context::Mode` and attaches a cascade-specific
//! `impl Mode { fn resolve(..) }` block. Rust permits `impl` on same-crate
//! foreign-module types — the definition must not be duplicated here.
//! A grep for the Mode definition across `crates/helios-engine/src/` MUST
//! return exactly one hit — the canonical declaration in `context.rs`.
//!
//! # Hot-path shape
//!
//! The async [`helios_core::traits::Policy::evaluate`] implementation is a
//! thin wrapper around [`cascade::resolve`] — a `pub` synchronous function.
//! Bench code calls `cascade::resolve` directly to avoid tokio-runtime noise
//! inside Criterion's timing window.

pub mod cascade;

use std::sync::Arc;

use async_trait::async_trait;
use glob::Pattern;

use helios_core::error::{HeliosError, HeliosResult};
use helios_core::hook::HookOutcome;
use helios_core::permission::{Decision, DenyReason, PermissionMode};
use helios_core::tool::{SessionSnapshot, ToolCall};

// B1: single canonical Mode definition — do not redeclare below.
use crate::context::Mode;

/// A pre-compiled glob pattern. Parsing happens once at load time
/// ([`Policy::from_config`]); subsequent [`CompiledGlob::matches`] calls on the
/// hot path are lock-free and allocation-free.
#[derive(Debug, Clone)]
pub struct CompiledGlob {
    /// Original pattern string (kept for [`DenyReason::PolicyDeny::rule`]
    /// surfacing and human-readable debug output).
    pub raw: Arc<str>,
    /// Compiled pattern. `Arc` so `Clone` is a refcount bump.
    pub pat: Arc<Pattern>,
}

impl CompiledGlob {
    /// Compile `s` as a glob. Error returns [`HeliosError::PolicyDenied`] with
    /// a reason string describing the parse failure — load-time validation is
    /// the right place for glob syntax errors to surface (ENG-07 load-time
    /// budget).
    ///
    /// # Errors
    ///
    /// Returns [`HeliosError::PolicyDenied`] when `s` is not a valid
    /// `glob::Pattern` (e.g. unbalanced `[` / `]`).
    pub fn parse(s: &str) -> HeliosResult<Self> {
        let pat = Pattern::new(s).map_err(|e| HeliosError::PolicyDenied {
            reason: format!("invalid glob `{s}`: {e}"),
        })?;
        Ok(Self {
            raw: Arc::from(s),
            pat: Arc::new(pat),
        })
    }

    /// Match `candidate` against the compiled pattern.
    #[inline]
    #[must_use]
    pub fn matches(&self, candidate: &str) -> bool {
        self.pat.matches(candidate)
    }
}

/// One permission rule. Three variants per CONTEXT D-16 — no more, no less.
#[derive(Debug, Clone)]
pub enum Rule {
    /// Match on the tool's name (e.g. `Bash(*)`, `Read`).
    ToolName(CompiledGlob),
    /// Match on a specific string argument of a named tool (e.g.
    /// `Bash` with `arg_key = "command"` and `arg_pattern = "ls *"`).
    ToolNameWithArg {
        /// Tool name — exact match.
        name: String,
        /// Argument key inside `ToolCall::input`.
        arg_key: String,
        /// Pattern matched against the argument's string value.
        arg_pattern: CompiledGlob,
    },
    /// File-path rule scoped to one or more tools. Consults the `"path"` key
    /// of `ToolCall::input` (by convention for `Read` / `Write` / `Edit`).
    FilePathPrefix {
        /// Tools this rule applies to (exact name match; empty = never).
        tools: Vec<String>,
        /// Glob pattern matched against the `"path"` argument.
        path_pattern: CompiledGlob,
    },
}

impl Rule {
    /// Human-readable identifier for [`DenyReason::PolicyDeny::rule`].
    #[must_use]
    pub fn identifier(&self) -> String {
        match self {
            Self::ToolName(g) => (*g.raw).to_owned(),
            Self::ToolNameWithArg {
                name,
                arg_key,
                arg_pattern,
            } => format!("{name}({arg_key}={})", arg_pattern.raw),
            Self::FilePathPrefix { tools, path_pattern } => {
                format!("{tools:?}:path={}", path_pattern.raw)
            }
        }
    }
}

/// The cascade's `Mode` layer (layer 4 of 5). Lives on [`crate::context::Mode`]
/// because attaching behavior to a same-crate foreign-module type is legal
/// Rust and keeps the B1 single-definition invariant.
impl Mode {
    /// Resolve this mode against a tool call. Returns
    /// `Some(Decision)` when the mode has an opinion (short-circuit layer 4),
    /// or `None` to defer to the `ask` layer (layer 5).
    ///
    /// Semantics (D-17):
    /// - `Default` — no opinion, fall through.
    /// - `Plan` — deny any tool where `is_read_only == false`.
    /// - `Bypass` — allow everything (only layer 1 `deny` can still block).
    /// - `DontAsk` — deny unconditionally (caller must allow-list explicitly
    ///   to reach this layer).
    /// - `AcceptEdits` — auto-allow `Edit`; no opinion on other tools.
    #[must_use]
    pub fn resolve(self, call: &ToolCall, is_read_only: bool) -> Option<Decision> {
        match self {
            Self::Default => None,
            Self::Plan => {
                if is_read_only {
                    None
                } else {
                    Some(Decision::Deny {
                        reason: DenyReason::ModeDeny {
                            mode: PermissionMode::Plan,
                        },
                    })
                }
            }
            Self::Bypass => Some(Decision::Allow),
            Self::DontAsk => Some(Decision::Deny {
                reason: DenyReason::ModeDeny {
                    mode: PermissionMode::DontAsk,
                },
            }),
            Self::AcceptEdits => {
                if call.name == "Edit" {
                    Some(Decision::Allow)
                } else {
                    None
                }
            }
        }
    }
}

/// Aggregate policy consumed by the five-layer cascade.
///
/// Field ordering mirrors the cascade order (`deny > hook > allow > mode >
/// ask`). The `hook` layer is evaluated against hook outcomes supplied by the
/// caller, not rules stored here.
#[derive(Debug, Clone, Default)]
pub struct Policy {
    pub(crate) deny: Vec<Rule>,
    pub(crate) allow: Vec<Rule>,
    pub(crate) ask: Vec<Rule>,
    pub(crate) mode: Mode,
}

impl Policy {
    /// Compile `raw_deny` / `raw_allow` / `raw_ask` as [`Rule::ToolName`]
    /// globs. Any parse failure aborts with [`HeliosError::PolicyDenied`] —
    /// invalid policy configuration is fail-fast at load time, not at first
    /// dispatch.
    ///
    /// # Errors
    ///
    /// Returns [`HeliosError::PolicyDenied`] if any string in `raw_deny`,
    /// `raw_allow`, or `raw_ask` fails to compile as a `glob::Pattern`.
    pub fn from_config(
        raw_deny: Vec<String>,
        raw_allow: Vec<String>,
        raw_ask: Vec<String>,
        mode: Mode,
    ) -> HeliosResult<Self> {
        fn compile(raw: Vec<String>) -> HeliosResult<Vec<Rule>> {
            raw.into_iter()
                .map(|s| CompiledGlob::parse(&s).map(Rule::ToolName))
                .collect()
        }
        Ok(Self {
            deny: compile(raw_deny)?,
            allow: compile(raw_allow)?,
            ask: compile(raw_ask)?,
            mode,
        })
    }

    /// Construct directly from pre-built rule lists (used by tests and by the
    /// CLI config loader once richer rule shapes are needed).
    #[must_use]
    pub fn new(deny: Vec<Rule>, allow: Vec<Rule>, ask: Vec<Rule>, mode: Mode) -> Self {
        Self {
            deny,
            allow,
            ask,
            mode,
        }
    }
}

#[async_trait]
impl helios_core::traits::Policy for Policy {
    async fn evaluate(
        &self,
        call: &ToolCall,
        _session_snapshot: &SessionSnapshot,
        hook_outcomes: &[HookOutcome],
    ) -> HeliosResult<Decision> {
        Ok(cascade::resolve(self, call, hook_outcomes))
    }
}

#[cfg(test)]
mod tests {
    use super::{CompiledGlob, Policy, Rule, cascade};
    // B1: Mode via canonical crate path — never `super::Mode`.
    use crate::context::Mode;
    use helios_core::hook::{HookDecision, HookOutcome};
    use helios_core::id::ToolCallId;
    use helios_core::permission::{Decision, DenyReason, PermissionMode};
    use helios_core::tool::ToolCall;

    fn call(name: &str) -> ToolCall {
        ToolCall {
            id: ToolCallId::new(),
            name: name.into(),
            input: serde_json::json!({}),
        }
    }

    fn call_with_input(name: &str, input: serde_json::Value) -> ToolCall {
        ToolCall {
            id: ToolCallId::new(),
            name: name.into(),
            input,
        }
    }

    fn terminal_block(reason: &str) -> HookOutcome {
        HookOutcome {
            decision: Some(HookDecision::Block),
            reason: Some(reason.into()),
            ..Default::default()
        }
    }

    // --- D-15 cascade order ------------------------------------------------

    #[test]
    fn test_cascade_order() {
        // deny Bash(*); allow Bash(ls) — deny wins because layer 1 > layer 3.
        let policy = Policy::from_config(
            vec!["Bash".into()],
            vec!["Read".into()],
            vec!["Write".into()],
            Mode::Default,
        )
        .expect("compile");

        // Bash → deny (layer 1)
        assert!(matches!(
            cascade::resolve(&policy, &call("Bash"), &[]),
            Decision::Deny {
                reason: DenyReason::PolicyDeny { .. }
            }
        ));

        // Read → allow (layer 3)
        assert!(matches!(
            cascade::resolve(&policy, &call("Read"), &[]),
            Decision::Allow
        ));

        // Write → ask (layer 5; mode=Default has no opinion)
        assert!(matches!(
            cascade::resolve(&policy, &call("Write"), &[]),
            Decision::Ask
        ));
    }

    // --- D-17 modes (all five) --------------------------------------------

    #[test]
    fn test_modes() {
        let empty = Policy::default();

        // Default — read-only + write both fall through to default-allow
        // (no ask rule, no mode opinion).
        let p_default = Policy {
            mode: Mode::Default,
            ..empty.clone()
        };
        assert!(matches!(
            cascade::resolve(&p_default, &call("Read"), &[]),
            Decision::Allow
        ));
        assert!(matches!(
            cascade::resolve(&p_default, &call("Write"), &[]),
            Decision::Allow
        ));

        // Plan — read-only allowed, write denied (ModeDeny { Plan }).
        let p_plan = Policy {
            mode: Mode::Plan,
            ..empty.clone()
        };
        assert!(matches!(
            cascade::resolve(&p_plan, &call("Read"), &[]),
            Decision::Allow // falls through — Plan has no opinion on read-only
        ));
        match cascade::resolve(&p_plan, &call("Write"), &[]) {
            Decision::Deny {
                reason: DenyReason::ModeDeny { mode },
            } => assert_eq!(mode, PermissionMode::Plan),
            other => panic!("Plan mode must deny Write: {other:?}"),
        }

        // Bypass — allow everything (even tools that would otherwise ask).
        let p_bypass = Policy {
            mode: Mode::Bypass,
            ..empty.clone()
        };
        assert!(matches!(
            cascade::resolve(&p_bypass, &call("Bash"), &[]),
            Decision::Allow
        ));

        // DontAsk — deny unconditionally (caller must allow-list).
        let p_dontask = Policy {
            mode: Mode::DontAsk,
            ..empty.clone()
        };
        match cascade::resolve(&p_dontask, &call("Write"), &[]) {
            Decision::Deny {
                reason: DenyReason::ModeDeny { mode },
            } => assert_eq!(mode, PermissionMode::DontAsk),
            other => panic!("DontAsk must deny: {other:?}"),
        }
        // Allow-list overrides DontAsk (layer 3 runs before layer 4).
        let p_dontask_allow = Policy::from_config(
            vec![],
            vec!["Read".into()],
            vec![],
            Mode::DontAsk,
        )
        .expect("compile");
        assert!(matches!(
            cascade::resolve(&p_dontask_allow, &call("Read"), &[]),
            Decision::Allow
        ));

        // AcceptEdits — Edit auto-allowed, other tools fall through.
        let p_accept = Policy {
            mode: Mode::AcceptEdits,
            ..empty
        };
        assert!(matches!(
            cascade::resolve(&p_accept, &call("Edit"), &[]),
            Decision::Allow
        ));
        assert!(matches!(
            cascade::resolve(&p_accept, &call("Write"), &[]),
            Decision::Allow // falls through to default-allow
        ));
    }

    // --- Cascade precedence pairwise tests --------------------------------

    #[test]
    fn test_deny_beats_allow() {
        let policy = Policy::from_config(
            vec!["Bash".into()],
            vec!["Bash".into()],
            vec![],
            Mode::Default,
        )
        .expect("compile");
        assert!(matches!(
            cascade::resolve(&policy, &call("Bash"), &[]),
            Decision::Deny { .. }
        ));
    }

    #[test]
    fn test_hook_terminal_beats_allow() {
        let policy = Policy::from_config(
            vec![],
            vec!["Bash".into()],
            vec![],
            Mode::Default,
        )
        .expect("compile");
        let outcomes = [terminal_block("hook block")];
        match cascade::resolve(&policy, &call("Bash"), &outcomes) {
            Decision::Deny {
                reason: DenyReason::HookBlock { reason },
            } => assert_eq!(reason, "hook block"),
            other => panic!("hook block must deny: {other:?}"),
        }
    }

    #[test]
    fn test_allow_beats_mode() {
        // Plan mode would deny Write, but an explicit allow rule wins (layer 3).
        let policy = Policy::from_config(
            vec![],
            vec!["Write".into()],
            vec![],
            Mode::Plan,
        )
        .expect("compile");
        assert!(matches!(
            cascade::resolve(&policy, &call("Write"), &[]),
            Decision::Allow
        ));
    }

    #[test]
    fn test_mode_plan_denies_write() {
        let policy = Policy::from_config(vec![], vec![], vec![], Mode::Plan).expect("compile");
        match cascade::resolve(&policy, &call("Write"), &[]) {
            Decision::Deny {
                reason: DenyReason::ModeDeny { mode },
            } => assert_eq!(mode, PermissionMode::Plan),
            other => panic!("Plan must deny Write: {other:?}"),
        }
    }

    #[test]
    fn test_ask_fallback() {
        let policy = Policy::from_config(
            vec![],
            vec![],
            vec!["Write".into()],
            Mode::Default,
        )
        .expect("compile");
        assert!(matches!(
            cascade::resolve(&policy, &call("Write"), &[]),
            Decision::Ask
        ));
    }

    #[test]
    fn test_default_allow() {
        // Empty policy + default mode + no hooks → fall through to Allow.
        let policy = Policy::default();
        assert!(matches!(
            cascade::resolve(&policy, &call("AnyTool"), &[]),
            Decision::Allow
        ));
    }

    #[test]
    fn test_glob_compile_fails_at_load() {
        let err = Policy::from_config(
            vec!["[bad".into()],
            vec![],
            vec![],
            Mode::Default,
        );
        assert!(err.is_err(), "invalid glob must fail at load time");
    }

    // --- Rule variants ----------------------------------------------------

    #[test]
    fn test_tool_name_with_arg_rule_matches() {
        let rule = Rule::ToolNameWithArg {
            name: "Bash".into(),
            arg_key: "command".into(),
            arg_pattern: CompiledGlob::parse("rm *").expect("compile glob"),
        };
        let policy = Policy::new(vec![rule], vec![], vec![], Mode::Default);
        let c = call_with_input("Bash", serde_json::json!({"command": "rm -rf /"}));
        assert!(matches!(
            cascade::resolve(&policy, &c, &[]),
            Decision::Deny { .. }
        ));
        // Arg mismatch → falls through to default-allow.
        let c2 = call_with_input("Bash", serde_json::json!({"command": "ls"}));
        assert!(matches!(
            cascade::resolve(&policy, &c2, &[]),
            Decision::Allow
        ));
    }

    #[test]
    fn test_file_path_prefix_rule_matches() {
        let rule = Rule::FilePathPrefix {
            tools: vec!["Write".into(), "Edit".into()],
            path_pattern: CompiledGlob::parse("/etc/*").expect("compile glob"),
        };
        let policy = Policy::new(vec![rule], vec![], vec![], Mode::Default);
        let c = call_with_input("Write", serde_json::json!({"path": "/etc/passwd"}));
        assert!(matches!(
            cascade::resolve(&policy, &c, &[]),
            Decision::Deny { .. }
        ));
        // Tool not in scoped list → rule does not apply.
        let c2 = call_with_input("Read", serde_json::json!({"path": "/etc/passwd"}));
        assert!(matches!(
            cascade::resolve(&policy, &c2, &[]),
            Decision::Allow
        ));
    }

    #[test]
    fn test_mode_default_no_opinion() {
        // Mode::resolve shape directly — Default must return None.
        let c = call("X");
        assert!(Mode::Default.resolve(&c, true).is_none());
        assert!(Mode::Default.resolve(&c, false).is_none());
    }
}
