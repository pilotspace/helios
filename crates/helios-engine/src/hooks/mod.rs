//! Command-type hook engine — ENG-07 (plan 05-04).
//!
//! Spawns a child process per matched `HookMatcher`, writes the JSON
//! [`HookEnvelope`] (from `helios-core`) to stdin, parses the last non-blank
//! stdout line as [`HookOutcome`], and feeds the resulting `Vec<HookOutcome>`
//! back to `dispatch_one` (plan 05-02).
//!
//! # Option A (05-04 wire-shape deviation)
//!
//! `HookEnvelope` and `HookOutcome` are consumed verbatim from
//! [`helios_core::hook`] — the canonical `snake_case` wire shape. The original
//! `D-14` "`bit-for-bit` claude-code camelCase" wording is relaxed to
//! "shape-compatible, serialized in core's `snake_case`" per CONTEXT `<domain>`
//! line 37 ("Not a Claude Code clone"). Drop-in interop is deferred to
//! `v0.2.0`.
//!
//! # Exit-code semantics (D-13)
//!
//! | Situation                                | Outcome vector |
//! | ---------------------------------------- | -------------- |
//! | exit 0 + valid JSON                      | `vec![parsed]` |
//! | exit 0 + malformed JSON                  | `vec![]`       |
//! | exit 2 on `PreToolUse`                   | `vec![veto]` (terminal, `continue_=Some(false)`) |
//! | exit non-zero (not 2) on `PreToolUse`    | `vec![]`       |
//! | exit non-zero on any other event         | `vec![]`       |
//! | timeout exceeded                          | `vec![]`       |
//! | cancel token fired                        | `vec![]` (child killed via `kill_on_drop`) |
//! | spawn / stdin / wait error                | `vec![]`       |
//!
//! Empty vectors are non-blocking skips: the dispatcher proceeds as if the
//! hook never ran. Only a terminal `HookOutcome` halts the cascade.

use std::time::Duration;

use async_trait::async_trait;
use helios_extensibility::hook_registry::{HookEvent as RegistryHookEvent, HookRegistry};
use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt as _;
use tokio::process::Command;
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

use helios_core::error::HeliosResult;
use helios_core::hook::{HookEnvelope, HookEvent, HookOutcome};
use helios_core::traits::HookEngine;

// --- CommandHookConfig ----------------------------------------------------

/// Command-type hook handler configuration. One config per matcher.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandHookConfig {
    /// Executable path (resolved via the child's `PATH`).
    pub program: String,
    /// Arguments passed verbatim — no shell interpolation.
    pub args: Vec<String>,
    /// Extra environment variables layered on top of the parent env.
    pub env: Vec<(String, String)>,
    /// Wall-clock budget. `None` uses [`CommandHookConfig::DEFAULT_TIMEOUT`].
    pub timeout: Option<Duration>,
}

impl CommandHookConfig {
    /// Default wall-clock budget per handler (10 minutes).
    pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(600);
    /// Tight budget for `SessionEnd` hooks — the runtime teardown path.
    pub const SESSION_END_TIMEOUT: Duration = Duration::from_millis(1500);
}

// --- HookMatcher ----------------------------------------------------------

/// Glob-based matcher tying a `HookEvent` + optional tool-name glob to one
/// [`CommandHookConfig`] handler.
#[derive(Debug, Clone)]
pub struct HookMatcher {
    /// Event discriminator (`PreToolUse`, `PostToolUse`, …).
    pub event: HookEvent,
    /// Tool-name glob. `None` (or empty string) is a catch-all.
    pub matcher: Option<String>,
    /// Command handler to spawn when the matcher fires.
    pub handler: CommandHookConfig,
    /// Priority — higher values run first. Matchers with equal priority run
    /// in declaration order.
    pub priority: i32,
}

impl HookMatcher {
    /// True if this matcher should run for `event` + `candidate_tool`.
    #[must_use]
    pub fn matches(&self, event: HookEvent, candidate: Option<&str>) -> bool {
        if event != self.event {
            return false;
        }
        match (self.matcher.as_deref(), candidate) {
            (None | Some(""), _) => true,
            (Some(glob_str), Some(c)) => match glob::Pattern::new(glob_str) {
                Ok(p) => p.matches(c),
                Err(e) => {
                    tracing::warn!(pattern = %glob_str, error = %e, "invalid hook matcher glob");
                    false
                },
            },
            (Some(_), None) => false,
        }
    }
}

