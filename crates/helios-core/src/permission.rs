//! Permission mode / decision / rule types.
//!
//! Shapes verified against
//! `claude-code/utils/permissions/PermissionMode.ts:42-91` so Helios's
//! permission cascade can ingest identical policy JSON.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Top-level permission mode. Default is strict `Default` (equivalent to
/// claude-code's `default`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum PermissionMode {
    /// Deny writes / exec unless explicitly approved.
    #[default]
    Default,
    /// Claude-code "plan mode" — read-only, produce a plan, do not mutate.
    Plan,
    /// Auto-approve file edits, continue to prompt for shell exec.
    AcceptEdits,
    /// Bypass the cascade entirely. Dangerous — only valid in eval / test.
    BypassPermissions,
    /// Suppress interactive prompts (used by non-TTY runners).
    DontAsk,
}

/// Policy decision emitted by the 5-layer cascade (deny > hook > allow > mode
/// > ask).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Decision {
    /// Tool call allowed as-is.
    Allow,
    /// Tool call allowed, but the input was rewritten by a hook.
    AllowWithUpdatedInput {
        /// Rewritten tool input (replaces the original).
        updated_input: serde_json::Value,
    },
    /// Tool call denied.
    Deny {
        /// Structured reason for the denial.
        reason: DenyReason,
    },
    /// Ask the user for an interactive decision.
    Ask,
}

/// Structured denial reason.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DenyReason {
    /// Policy rule matched and denied.
    PolicyDeny {
        /// Matched rule identifier (usually the rule's glob or name).
        rule: String,
    },
    /// Hook decision set `decision: block`.
    HookBlock {
        /// Hook-supplied reason string.
        reason: String,
    },
    /// Current permission mode rejected this call class.
    ModeDeny {
        /// Mode that produced the denial.
        mode: PermissionMode,
    },
    /// User explicitly denied the call in an interactive prompt.
    UserDeny,
}

/// Individual rule inside an allow / deny / ask list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Rule {
    /// Glob match on the tool name, e.g. `Rule::ToolName { glob: "Bash".into() }`.
    ToolName {
        /// Glob pattern (supports `*` and `?`).
        glob: String,
    },
    /// Pattern match on a specific argument key of a named tool.
    ToolNameWithArg {
        /// Tool name to match.
        name: String,
        /// Argument key inside the tool input.
        arg_key: String,
        /// Glob / regex pattern (implementation defined).
        arg_pattern: String,
    },
    /// File-path rule scoped to the listed tools.
    FilePathPrefix {
        /// Tools this rule applies to.
        tools: Vec<String>,
        /// Path-glob pattern matched against the tool's file argument.
        path_pattern: String,
    },
}

/// Aggregate permission policy. Mirrors the claude-code settings.json shape.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct RuleSet {
    /// Rules that unconditionally allow.
    pub allow: Vec<Rule>,
    /// Rules that unconditionally deny (checked first).
    pub deny: Vec<Rule>,
    /// Rules that trigger an interactive prompt.
    pub ask: Vec<Rule>,
    /// Starting permission mode when no rule matches.
    pub default_mode: PermissionMode,
    /// Additional directories added to the filesystem-scope allowlist.
    pub additional_directories: Vec<PathBuf>,
}

#[cfg(test)]
mod tests {
    use super::{Decision, DenyReason, PermissionMode, Rule, RuleSet};

    #[test]
    fn test_permission_mode_default_is_default() {
        assert_eq!(PermissionMode::default(), PermissionMode::Default);
    }

    #[test]
    fn test_permission_mode_serde_camel_case() {
        assert_eq!(
            serde_json::to_string(&PermissionMode::BypassPermissions).unwrap(),
            "\"bypassPermissions\""
        );
        assert_eq!(
            serde_json::to_string(&PermissionMode::AcceptEdits).unwrap(),
            "\"acceptEdits\""
        );
        assert_eq!(
            serde_json::to_string(&PermissionMode::DontAsk).unwrap(),
            "\"dontAsk\""
        );
    }

    #[test]
    fn test_decision_deny_tagged_kind() {
        let d = Decision::Deny {
            reason: DenyReason::PolicyDeny {
                rule: "Bash".into(),
            },
        };
        let j = serde_json::to_string(&d).expect("serialize Decision");
        assert!(
            j.contains("\"kind\":\"deny\""),
            "Decision must be kind-tagged: {j}"
        );
    }

    #[test]
    fn test_rule_tool_name_glob_roundtrip() {
        let r = Rule::ToolName {
            glob: "Bash".into(),
        };
        let j = serde_json::to_string(&r).expect("serialize Rule");
        let back: Rule = serde_json::from_str(&j).expect("deserialize Rule");
        assert_eq!(r, back);
    }

    #[test]
    fn test_rule_set_default_is_empty() {
        let rs = RuleSet::default();
        assert!(rs.allow.is_empty());
        assert!(rs.deny.is_empty());
        assert!(rs.ask.is_empty());
        assert!(rs.additional_directories.is_empty());
        assert_eq!(rs.default_mode, PermissionMode::Default);
    }
}
