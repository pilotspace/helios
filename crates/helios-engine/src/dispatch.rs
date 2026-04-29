//! Parallel tool dispatch — ENG-04 / CONTEXT D-07.
//!
//! After the model stream ends (plan 05-01's `consume_stream_with_watchdog`
//! returns), the outer loop (plan 05-06) calls [`dispatch_parallel`] with the
//! accumulated `tool_use` blocks. Each call is wrapped with:
//!
//! 1. **`PreToolUse` hook** — `ctx.hooks.fire(HookEvent::PreToolUse, ..)`; any
//!    `AllowWithUpdatedInput` rewrites `call.input` (D-12); terminal outcomes
//!    short-circuit with [`HeliosError::HookVetoed`] (D-13).
//! 2. **Policy cascade** — `ctx.policy.evaluate(..)`; `Deny` / `Ask` produce
//!    [`HeliosError::PolicyDenied`]. Wave 5 (plan 05-06) will route `Ask`
//!    through [`EventSink::ask_user`] — for now treat it as a safe-default
//!    deny.
//! 3. **Dispatch** — `ctx.dispatcher.dispatch(..)` returns a `BoxStream` of
//!    [`ToolEvent`]s. The last `Finished` event carries the [`ToolResult`].
//!    [`CancellationToken::is_cancelled`] is checked **between** every stream
//!    event (cooperative cancel per `futures::future::join_all` docs).
//! 4. **`PostToolUse` hook** — fire-and-log, never propagate errors.
//!
//! The fan-out uses [`futures::future::join_all`]. If ANY call reports
//! `ctx.dispatcher.is_concurrency_safe(..) == false`, the batch falls back to
//! serial execution (for-loop). This is the ENG-04 serial-fallback gate.
//!
//! ## Cancellation semantics
//!
//! `join_all` forwards polls to each inner future; cancellation surfaces the
//! next time a polled future observes the cancel token. Dropping the
//! `join_all` future cancels each child mid-poll *between* `.await` points —
//! so we also poll the cancel token between every `ToolEvent` in
//! `dispatch_one`, which bounds cancellation latency to one event's budget.
//!
//! ## `AgentContext` Clone cost
//!
//! All eight fields are `Arc<_>` (plus small POD knobs); `Clone` is cheap. We
//! do exactly ONE `ctx.clone()` per iteration before the closure captures.

use std::collections::HashSet;
use std::sync::Arc;

use async_trait::async_trait;
use futures::StreamExt;
use futures::future::join_all;
use futures::stream::BoxStream;
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use helios_core::error::{Cancelled, HeliosError, HeliosResult};
use helios_core::hook::{HookEnvelope, HookEvent, HookPayload, HookSpecificOutcome};
use helios_core::permission::{Decision, PermissionMode};
use helios_core::tool::{SessionSnapshot, ToolCall, ToolCtx, ToolEvent, ToolResult, ToolSchema};
use helios_core::traits::{
    ApprovalPrompt, ApprovalResponse, Dispatcher, EventSink, HookEngine, MemoryPort, Model, Policy,
    Sandbox, Verifier,
};

use crate::context::AgentContext;

/// Dispatch all accumulated `tool_use` blocks for one turn.
///
/// Runs each call through hook → policy → dispatcher → hook in sequence; the
/// calls themselves run concurrently via [`join_all`] when every call reports
/// [`Dispatcher::is_concurrency_safe`], else sequentially (D-07 serial
/// fallback).
///
/// Returns `Ok(results)` with one [`ToolResult`] per input call (errors inside
/// a single dispatch are captured as a `ToolResult { is_error: true, .. }` so
/// the model sees a complete `tool_result` block). Propagates
/// [`HeliosError::Cancelled`] immediately if any dispatch observes the cancel
/// token.
///
/// # Errors
///
/// - [`HeliosError::Cancelled`] — cancel token fired mid-dispatch.
/// - [`HeliosError::HookVetoed`] — a `PreToolUse` hook emitted a terminal
///   outcome.
/// - [`HeliosError::PolicyDenied`] — policy cascade resolved to `Deny` or
///   `Ask` (Wave 5 will wire `Ask` through [`EventSink::ask_user`]).
pub async fn dispatch_parallel<M, D, P, H, Mem, V, E, Sb>(
    calls: Vec<ToolCall>,
    ctx: &AgentContext<M, D, P, H, Mem, V, E, Sb>,
) -> HeliosResult<Vec<ToolResult>>
where
    M: Model,
    D: Dispatcher,
    P: Policy,
    H: HookEngine,
    Mem: MemoryPort,
    V: Verifier,
    E: EventSink,
    Sb: Sandbox,
{
    // 08-5-00: fresh session id when callers have not threaded one; keeps
    // the pre-Wave-5 signature source-compatible.
    dispatch_parallel_with_session(calls, ctx, helios_core::id::SessionId::new()).await
}