// --- CommandHookEngine ----------------------------------------------------

/// Hook engine backed by [`tokio::process::Command`] child processes.
///
/// One instance holds a `Vec<HookMatcher>`. [`HookEngine::fire`] filters by
/// event + tool name, runs each handler in priority order, and short-circuits
/// as soon as one outcome returns [`HookOutcome::is_terminal`] `== true`.
pub struct CommandHookEngine {
    matchers: Vec<HookMatcher>,
}

impl CommandHookEngine {
    /// Construct an engine from a prebuilt matcher vector.
    #[must_use]
    pub fn new(matchers: Vec<HookMatcher>) -> Self {
        Self { matchers }
    }

    /// Build a `CommandHookEngine` from an extensibility [`HookRegistry`].
    ///
    /// Converts every `HookConfig + HookEntry` pair in the registry into a
    /// [`HookMatcher`] with a [`CommandHookConfig`] that runs the entry's
    /// `command` string via `sh -c`. Priority is declaration order (0-indexed,
    /// first entry = highest priority as a positive integer offset).
    ///
    /// Only the nine canonical [`HookEvent`] variants are mapped; unrecognised
    /// variants in the raw JSON are silently skipped by `HookRegistry::load`.
    #[must_use]
    pub fn from_registry(registry: &HookRegistry) -> Self {
        // The nine canonical events that the registry can carry.
        const EVENTS: &[(RegistryHookEvent, HookEvent)] = &[
            (RegistryHookEvent::PreToolUse, HookEvent::PreToolUse),
            (RegistryHookEvent::PostToolUse, HookEvent::PostToolUse),
            (
                RegistryHookEvent::PostToolUseFailure,
                HookEvent::PostToolUseFailure,
            ),
            (
                RegistryHookEvent::UserPromptSubmit,
                HookEvent::UserPromptSubmit,
            ),
            (RegistryHookEvent::SessionStart, HookEvent::SessionStart),
            (RegistryHookEvent::Stop, HookEvent::Stop),
            (RegistryHookEvent::SubagentStart, HookEvent::SubagentStart),
            (RegistryHookEvent::PreCompact, HookEvent::PreCompact),
            (
                RegistryHookEvent::PermissionRequest,
                HookEvent::PermissionRequest,
            ),
        ];

        let mut matchers = Vec::new();
        for (reg_event, core_event) in EVENTS {
            let configs = registry.hooks_for(*reg_event);
            // Declaration order → descending priority (first = highest).
            let total = configs.len();
            for (cfg_idx, cfg) in configs.iter().enumerate() {
                let matcher_str = cfg.matcher.clone();
                let priority = i32::try_from(total - cfg_idx).unwrap_or(i32::MAX);
                for entry in &cfg.hooks {
                    if entry.kind != "command" {
                        // v1 only supports command handlers; skip others.
                        tracing::debug!(
                            kind = %entry.kind,
                            "skipping non-command hook handler (deferred to v0.2.0)"
                        );
                        continue;
                    }
                    matchers.push(HookMatcher {
                        event: *core_event,
                        // Convert registry "Namespace:*" glob into the engine's
                        // Option<String> — None means catch-all, Some means filter.
                        matcher: entry_to_glob_pattern(&matcher_str),
                        handler: CommandHookConfig {
                            // Registry stores shell command strings; wrap in sh -c.
                            program: "sh".to_owned(),
                            args: vec!["-c".to_owned(), entry.command.clone()],
                            env: vec![],
                            timeout: None,
                        },
                        priority,
                    });
                }
            }
        }
        Self { matchers }
    }

    /// Variant of [`HookEngine::fire`] threading an explicit cancellation
    /// token through to the child processes. Used by the cancel-path tests;
    /// the trait surface (`fire`) constructs a fresh non-cancelled token.
    ///
    /// # Errors
    ///
    /// Currently infallible — child-process errors degrade to non-blocking
    /// skips (empty vector) to avoid breaking the outer loop on hook misconfig.
    pub async fn fire_with_cancel(
        &self,
        event: HookEvent,
        envelope: HookEnvelope,
        cancel: CancellationToken,
    ) -> HeliosResult<Vec<HookOutcome>> {
        let candidate_tool = extract_tool_name(&envelope);
        let mut matched: Vec<&HookMatcher> = self
            .matchers
            .iter()
            .filter(|m| m.matches(event, candidate_tool.as_deref()))
            .collect();
        matched.sort_by_key(|m| -m.priority);

        let is_pre_tool_use = event == HookEvent::PreToolUse;
        let mut outcomes = Vec::with_capacity(matched.len());
        for m in matched {
            let outcome =
                run_command_hook(&m.handler, &envelope, cancel.clone(), is_pre_tool_use).await;
            if let Some(o) = outcome {
                let terminal = o.is_terminal();
                outcomes.push(o);
                if terminal {
                    break;
                }
            }
            // None => non-blocking skip (malformed / timeout / exit != 0 / cancel).
        }
        Ok(outcomes)
    }
}

