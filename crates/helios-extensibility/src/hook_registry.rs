//! Hook registry — loads `hooks.json` in claude-code shape and provides
//! glob-based tool-name matching.
//!
//! # Matcher semantics
//!
//! The `matcher` field uses `<Namespace>:<glob>` notation:
//! - The segment before `:` is treated as a case-insensitive prefix matched
//!   against the tool name's leading characters (after lowercasing both sides).
//! - The segment after `:` is reserved for sub-specifier literal matching
//!   (currently: only `*` acts as "any sub-specifier" wildcard).
//! - A bare `*` after `:` means "any tool with that prefix".
//!
//! Examples:
//! - `"Bash:*"` matches `"bash"`, `"bash_run"`, `"bash_exec"`.
//! - `"Write:exact"` matches only the literal string `"Write:exact"`.

use std::collections::HashMap;
use std::path::Path;

use serde::Deserialize;

use crate::{ExtensibilityError, Result};

/// Re-export the canonical `HookEvent` from `helios-core`.
///
/// We do NOT re-define it — the 9-variant pinned enum lives in `helios-core`
/// and is authoritative (D-07).
pub use helios_core::hook::HookEvent;

/// The hook lifecycle trigger used as the top-level key in `hooks.json`.
///
/// This mirrors the `HookEvent` variants but uses the JSON key names as they
/// appear in claude-code's `hooks.json` format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
pub enum HookTrigger {
    /// Before a tool is dispatched.
    PreToolUse,
    /// After a tool succeeded.
    PostToolUse,
    /// After a tool failed.
    PostToolUseFailure,
    /// User submitted a prompt.
    UserPromptSubmit,
    /// Session initialized.
    SessionStart,
    /// Session stopping.
    Stop,
    /// Subagent being spawned.
    SubagentStart,
    /// Context about to be compacted.
    PreCompact,
    /// Permission request being evaluated.
    PermissionRequest,
}

/// A single hook action declaration.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct HookEntry {
    /// Hook kind — `"command"` in v1.
    #[serde(rename = "type")]
    pub kind: String,
    /// Shell command to execute when this hook fires.
    pub command: String,
}

/// One row in the `hooks.json` array for a given event.
///
/// Holds a tool-name matcher and the list of actions to run when the
/// matcher fires.
#[derive(Debug, Clone, Deserialize)]
pub struct HookConfig {
    /// Matcher string in `<Namespace>:<sub-specifier>` format.
    /// Use `*` as the sub-specifier to match any tool with that namespace
    /// prefix.
    pub matcher: String,
    /// Hook actions to execute when this config fires.
    pub hooks: Vec<HookEntry>,
}

impl HookConfig {
    /// Returns `true` if `tool_name` matches this config's matcher.
    ///
    /// # Matching rules
    ///
    /// The matcher is split on `:`:
    /// - Left side = namespace prefix (case-insensitive, stripped of `_`
    ///   characters for comparison).
    /// - Right side = sub-specifier.
    ///   - `*` → wildcard: any tool whose lowercased name *starts with* the
    ///     lowercased namespace prefix qualifies.
    ///   - Anything else → the full `tool_name` must equal the full matcher
    ///     string (case-insensitive).
    pub fn matches_tool(&self, tool_name: &str) -> bool {
        let (ns, sub) = match self.matcher.split_once(':') {
            Some((ns, sub)) => (ns, sub),
            // No colon → exact case-insensitive match against the full string.
            None => {
                return self.matcher.eq_ignore_ascii_case(tool_name);
            },
        };

        if sub == "*" {
            // Prefix match: tool_name lowercased must start with ns lowercased.
            tool_name.to_lowercase().starts_with(&ns.to_lowercase())
        } else {
            // Exact match against the full matcher string.
            self.matcher.eq_ignore_ascii_case(tool_name)
        }
    }
}