/// Session-id-aware variant of [`dispatch_parallel`]. Threads the
/// engine's real `session_id` into the per-call [`SessionSnapshot`] so
/// consumers like `SessionScopedMemory` see the matching id and do not
/// trip their `debug_assert_eq!` guard.
///
/// # Errors
///
/// Surfaces the same error set as [`dispatch_parallel`].
pub async fn dispatch_parallel_with_session<M, D, P, H, Mem, V, E, Sb>(
    calls: Vec<ToolCall>,
    ctx: &AgentContext<M, D, P, H, Mem, V, E, Sb>,
    session_id: helios_core::id::SessionId,
) -> HeliosResult<Vec<ToolResult>>
where
    M: Model,
    D: Dispatcher,
    P: Policy,
    H: HookEngine,
    Mem: MemoryPort,
    V: Verifier,
    E: EventSink,
    Sb: Sandbox,
{
    if ctx.cancel.is_cancelled() {
        return Err(HeliosError::from(Cancelled));
    }

    // Serial-fallback gate per D-07: if ANY call in this batch is not
    // concurrency-safe, run sequentially. This is conservative — correctness
    // first, parallel latency second.
    let go_serial = calls
        .iter()
        .any(|c| !ctx.dispatcher.is_concurrency_safe(&c.name, &c.input));

    if go_serial {
        let mut out = Vec::with_capacity(calls.len());
        for call in calls {
            let cancel_child = ctx.cancel.child_token();
            match dispatch_one(call, ctx, cancel_child, session_id).await {
                Ok(tr) => out.push(tr),
                Err(HeliosError::Cancelled(_)) => return Err(HeliosError::from(Cancelled)),
                Err(e) => out.push(tool_result_from_error(&e)),
            }
        }
        return Ok(out);
    }

    // AgentContext: Clone is cheap — all 8 fields are Arc<_> (W3 cleanup).
    // One ctx.clone() per iteration, child_token derived from the clone.
    let mut futs = Vec::with_capacity(calls.len());
    for call in calls {
        let ctx_cloned = ctx.clone();
        let cancel_child = ctx_cloned.cancel.child_token();
        futs.push(async move { dispatch_one(call, &ctx_cloned, cancel_child, session_id).await });
    }

    let results: Vec<HeliosResult<ToolResult>> = join_all(futs).await;
    let mut ok = Vec::with_capacity(results.len());
    for r in results {
        match r {
            Ok(tr) => ok.push(tr),
            Err(HeliosError::Cancelled(_)) => return Err(HeliosError::from(Cancelled)),
            Err(e) => ok.push(tool_result_from_error(&e)),
        }
    }
    Ok(ok)
}