/// Convert a registry matcher string (`"Bash:*"`, `"*"`, `"Write:exact"`) into
/// the glob pattern expected by [`HookMatcher`].
///
/// - `"*"` bare wildcard → `None` (catch-all).
/// - `"Namespace:*"` → `Some("Namespace*")` so glob matches any tool starting
///   with the namespace prefix.
/// - `"Namespace:sub"` → `Some("Namespace:sub")` literal match.
fn entry_to_glob_pattern(matcher: &str) -> Option<String> {
    if matcher == "*" {
        return None;
    }
    match matcher.split_once(':') {
        Some((ns, "*")) => Some(format!("{ns}*")),
        _ => Some(matcher.to_owned()),
    }
}

#[async_trait]
impl HookEngine for CommandHookEngine {
    async fn fire(
        &self,
        event: HookEvent,
        envelope: HookEnvelope,
    ) -> HeliosResult<Vec<HookOutcome>> {
        self.fire_with_cancel(event, envelope, CancellationToken::new())
            .await
    }
}

/// Extract the tool name from the envelope payload (if the variant carries
/// one) — used to evaluate `HookMatcher::matches`.
fn extract_tool_name(envelope: &HookEnvelope) -> Option<String> {
    use helios_core::hook::HookPayload;
    match &envelope.payload {
        HookPayload::PreToolUse { tool_name, .. }
        | HookPayload::PostToolUse { tool_name, .. }
        | HookPayload::PostToolUseFailure { tool_name, .. }
        | HookPayload::PermissionRequest { tool_name, .. } => Some(tool_name.clone()),
        _ => None,
    }
}

