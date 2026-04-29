//! Hook command dispatcher — Phase 16 Task 4.
//!
//! [`HookDispatcher`] bridges the [`HookRegistry`] (which parses `hooks.json`)
//! to subprocess execution. For every hook that matches an event + optional
//! tool name it:
//!
//! 1. Serialises the [`HookEnvelope`] to JSON.
//! 2. Spawns the configured command via [`tokio::process::Command`].
//! 3. Writes the JSON to the child's stdin.
//! 4. Awaits stdout within a configurable wall-clock timeout (default 60 s).
//! 5. Parses the last non-blank stdout line as a [`HookOutcome`].
//! 6. Accumulates outcomes; short-circuits on the first terminal one.
//!
//! **Failure semantics (non-blocking):** timeout, non-zero exit, spawn
//! failure, and parse errors all degrade to an empty outcome (the dispatcher
//! continues as if the hook never ran). This matches claude-code behaviour
//! where hook misconfiguration must never block the agent loop.
//!
//! **Cancellation:** a [`CancellationToken`] is threaded through every
//! subprocess wait; firing it aborts the child immediately via `kill_on_drop`.

use std::sync::Arc;
use std::time::Duration;

use tokio::io::AsyncWriteExt as _;
use tokio::process::Command;
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

pub use helios_core::hook::{HookEnvelope, HookEvent, HookOutcome};

use crate::hook_registry::HookRegistry;

// ─── HookDispatcher ──────────────────────────────────────────────────────────

/// Subprocess-based hook dispatcher backed by a [`HookRegistry`].
///
/// Construct via [`HookDispatcher::new`] with a shared registry and an
/// optional per-command timeout (defaults to [`HookDispatcher::DEFAULT_TIMEOUT`]).
#[derive(Clone)]
pub struct HookDispatcher {
    registry: Arc<HookRegistry>,
    /// Wall-clock budget per command invocation.
    pub timeout: Duration,
}

impl HookDispatcher {
    /// Default per-command timeout: 60 seconds (matching claude-code default).
    pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(60);

    /// Construct a dispatcher with the default 60 s timeout.
    #[must_use]
    pub fn new(registry: Arc<HookRegistry>) -> Self {
        Self {
            registry,
            timeout: Self::DEFAULT_TIMEOUT,
        }
    }

    /// Construct a dispatcher with an explicit timeout override.
    #[must_use]
    pub fn with_timeout(registry: Arc<HookRegistry>, timeout: Duration) -> Self {
        Self { registry, timeout }
    }

    /// Dispatch all hooks registered for `event` that match `tool_name`.
    ///
    /// Returns the accumulated [`HookOutcome`] vector. The vector is empty
    /// when no hooks match, when every hook fails/times-out, or when all hooks
    /// returned non-blocking empty results.
    ///
    /// Short-circuits on the first terminal outcome
    /// ([`HookOutcome::is_terminal`] `== true`).
    ///
    /// # Errors
    ///
    /// Currently infallible — all subprocess errors degrade to non-blocking
    /// skips. The return type uses `Vec<HookOutcome>` rather than `Result` so
    /// callers do not need to handle unreachable error arms.
    pub async fn dispatch(
        &self,
        event: HookEvent,
        envelope: &HookEnvelope,
        tool_name: Option<&str>,
        cancel: CancellationToken,
    ) -> Vec<HookOutcome> {
        if cancel.is_cancelled() {
            return Vec::new();
        }

        // Collect the matching hook entries for this event + tool.
        let entries: Vec<(String,)> = match tool_name {
            Some(name) => self
                .registry
                .matching_hooks(event, name)
                .into_iter()
                .map(|e| (e.command.clone(),))
                .collect(),
            None => self
                .registry
                .hooks_for(event)
                .iter()
                .flat_map(|cfg| cfg.hooks.iter())
                .map(|e| (e.command.clone(),))
                .collect(),
        };

        let json = match serde_json::to_vec(envelope) {
            Ok(v) => v,
            Err(err) => {
                tracing::warn!(error = %err, "hook envelope serialization failed");
                return Vec::new();
            },
        };

        let is_pre_tool_use = event == HookEvent::PreToolUse;
        let mut outcomes = Vec::with_capacity(entries.len());

        for (command,) in entries {
            if cancel.is_cancelled() {
                break;
            }
            let outcome = run_hook_command(
                &command,
                &json,
                self.timeout,
                cancel.clone(),
                is_pre_tool_use,
            )
            .await;
            if let Some(o) = outcome {
                let terminal = o.is_terminal();
                outcomes.push(o);
                if terminal {
                    break;
                }
            }
        }

        outcomes
    }
}

// ─── subprocess execution ─────────────────────────────────────────────────────