/// Dispatch a single tool call. Hook → policy → stream → hook.
async fn dispatch_one<M, D, P, H, Mem, V, E, Sb>(
    mut call: ToolCall,
    ctx: &AgentContext<M, D, P, H, Mem, V, E, Sb>,
    cancel: CancellationToken,
    session_id: helios_core::id::SessionId,
) -> HeliosResult<ToolResult>
where
    M: Model,
    D: Dispatcher,
    P: Policy,
    H: HookEngine,
    Mem: MemoryPort,
    V: Verifier,
    E: EventSink,
    Sb: Sandbox,
{
    if cancel.is_cancelled() {
        return Err(HeliosError::from(Cancelled));
    }

    let snapshot = build_session_snapshot(ctx, session_id);

    // 1. PreToolUse hook call site.
    let pre_env = build_pre_envelope(&call, &snapshot);
    let pre_outcomes = ctx.hooks.fire(HookEvent::PreToolUse, pre_env).await?;
    for outcome in &pre_outcomes {
        if outcome.is_terminal() {
            let reason = outcome.reason.clone().unwrap_or_else(|| "hook veto".into());
            return Err(HeliosError::HookVetoed { reason });
        }
        if let Some(HookSpecificOutcome::PreToolUse {
            updated_input: Some(v),
            ..
        }) = &outcome.hook_specific
        {
            call.input = v.clone();
        }
    }

    if cancel.is_cancelled() {
        return Err(HeliosError::from(Cancelled));
    }

    // 2. Policy cascade.
    match ctx.policy.evaluate(&call, &snapshot, &pre_outcomes).await? {
        Decision::Allow | Decision::AllowWithUpdatedInput { .. } => {},
        Decision::Deny { reason } => {
            return Err(HeliosError::PolicyDenied {
                reason: format!("{reason:?}"),
            });
        },
        Decision::Ask => {
            // Plan 09-04 (D-37): route the approval through the EventSink.
            // Non-interactive sinks return Deny; TuiSink bridges to the App
            // loop's approval modal. `Selected(_)` is reserved for v0.2.0 —
            // the alpha treats it as Deny per safe-default.
            match ctx
                .sink
                .ask_user(ApprovalPrompt::ToolUse { call: &call })
                .await
            {
                ApprovalResponse::Approve => {},
                ApprovalResponse::Deny | ApprovalResponse::Selected(_) => {
                    return Err(HeliosError::PolicyDenied {
                        reason: "user denied approval".into(),
                    });
                },
            }
        },
    }

    // 3. Dispatch.
    // Derive a ConversationId for the scratchpad scope from the session snapshot.
    // The scratchpad is scoped to the conversation, not just the session, per ADR-0003a.
    let scratchpad_cid = helios_core::id::ConversationId::new_single_session();
    let tool_ctx = crate::testing::build_tool_ctx(
        snapshot.clone(),
        cancel.clone(),
        Some(ctx.memory.scratchpad_by_conversation(scratchpad_cid)),
        // Note: ctx.sandbox is Arc<Sb>, not Arc<dyn Sandbox>. Coerce via an
        // `as` cast on a fresh Arc::clone to honor the ToolCtx trait-object
        // field shape.
        Some(Arc::clone(&ctx.sandbox) as Arc<dyn Sandbox>),
        Some(Arc::clone(&ctx.sink) as Arc<dyn EventSink>),
    );

    let mut stream = ctx.dispatcher.dispatch(call.clone(), tool_ctx).await?;
    let mut final_result: Option<ToolResult> = None;
    while let Some(ev) = stream.next().await {
        if cancel.is_cancelled() {
            return Err(HeliosError::from(Cancelled));
        }
        if let ToolEvent::Finished { result, .. } = ev {
            final_result = Some(result);
        }
    }

    let result = final_result.unwrap_or_else(|| ToolResult {
        call_id: call.id,
        is_error: true,
        output: serde_json::json!({
            "error": "tool_stream_ended_without_finished",
        }),
    });

    // 4. PostToolUse hook call site — non-blocking (log-and-drop).
    let post_env = build_post_envelope(&call, &result, &snapshot);
    if let Err(e) = ctx.hooks.fire(HookEvent::PostToolUse, post_env).await {
        tracing::warn!(error = %e, "PostToolUse hook fire failed");
    }

    Ok(result)
}

/// Build a [`SessionSnapshot`] from the context. 08-5-00 threads the real
/// `session_id` through (was a fresh-mint stub in 05-02) so
/// [`helios_eval::session_scope::SessionScopedMemory`]'s
/// `debug_assert_eq!(session_id, self.sid)` guard is satisfied when eval
/// runners dispatch tools through the engine.
fn build_session_snapshot<M, D, P, H, Mem, V, E, Sb>(
    ctx: &AgentContext<M, D, P, H, Mem, V, E, Sb>,
    session_id: helios_core::id::SessionId,
) -> SessionSnapshot
where
    M: Model,
    D: Dispatcher,
    P: Policy,
    H: HookEngine,
    Mem: MemoryPort,
    V: Verifier,
    E: EventSink,
    Sb: Sandbox,
{
    let _ = ctx.permission_mode; // 05-03 will map engine Mode → core PermissionMode.
    SessionSnapshot {
        id: session_id,
        cwd: std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("/")),
        permission_mode: PermissionMode::Default,
        depth: 0,
    }
}