/// Spawn a single handler, write envelope to stdin, parse the last stdout
/// line as [`HookOutcome`].
///
/// Returns `Some(outcome)` when the handler produced a semantically meaningful
/// result (parsed JSON OR exit-2-on-PreToolUse synthetic veto). `None` is a
/// non-blocking skip — caller drops it from the outcome vector.
async fn run_command_hook(
    cfg: &CommandHookConfig,
    envelope: &HookEnvelope,
    cancel: CancellationToken,
    is_pre_tool_use: bool,
) -> Option<HookOutcome> {
    // Short-circuit if caller is already cancelled.
    if cancel.is_cancelled() {
        return None;
    }

    let json = match serde_json::to_vec(envelope) {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!(error = %e, "hook envelope serialize failed");
            return None;
        },
    };

    let mut cmd = Command::new(&cfg.program);
    cmd.args(&cfg.args)
        .envs(cfg.env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            tracing::warn!(program = %cfg.program, error = %e, "hook spawn failed");
            return None;
        },
    };

    if let Some(mut stdin) = child.stdin.take() {
        if let Err(e) = stdin.write_all(&json).await {
            tracing::debug!(error = %e, "hook stdin write failed (child may have closed early)");
        }
        if let Err(e) = stdin.shutdown().await {
            tracing::debug!(error = %e, "hook stdin shutdown failed");
        }
    }

    let wait_budget = cfg.timeout.unwrap_or(CommandHookConfig::DEFAULT_TIMEOUT);
    // Drive `wait_with_output` on a spawned task so we can `abort()` on
    // cancel without running into the "wait_with_output moves child" /
    // "kill borrows child" conflict. The spawned task owns the child; when
    // its JoinHandle is aborted the child is dropped and `kill_on_drop`
    // fires immediately.
    let mut wait_task = tokio::spawn(async move { child.wait_with_output().await });
    let output = tokio::select! {
        biased;
        () = cancel.cancelled() => {
            wait_task.abort();
            return None;
        }
        r = timeout(wait_budget, &mut wait_task) => match r {
            Err(_) => {
                tracing::warn!(program = %cfg.program, "hook timed out");
                wait_task.abort();
                return None;
            }
            Ok(Err(join_err)) => {
                tracing::warn!(error = %join_err, "hook wait task panicked");
                return None;
            }
            Ok(Ok(Err(e))) => {
                tracing::warn!(error = %e, "hook wait failed");
                return None;
            }
            Ok(Ok(Ok(out))) => out,
        },
    };

    if !output.stderr.is_empty() {
        tracing::debug!(stderr = %String::from_utf8_lossy(&output.stderr), "hook stderr");
    }

    let exit_code = output.status.code();

    // Exit-code semantics (D-13):
    // - 0: parse stdout as HookOutcome; malformed → skip.
    // - 2 on PreToolUse: synthetic blocking veto (regardless of stdout).
    // - other non-zero: skip (non-blocking).
    if !output.status.success() {
        if is_pre_tool_use && exit_code == Some(2) {
            let reason = {
                let s = String::from_utf8_lossy(&output.stderr);
                let trimmed = s.trim();
                if trimmed.is_empty() {
                    "hook vetoed (exit 2)".to_owned()
                } else {
                    format!("hook vetoed (exit 2): {trimmed}")
                }
            };
            return Some(HookOutcome {
                continue_: Some(false),
                reason: Some(reason),
                ..Default::default()
            });
        }
        tracing::warn!(
            program = %cfg.program,
            code = ?exit_code,
            "hook exited non-zero — skipping outcome",
        );
        return None;
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let last_json: &str = stdout
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or_default();

    match serde_json::from_str::<HookOutcome>(last_json) {
        Ok(outcome) => Some(outcome),
        Err(e) => {
            tracing::warn!(error = %e, line = %last_json, "malformed hook JSON — skipping");
            None
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use helios_core::hook::{HookPayload, HookSpecificOutcome};
    use helios_core::id::{SessionId, ToolCallId};

    fn env_pre() -> HookEnvelope {
        HookEnvelope {
            session_id: SessionId::new(),
            transcript_path: std::path::PathBuf::from("/tmp/t"),
            cwd: std::path::PathBuf::from("/tmp"),
            permission_mode: None,
            agent_id: None,
            agent_type: None,
            event: HookEvent::PreToolUse,
            payload: HookPayload::PreToolUse {
                tool_name: "Bash".to_owned(),
                tool_input: serde_json::json!({}),
                tool_use_id: ToolCallId::new(),
            },
        }
    }

    #[test]
    fn matcher_catchall_matches_anything() {
        let m = HookMatcher {
            event: HookEvent::PreToolUse,
            matcher: None,
            handler: CommandHookConfig {
                program: "/bin/true".into(),
                args: vec![],
                env: vec![],
                timeout: None,
            },
            priority: 0,
        };
        assert!(m.matches(HookEvent::PreToolUse, Some("X")));
        assert!(m.matches(HookEvent::PreToolUse, None));
        assert!(!m.matches(HookEvent::PostToolUse, Some("X")));
    }

    #[test]
    fn matcher_glob_star() {
        let m = HookMatcher {
            event: HookEvent::PreToolUse,
            matcher: Some("Ba*".into()),
            handler: CommandHookConfig {
                program: "/bin/true".into(),
                args: vec![],
                env: vec![],
                timeout: None,
            },
            priority: 0,
        };
        assert!(m.matches(HookEvent::PreToolUse, Some("Bash")));
        assert!(!m.matches(HookEvent::PreToolUse, Some("Read")));
    }

    #[test]
    fn hook_outcome_wire_shape_struct() {
        // Ensures the canonical struct we consume has the expected fields.
        let o = HookOutcome {
            hook_specific: Some(HookSpecificOutcome::PreToolUse {
                permission_decision: None,
                updated_input: Some(serde_json::json!({"cmd": "ls -la"})),
                additional_context: None,
            }),
            ..Default::default()
        };
        let s = serde_json::to_string(&o).expect("serialize");
        assert!(s.contains("\"updated_input\""));
        assert!(s.contains("\"hookEventName\":\"PreToolUse\""));
    }

    #[tokio::test]
    async fn empty_matchers_returns_empty() {
        let engine = CommandHookEngine::new(vec![]);
        let out = engine
            .fire(HookEvent::PreToolUse, env_pre())
            .await
            .expect("fire");
        assert!(out.is_empty());
    }
}