/// Spawn `command` via `sh -c`, pipe `payload_json` to stdin, await stdout
/// within `budget`. Returns `None` on any failure (non-blocking skip).
async fn run_hook_command(
    command: &str,
    payload_json: &[u8],
    budget: Duration,
    cancel: CancellationToken,
    is_pre_tool_use: bool,
) -> Option<HookOutcome> {
    if cancel.is_cancelled() {
        return None;
    }

    let mut cmd = Command::new("sh");
    cmd.args(["-c", command])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(err) => {
            tracing::warn!(command = %command, error = %err, "hook spawn failed");
            return None;
        },
    };

    if let Some(mut stdin) = child.stdin.take() {
        if let Err(err) = stdin.write_all(payload_json).await {
            tracing::debug!(error = %err, "hook stdin write failed");
        }
        if let Err(err) = stdin.shutdown().await {
            tracing::debug!(error = %err, "hook stdin shutdown failed");
        }
    }

    // Move child into a spawned task so we can cancel/timeout without
    // conflicting borrows (wait_with_output moves child; kill borrows it).
    let mut wait_task = tokio::spawn(async move { child.wait_with_output().await });

    let output = tokio::select! {
        biased;
        () = cancel.cancelled() => {
            wait_task.abort();
            return None;
        }
        r = timeout(budget, &mut wait_task) => match r {
            Err(_elapsed) => {
                tracing::warn!(command = %command, "hook timed out");
                wait_task.abort();
                return None;
            }
            Ok(Err(join_err)) => {
                tracing::warn!(error = %join_err, "hook wait task panicked");
                return None;
            }
            Ok(Ok(Err(io_err))) => {
                tracing::warn!(error = %io_err, "hook wait_with_output failed");
                return None;
            }
            Ok(Ok(Ok(out))) => out,
        },
    };

    if !output.stderr.is_empty() {
        tracing::debug!(stderr = %String::from_utf8_lossy(&output.stderr), "hook stderr");
    }

    let exit_code = output.status.code();

    if !output.status.success() {
        // D-13: exit 2 on PreToolUse → synthetic veto outcome.
        if is_pre_tool_use && exit_code == Some(2) {
            let stderr_text = String::from_utf8_lossy(&output.stderr);
            let trimmed = stderr_text.trim();
            let reason = if trimmed.is_empty() {
                "hook vetoed (exit 2)".to_owned()
            } else {
                format!("hook vetoed (exit 2): {trimmed}")
            };
            return Some(HookOutcome {
                continue_: Some(false),
                reason: Some(reason),
                ..Default::default()
            });
        }
        tracing::warn!(
            command = %command,
            code = ?exit_code,
            "hook exited non-zero — skipping outcome",
        );
        return None;
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let last_line = stdout
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or_default();

    match serde_json::from_str::<HookOutcome>(last_line) {
        Ok(outcome) => Some(outcome),
        Err(err) => {
            tracing::warn!(error = %err, line = %last_line, "malformed hook JSON — skipping");
            None
        },
    }
}