fn build_pre_envelope(call: &ToolCall, snapshot: &SessionSnapshot) -> HookEnvelope {
    HookEnvelope {
        session_id: snapshot.id,
        transcript_path: std::path::PathBuf::new(),
        cwd: snapshot.cwd.clone(),
        permission_mode: Some(snapshot.permission_mode),
        agent_id: None,
        agent_type: None,
        event: HookEvent::PreToolUse,
        payload: HookPayload::PreToolUse {
            tool_name: call.name.clone(),
            tool_input: call.input.clone(),
            tool_use_id: call.id,
        },
    }
}

fn build_post_envelope(
    call: &ToolCall,
    result: &ToolResult,
    snapshot: &SessionSnapshot,
) -> HookEnvelope {
    HookEnvelope {
        session_id: snapshot.id,
        transcript_path: std::path::PathBuf::new(),
        cwd: snapshot.cwd.clone(),
        permission_mode: Some(snapshot.permission_mode),
        agent_id: None,
        agent_type: None,
        event: HookEvent::PostToolUse,
        payload: HookPayload::PostToolUse {
            tool_name: call.name.clone(),
            tool_input: call.input.clone(),
            tool_response: result.output.clone(),
            tool_use_id: call.id,
        },
    }
}

/// Convert a dispatch-path error into a `ToolResult { is_error: true, .. }`
/// so the model sees a complete `tool_result` block for every call.
fn tool_result_from_error(e: &HeliosError) -> ToolResult {
    ToolResult {
        // We don't have the originating call_id at the error site; use a
        // fresh one. Callers who need precise correlation should inspect the
        // error via the outer loop's event stream.
        call_id: helios_core::id::ToolCallId::new(),
        is_error: true,
        output: serde_json::json!({
            "error": e.to_string(),
        }),
    }
}

// --- FilteredDispatcher ---------------------------------------------------

/// Wrapper `Dispatcher` that rejects tool names not in its allowlist with
/// [`HeliosError::ToolNotAllowed`]. Used by plan 05-05 `InProcessSpawner`
/// (D-20) — subagent child sessions dispatch through a filtered view.
pub struct FilteredDispatcher<D: Dispatcher> {
    inner: Arc<D>,
    allowlist: HashSet<String>,
}

impl<D: Dispatcher> FilteredDispatcher<D> {
    /// Construct a filtered dispatcher. The allowlist is collected into a
    /// `HashSet<String>` for O(1) lookups.
    pub fn new(inner: Arc<D>, allowlist: impl IntoIterator<Item = String>) -> Self {
        Self {
            inner,
            allowlist: allowlist.into_iter().collect(),
        }
    }
}

#[async_trait]
impl<D: Dispatcher> Dispatcher for FilteredDispatcher<D> {
    async fn dispatch(
        &self,
        call: ToolCall,
        ctx: ToolCtx,
    ) -> HeliosResult<BoxStream<'static, ToolEvent>> {
        if !self.allowlist.contains(&call.name) {
            return Err(HeliosError::ToolNotAllowed {
                tool: call.name.clone(),
            });
        }
        self.inner.dispatch(call, ctx).await
    }

    fn schemas(&self) -> Vec<ToolSchema> {
        self.inner
            .schemas()
            .into_iter()
            .filter(|s| self.allowlist.contains(&s.name))
            .collect()
    }

    fn has_tool(&self, name: &str) -> bool {
        self.allowlist.contains(name) && self.inner.has_tool(name)
    }

    fn is_concurrency_safe(&self, name: &str, input: &Value) -> bool {
        self.allowlist.contains(name) && self.inner.is_concurrency_safe(name, input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_result_from_error_marks_is_error() {
        let e = HeliosError::HookVetoed {
            reason: "test".into(),
        };
        let r = tool_result_from_error(&e);
        assert!(r.is_error);
    }
}