/// Loaded and indexed hook registry, keyed by [`HookTrigger`].
///
/// Deserialised directly from `hooks.json`.
pub struct HookRegistry {
    inner: HashMap<HookTrigger, Vec<HookConfig>>,
}

/// Raw deserialization shape for `hooks.json`.
#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "PascalCase")]
struct RawHooksJson {
    #[serde(default)]
    pre_tool_use: Vec<HookConfig>,
    #[serde(default)]
    post_tool_use: Vec<HookConfig>,
    #[serde(default)]
    post_tool_use_failure: Vec<HookConfig>,
    #[serde(default)]
    user_prompt_submit: Vec<HookConfig>,
    #[serde(default)]
    session_start: Vec<HookConfig>,
    #[serde(default)]
    stop: Vec<HookConfig>,
    #[serde(default)]
    subagent_start: Vec<HookConfig>,
    #[serde(default)]
    pre_compact: Vec<HookConfig>,
    #[serde(default)]
    permission_request: Vec<HookConfig>,
}

impl HookRegistry {
    /// Load and parse `hooks.json` at the given path.
    pub fn load(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let raw = std::fs::read_to_string(path).map_err(|source| ExtensibilityError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        let parsed: RawHooksJson =
            serde_json::from_str(&raw).map_err(|e| ExtensibilityError::HookConfigParse {
                path: path.to_path_buf(),
                reason: e.to_string(),
            })?;

        let mut inner: HashMap<HookTrigger, Vec<HookConfig>> = HashMap::new();
        inner.insert(HookTrigger::PreToolUse, parsed.pre_tool_use);
        inner.insert(HookTrigger::PostToolUse, parsed.post_tool_use);
        inner.insert(
            HookTrigger::PostToolUseFailure,
            parsed.post_tool_use_failure,
        );
        inner.insert(HookTrigger::UserPromptSubmit, parsed.user_prompt_submit);
        inner.insert(HookTrigger::SessionStart, parsed.session_start);
        inner.insert(HookTrigger::Stop, parsed.stop);
        inner.insert(HookTrigger::SubagentStart, parsed.subagent_start);
        inner.insert(HookTrigger::PreCompact, parsed.pre_compact);
        inner.insert(HookTrigger::PermissionRequest, parsed.permission_request);

        Ok(Self { inner })
    }

    /// Return all hook configs registered for the given trigger.
    pub fn hooks_for(&self, trigger: HookTrigger) -> &[HookConfig] {
        self.inner.get(&trigger).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Find all matching hook entries for a tool invocation.
    ///
    /// Iterates every `PreToolUse` (or the given trigger) config and returns
    /// the union of entries whose matcher fires for `tool_name`.
    pub fn matching_hooks(&self, trigger: HookTrigger, tool_name: &str) -> Vec<&HookEntry> {
        self.hooks_for(trigger)
            .iter()
            .filter(|cfg| cfg.matches_tool(tool_name))
            .flat_map(|cfg| cfg.hooks.iter())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_matcher_wildcard_matches_prefix() {
        let cfg = HookConfig {
            matcher: "Bash:*".to_string(),
            hooks: vec![],
        };
        assert!(cfg.matches_tool("bash_exec"));
        assert!(cfg.matches_tool("BASH_RUN"));
        assert!(!cfg.matches_tool("write_file"));
    }

    #[test]
    fn test_matcher_no_colon_exact() {
        let cfg = HookConfig {
            matcher: "Bash".to_string(),
            hooks: vec![],
        };
        assert!(cfg.matches_tool("Bash"));
        assert!(cfg.matches_tool("bash"));
        assert!(!cfg.matches_tool("bash_run"));
    }

    #[test]
    fn test_registry_empty_hooks_json() {
        let dir = TempDir::new().unwrap();
        let p = dir.path().join("hooks.json");
        std::fs::write(&p, "{}").unwrap();
        let registry = HookRegistry::load(&p).unwrap();
        assert!(registry.hooks_for(HookTrigger::PreToolUse).is_empty());
    }
}