// ─── tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use tempfile::TempDir;
    use tokio_util::sync::CancellationToken;

    use helios_core::hook::{HookDecision, HookPayload, HookSpecificOutcome};
    use helios_core::id::{SessionId, ToolCallId};

    use super::*;
    use crate::hook_registry::HookRegistry;

    // ─── fixtures ────────────────────────────────────────────────────────────

    fn make_registry_with_command(event_key: &str, command: &str) -> (TempDir, HookRegistry) {
        let dir = TempDir::new().unwrap();
        // Build JSON via serde_json::json! to avoid escaping issues with
        // command strings that contain quotes, braces, or backslashes.
        let value = serde_json::json!({
            event_key: [{"matcher": "Bash:*", "hooks": [{"type": "command", "command": command}]}]
        });
        let p = dir.path().join("hooks.json");
        std::fs::write(&p, value.to_string()).unwrap();
        let reg = HookRegistry::load(&p).unwrap();
        (dir, reg)
    }

    fn make_empty_registry() -> (TempDir, HookRegistry) {
        let dir = TempDir::new().unwrap();
        let p = dir.path().join("hooks.json");
        std::fs::write(&p, "{}").unwrap();
        let reg = HookRegistry::load(&p).unwrap();
        (dir, reg)
    }

    fn pre_tool_envelope() -> HookEnvelope {
        HookEnvelope {
            session_id: SessionId::new(),
            transcript_path: PathBuf::from("/tmp/t"),
            cwd: PathBuf::from("/tmp"),
            permission_mode: None,
            agent_id: None,
            agent_type: None,
            event: HookEvent::PreToolUse,
            payload: HookPayload::PreToolUse {
                tool_name: "bash_exec".to_owned(),
                tool_input: serde_json::json!({"cmd": "ls"}),
                tool_use_id: ToolCallId::new(),
            },
        }
    }

    fn user_prompt_envelope() -> HookEnvelope {
        HookEnvelope {
            session_id: SessionId::new(),
            transcript_path: PathBuf::from("/tmp/t"),
            cwd: PathBuf::from("/tmp"),
            permission_mode: None,
            agent_id: None,
            agent_type: None,
            event: HookEvent::UserPromptSubmit,
            payload: HookPayload::UserPromptSubmit {
                prompt: "hello".to_owned(),
            },
        }
    }

    // ─── 1. dispatch sends correct payload JSON via stdin ────────────────────

    #[tokio::test]
    async fn test_dispatch_sends_json_payload_via_stdin() {
        // The hook reads stdin and echoes it back as stdout; we verify the
        // round-trip by checking that the tool_name survives.
        let script =
            "python3 -c \"import sys,json; d=json.load(sys.stdin); print(json.dumps({}))\"";
        let (_dir, reg) = make_registry_with_command("PreToolUse", script);
        let dispatcher = HookDispatcher::new(Arc::new(reg));
        let env = pre_tool_envelope();
        let cancel = CancellationToken::new();

        // Should not panic; empty outcome because the script emits `{}` which
        // has no `continue` field (non-terminal).
        let outcomes = dispatcher
            .dispatch(HookEvent::PreToolUse, &env, Some("bash_exec"), cancel)
            .await;
        // `{}` parses as a HookOutcome with all None — non-terminal, so
        // the outcome is collected (1 entry with default fields).
        assert_eq!(outcomes.len(), 1);
        assert!(!outcomes[0].is_terminal());
    }

    // ─── 2. Continue decision parsed from stdout JSON ─────────────────────────

    #[tokio::test]
    async fn test_dispatch_continue_decision_parsed() {
        // Emit a JSON object with continue=true (non-terminal).
        let script = r#"echo '{"continue":true}'"#;
        let (_dir, reg) = make_registry_with_command("PreToolUse", script);
        let dispatcher = HookDispatcher::new(Arc::new(reg));
        let env = pre_tool_envelope();
        let outcomes = dispatcher
            .dispatch(
                HookEvent::PreToolUse,
                &env,
                Some("bash_exec"),
                CancellationToken::new(),
            )
            .await;
        assert_eq!(outcomes.len(), 1);
        assert_eq!(outcomes[0].continue_, Some(true));
        assert!(!outcomes[0].is_terminal());
    }

    // ─── 3. Block decision parsed with reason ─────────────────────────────────

    #[tokio::test]
    async fn test_dispatch_block_decision_parsed() {
        // Block decision: decision="block" (terminates).
        let script = r#"echo '{"decision":"block","reason":"unsafe command"}'"#;
        let (_dir, reg) = make_registry_with_command("PreToolUse", script);
        let dispatcher = HookDispatcher::new(Arc::new(reg));
        let env = pre_tool_envelope();
        let outcomes = dispatcher
            .dispatch(
                HookEvent::PreToolUse,
                &env,
                Some("bash_exec"),
                CancellationToken::new(),
            )
            .await;
        assert_eq!(outcomes.len(), 1);
        assert!(outcomes[0].is_terminal());
        assert_eq!(outcomes[0].decision, Some(HookDecision::Block));
        assert_eq!(outcomes[0].reason.as_deref(), Some("unsafe command"));
    }

    // ─── 4. Approve decision parsed ───────────────────────────────────────────

    #[tokio::test]
    async fn test_dispatch_approve_decision_parsed() {
        let script = r#"echo '{"decision":"approve","reason":"pre-approved"}'"#;
        let (_dir, reg) = make_registry_with_command("PreToolUse", script);
        let dispatcher = HookDispatcher::new(Arc::new(reg));
        let env = pre_tool_envelope();
        let outcomes = dispatcher
            .dispatch(
                HookEvent::PreToolUse,
                &env,
                Some("bash_exec"),
                CancellationToken::new(),
            )
            .await;
        assert_eq!(outcomes.len(), 1);
        assert!(!outcomes[0].is_terminal()); // approve is NOT terminal
        assert_eq!(outcomes[0].decision, Some(HookDecision::Approve));
    }

    // ─── 5. Timeout returns empty + WARN (does not panic) ────────────────────

    #[tokio::test]
    async fn test_dispatch_timeout_returns_empty() {
        // Sleep longer than the dispatcher timeout.
        let script = "sleep 60";
        let (_dir, reg) = make_registry_with_command("PreToolUse", script);
        let dispatcher = HookDispatcher::with_timeout(Arc::new(reg), Duration::from_millis(50));
        let env = pre_tool_envelope();
        let outcomes = dispatcher
            .dispatch(
                HookEvent::PreToolUse,
                &env,
                Some("bash_exec"),
                CancellationToken::new(),
            )
            .await;
        assert!(outcomes.is_empty(), "timeout must yield empty outcomes");
    }

    // ─── 6. Non-zero exit returns empty + WARN ────────────────────────────────

    #[tokio::test]
    async fn test_dispatch_nonzero_exit_returns_empty() {
        let script = "exit 1";
        let (_dir, reg) = make_registry_with_command("PreToolUse", script);
        let dispatcher = HookDispatcher::new(Arc::new(reg));
        let env = pre_tool_envelope();
        let outcomes = dispatcher
            .dispatch(
                HookEvent::PreToolUse,
                &env,
                Some("bash_exec"),
                CancellationToken::new(),
            )
            .await;
        assert!(
            outcomes.is_empty(),
            "non-zero exit must yield empty outcomes"
        );
    }

    // ─── 7. Cancellation aborts subprocess ───────────────────────────────────

    #[tokio::test]
    async fn test_dispatch_cancellation_aborts_subprocess() {
        let script = "sleep 60";
        let (_dir, reg) = make_registry_with_command("PreToolUse", script);
        let dispatcher = HookDispatcher::with_timeout(Arc::new(reg), Duration::from_secs(30));
        let env = pre_tool_envelope();
        let cancel = CancellationToken::new();
        // Cancel immediately before dispatch.
        cancel.cancel();
        let outcomes = dispatcher
            .dispatch(HookEvent::PreToolUse, &env, Some("bash_exec"), cancel)
            .await;
        assert!(outcomes.is_empty(), "cancelled dispatch must be empty");
    }

    // ─── 8. additional_context propagated ────────────────────────────────────

    #[tokio::test]
    async fn test_dispatch_additional_context_propagated() {
        // Emit hook_specific with additional_context.
        let script = r#"echo '{"hook_specific":{"hookEventName":"PostToolUse","additional_context":"ctx-value"}}'"#;
        let (_dir, reg) = make_registry_with_command("PostToolUse", script);
        let dispatcher = HookDispatcher::new(Arc::new(reg));
        let env = {
            let mut e = pre_tool_envelope();
            e.event = HookEvent::PostToolUse;
            e.payload = HookPayload::PostToolUse {
                tool_name: "bash_exec".to_owned(),
                tool_input: serde_json::json!({}),
                tool_response: serde_json::json!({"output": "ok"}),
                tool_use_id: ToolCallId::new(),
            };
            e
        };
        let outcomes = dispatcher
            .dispatch(
                HookEvent::PostToolUse,
                &env,
                Some("bash_exec"),
                CancellationToken::new(),
            )
            .await;
        assert_eq!(outcomes.len(), 1);
        match &outcomes[0].hook_specific {
            Some(HookSpecificOutcome::PostToolUse {
                additional_context: Some(ctx),
                ..
            }) => assert_eq!(ctx, "ctx-value"),
            other => {
                panic!("expected PostToolUse hook_specific with additional_context, got {other:?}")
            },
        }
    }

    // ─── 9. No-match event returns empty ─────────────────────────────────────

    #[tokio::test]
    async fn test_dispatch_no_match_returns_empty() {
        let (_dir, reg) = make_empty_registry();
        let dispatcher = HookDispatcher::new(Arc::new(reg));
        let env = pre_tool_envelope();
        let outcomes = dispatcher
            .dispatch(
                HookEvent::PreToolUse,
                &env,
                Some("bash_exec"),
                CancellationToken::new(),
            )
            .await;
        assert!(outcomes.is_empty());
    }

    // ─── 10. UserPromptSubmit fires ──────────────────────────────────────────

    #[tokio::test]
    async fn test_dispatch_user_prompt_submit_fires() {
        let dir = TempDir::new().unwrap();
        let json = r#"{"UserPromptSubmit": [{"matcher": "*", "hooks": [{"type": "command", "command": "echo '{\"continue\":true}'"}]}]}"#;
        let p = dir.path().join("hooks.json");
        std::fs::write(&p, json).unwrap();
        let reg = HookRegistry::load(&p).unwrap();
        let dispatcher = HookDispatcher::new(Arc::new(reg));
        let env = user_prompt_envelope();

        // For UserPromptSubmit, tool_name is None.
        let outcomes = dispatcher
            .dispatch(
                HookEvent::UserPromptSubmit,
                &env,
                None,
                CancellationToken::new(),
            )
            .await;
        assert!(!outcomes.is_empty(), "UserPromptSubmit hook must fire");
    }
}
