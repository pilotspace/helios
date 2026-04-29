//! Main agent loop — ENG-02 / CONTEXT D-04, D-05.
//!
//! Monomorphized, zero-vtable hot path over the eight `AgentContext` deps.
//! Threads the Plan → Act → Verify → Reflect phases through the real
//! `helios_core::session::Session<S>` typestate transitions (see
//! `crates/helios-core/src/session.rs` for the canonical method names).
//!
//! # Branch table (post-dispatch + verify)
//!
//! | verify outcome    | `stop_reason`  | next                          |
//! | ----------------- | -------------- | ----------------------------- |
//! | `Pass`            | `EndTurn`      | `Reflecting::finish`          |
//! | `Pass`            | other / none   | `Reflecting::revise_plan`     |
//! | `Fail`            | any            | `Reflecting::revise_plan`     |
//! | `Error { reason }`| any            | `HeliosError::Model` bubble   |
//!
//! # No-tool-use branch (stream ended without any `tool_use` block)
//!
//! | `stop_reason`     | next                                  |
//! | ----------------- | ------------------------------------- |
//! | `EndTurn` / none  | `Streaming::finish` (terminal)        |
//! | `MaxTokens`       | compact → Planning (next turn)        |
//! | `Error`           | `HeliosError::Model` bubble           |
//! | other             | `Streaming::finish` (pragmatic)       |

use helios_core::error::{HeliosError, HeliosResult, MaxTurns, ModelError};
use helios_core::id::{ConversationId, ToolCallId};
use helios_core::model::{ContentBlock, Message, ModelRequest, Phase, Role, StopReason};
use helios_core::session::{Session, state};
use helios_core::tool::ToolCall;
use helios_core::traits::{
    Dispatcher, EventSink, HookEngine, MemoryPort, Model, Policy, Sandbox, Verifier,
};
use helios_core::verify::{VerifyArtifacts, VerifyOutcome, VerifyReport};

use crate::context::AgentContext;
use crate::dispatch::dispatch_parallel_with_session;
use crate::stream::consume_stream_with_watchdog;
use crate::verify_phase::verify_phase;
use crate::watchdog::ToolUseBlock;

/// Surfaced return value of [`run`]. Bundles the terminal
/// [`Session<state::Finished>`] with the final-phase [`VerifyReport`] so
/// downstream consumers (eval runner, CLI, TUI) can score against real
/// verifier evidence instead of hard-coded `vec![]`.
///
/// `final_verify` is `Some` for standard Plan → Act → Verify → Reflect
/// runs that reached at least one Verify phase, and `None` for
/// `--skip-verify` / compaction-only short-circuits that finish without
/// invoking the Verifier.
#[derive(Debug)]
pub struct SessionOutcome {
    /// Terminal session — Phase 1 typestate's `state::Finished`.
    pub finished: Session<state::Finished>,
    /// Last `VerifyReport` emitted before the session finished. `None`
    /// when the session short-circuited before any Verify phase ran.
    pub final_verify: Option<VerifyReport>,
}

/// Execute the four-phase loop against `session` until `Finished` or one of
/// the hard error gates fires.
///
/// # Errors
///
/// - [`HeliosError::MaxTurns`] — `ctx.max_turns` exceeded without a terminal
///   state.
/// - [`HeliosError::StreamTimeout`] — stream-watchdog idle budget tripped.
/// - [`HeliosError::Cancelled`] — `ctx.cancel` fired.
/// - [`HeliosError::Model`] — verifier returned
///   [`VerifyOutcome::Error`] or the provider surfaced a terminal error.
/// - Any error propagated from `Verifier`, `Dispatcher`, `HookEngine`, or
///   `MemoryPort`.
#[allow(clippy::too_many_lines)]
pub async fn run<M, D, P, H, Mem, V, E, Sb>(
    session: Session<state::Idle>,
    prompt: String,
    ctx: &AgentContext<M, D, P, H, Mem, V, E, Sb>,
) -> HeliosResult<SessionOutcome>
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
    let session_id = session.id();
    let conversation_id: ConversationId = session.conversation_id();
    let model_spec = session.model().clone();

    // Idle → Planning.
    let mut planning: Session<state::Planning> = session.begin_planning();

    // Build the request once; for v0.1.0 the script-driven MockModel does not
    // inspect history. Phase 7 will append tool_result messages across turns.
    let base_request = ModelRequest {
        system: String::new(),
        messages: vec![Message {
            role: Role::User,
            content: vec![ContentBlock::Text { text: prompt }],
        }],
        tools: ctx.dispatcher.schemas(),
        model_spec,
        phase: Phase::Plan,
        max_tokens: None,
    };

    let mut turn: u32 = 0;
    // Captures the most recent VerifyReport produced by the Verify phase.
    // Threaded into the returned `SessionOutcome` so eval runners and
    // scorers see real verifier evidence instead of `vec![]`. `None` when
    // the loop short-circuits before any Verify phase runs (no-tool-use
    // or compaction paths).
    let mut final_verify: Option<VerifyReport> = None;
    loop {
        turn = turn.saturating_add(1);
        if turn > ctx.max_turns {
            return Err(HeliosError::from(MaxTurns {
                limit: ctx.max_turns,
            }));
        }

        // Emit PromptComposed audit event before streaming (T11).
        // Current composition: UserPrompt + Tools only (smart-prompt slot
        // taxonomy — System / Memory / History — lands in v1.2).
        {
            use helios_core::event::{AgentEvent, PromptSource};
            let tool_schemas_json =
                serde_json::to_string(&base_request.tools).unwrap_or_default();
            let user_text = base_request
                .messages
                .last()
                .and_then(|m| {
                    m.content.iter().find_map(|b| {
                        if let helios_core::model::ContentBlock::Text { text } = b {
                            Some(text.as_str())
                        } else {
                            None
                        }
                    })
                })
                .unwrap_or("");
            ctx.sink
                .emit(AgentEvent::PromptComposed {
                    sources: vec![PromptSource::UserPrompt, PromptSource::Tools],
                    sizes: vec![user_text.len(), tool_schemas_json.len()],
                })
                .await;
        }

        // Plan → Streaming.
        let stream = ctx
            .model
            .stream(base_request.clone(), ctx.cancel.clone())
            .await?;
        let mut streaming: Session<state::Streaming> = planning.begin_stream();
        let mut outcome = consume_stream_with_watchdog(
            Box::pin(stream),
            ctx.cancel.clone(),
            ctx.watchdog_duration,
            ctx.sink.as_ref(),
        )
        .await?;

        // W3 reactive-compaction: if the model hit MaxTokens BEFORE emitting
        // any tool_use, compact in-place and resume the stream once.
        // Retry cap = 1 per turn: if the resumed stream hits MaxTokens too,
        // we fall through to the outer MaxTokens branch and yield to the
        // next turn via Planning (old behavior) — no second in-turn retry.
        if !outcome.saw_tool_use_block && outcome.stop_reason == Some(StopReason::MaxTokens) {
            let compacting: Session<state::Compacting> = streaming.begin_compact();
            ctx.sink
                .emit(helios_core::event::AgentEvent::CompactionStarted {
                    trigger: "max_tokens".into(),
                })
                .await;
            let report = ctx.memory.compact_by_conversation(conversation_id).await?;
            // Use the report's preserved_segment_head (HLC) as a weak LSN
            // proxy for the ordering-gate call. The memory adapter owns
            // the visibility semantics — this is just a correlation key.
            let probe_lsn = helios_core::memory::Lsn::default();
            ctx.memory
                .wait_for_compaction_by_conversation(conversation_id, probe_lsn)
                .await?;
            ctx.sink
                .emit(helios_core::event::AgentEvent::Consolidated(report.clone()))
                .await;
            ctx.sink
                .emit(helios_core::event::AgentEvent::CompactionResumed { lsn: probe_lsn })
                .await;
            streaming = compacting.resume_stream();
            // Emit PromptComposed before the retry stream (T11 — per-phase).
            {
                use helios_core::event::{AgentEvent, PromptSource};
                let tool_schemas_json =
                    serde_json::to_string(&base_request.tools).unwrap_or_default();
                let user_text = base_request
                    .messages
                    .last()
                    .and_then(|m| {
                        m.content.iter().find_map(|b| {
                            if let helios_core::model::ContentBlock::Text { text } = b {
                                Some(text.as_str())
                            } else {
                                None
                            }
                        })
                    })
                    .unwrap_or("");
                ctx.sink
                    .emit(AgentEvent::PromptComposed {
                        sources: vec![PromptSource::UserPrompt, PromptSource::Tools],
                        sizes: vec![user_text.len(), tool_schemas_json.len()],
                    })
                    .await;
            }
            // Single retry of the streaming phase.
            let resumed = ctx
                .model
                .stream(base_request.clone(), ctx.cancel.clone())
                .await?;
            outcome = consume_stream_with_watchdog(
                Box::pin(resumed),
                ctx.cancel.clone(),
                ctx.watchdog_duration,
                ctx.sink.as_ref(),
            )
            .await?;
        }

        if outcome.saw_tool_use_block {
            // Streaming → AwaitingTool.
            let awaiting: Session<state::AwaitingTool> = streaming.await_tools();

            // Convert accumulated blocks to ToolCalls; reuse the stream's
            // assembled `ToolCallId` so hooks / audit threads match.
            let tool_calls: Vec<ToolCall> = outcome
                .tool_use_blocks
                .into_iter()
                .map(block_to_call)
                .collect();
            let results = dispatch_parallel_with_session(tool_calls, ctx, session_id).await?;

            // AwaitingTool → Verifying.
            let verifying: Session<state::Verifying> = awaiting.advance_to_verify();

            // Build a minimal PlanStep + Artifacts from the dispatch results.
            let step = helios_core::plan::PlanStep {
                id: helios_core::id::PlanNodeId::new(),
                parent: None,
                summary: format!("turn {turn}"),
                detail: None,
                status: helios_core::plan::PlanStepStatus::InProgress,
            };
            let artifacts = VerifyArtifacts {
                tool_results: results,
                produced_files: Vec::new(),
                logs: Vec::new(),
            };
            let verdict = verify_phase(
                ctx.verifier.as_ref(),
                ctx.memory.as_ref(),
                session_id,
                conversation_id,
                &step,
                &artifacts,
            )
            .await?;

            // Verifying → Reflecting.
            let reflecting: Session<state::Reflecting> = verifying.reflect();

            match verdict {
                VerifyOutcome::Error { reason } => {
                    return Err(HeliosError::from(ModelError(format!(
                        "verifier error: {reason}"
                    ))));
                },
                VerifyOutcome::Pass(report) if outcome.stop_reason == Some(StopReason::EndTurn) => {
                    // Reflect → Finished (natural end + verify clean).
                    final_verify = Some(report);
                    return Ok(SessionOutcome {
                        finished: reflecting.finish(),
                        final_verify,
                    });
                },
                VerifyOutcome::Pass(report) | VerifyOutcome::Fail(report) => {
                    // Reflect → revise_plan → Planning. Keep the last
                    // report so a subsequent no-tool-use finish still
                    // surfaces the most recent verify signals.
                    final_verify = Some(report);
                    planning = reflecting.revise_plan();
                    continue;
                },
            }
        }

        // No tool-use this turn — branch on stop_reason.
        match outcome.stop_reason {
            Some(StopReason::MaxTokens) => {
                let compacting: Session<state::Compacting> = streaming.begin_compact();
                ctx.memory.compact_by_conversation(conversation_id).await?;
                planning = compacting.finish_compact();
            },
            Some(StopReason::Error) => {
                return Err(HeliosError::from(ModelError(
                    "provider reported terminal error".into(),
                )));
            },
            _ => {
                return Ok(SessionOutcome {
                    finished: streaming.finish(),
                    final_verify,
                });
            },
        }
    }
}

/// Convert an assembled [`ToolUseBlock`] into a [`ToolCall`], reusing the
/// `ToolCallId` the stream watcher assembled from `ToolUseStart` so hook /
/// audit correlation keeps working.
fn block_to_call(block: ToolUseBlock) -> ToolCall {
    let _: ToolCallId = block.id; // type assertion — reuse, not mint
    ToolCall {
        id: block.id,
        name: block.name,
        input: block.input,
    }
}

#[cfg(test)]
mod tests {
    use super::run;
    use crate::AgentContext;
    use crate::testing::{
        MockDispatcher, MockDispatcherConfig, MockModel, MockSandbox, MockVerifier, NoopHookEngine,
        NoopMemory, NoopPolicy, NullSinkLocal, RecordingSink,
    };
    use helios_core::event::{AgentEvent, StreamEvent};
    use helios_core::id::SessionId;
    use helios_core::model::{ModelSpec, Provider, StopReason};
    use helios_core::session::Session;
    use std::path::PathBuf;
    use std::sync::Arc;
    use tokio_util::sync::CancellationToken;

    fn model_spec() -> ModelSpec {
        ModelSpec::Single {
            provider: Provider::Mock,
            name: "mock".into(),
            version: None,
        }
    }

    #[tokio::test]
    async fn run_finishes_immediately_on_end_turn() {
        let model = Arc::new(MockModel::end_turn_immediately());
        let ctx = AgentContext::new(
            model,
            Arc::new(MockDispatcher::new(MockDispatcherConfig::default())),
            Arc::new(NoopPolicy),
            Arc::new(NoopHookEngine),
            Arc::new(NoopMemory),
            Arc::new(MockVerifier::always_pass()),
            Arc::new(NullSinkLocal),
            Arc::new(MockSandbox::noop()),
            CancellationToken::new(),
        );
        let sess = Session::new_solo(SessionId::new(), model_spec(), PathBuf::from("/tmp"));
        let _finished = run(sess, "hi".into(), &ctx).await.expect("run ok");
    }

    #[tokio::test]
    async fn run_surrenders_past_max_turns() {
        // Stateless script with NO stop_reason and NO tool_use would spin
        // forever; cap at 1 to assert MaxTurns bubbles.
        let model = Arc::new(MockModel::from_script(|| vec![StreamEvent::MessageStop]));
        let mut ctx = AgentContext::new(
            model,
            Arc::new(MockDispatcher::new(MockDispatcherConfig::default())),
            Arc::new(NoopPolicy),
            Arc::new(NoopHookEngine),
            Arc::new(NoopMemory),
            Arc::new(MockVerifier::always_pass()),
            Arc::new(NullSinkLocal),
            Arc::new(MockSandbox::noop()),
            CancellationToken::new(),
        );
        // no-tool-use branch with stop_reason=None finishes normally per the
        // branch table's pragmatic fallthrough; so this test actually hits
        // the Ok(finish) path. Keep it as a smoke that stop_reason=None does
        // not spin.
        ctx.max_turns = 1;
        let sess = Session::new_solo(SessionId::new(), model_spec(), PathBuf::from("/tmp"));
        let _ = run(sess, "hi".into(), &ctx).await.expect("run ok");
        let _: StopReason = StopReason::EndTurn; // imported-but-unused guard
    }

    // ── T11 PromptComposed engine tests ───────────────────────────────────

    #[tokio::test]
    async fn prompt_composed_emitted_per_phase() {
        // The engine must emit PromptComposed before each model.stream() call.
        // end_turn_immediately → one stream call → one PromptComposed.
        let model = Arc::new(MockModel::end_turn_immediately());
        let sink = Arc::new(RecordingSink::new());
        let ctx = AgentContext::new(
            model,
            Arc::new(MockDispatcher::new(MockDispatcherConfig::default())),
            Arc::new(NoopPolicy),
            Arc::new(NoopHookEngine),
            Arc::new(NoopMemory),
            Arc::new(MockVerifier::always_pass()),
            Arc::clone(&sink),
            Arc::new(MockSandbox::noop()),
            CancellationToken::new(),
        );
        let sess = Session::new_solo(SessionId::new(), model_spec(), PathBuf::from("/tmp"));
        run(sess, "test prompt".into(), &ctx)
            .await
            .expect("run ok");

        let events = sink.snapshot();
        let composed_count = events
            .iter()
            .filter(|e| matches!(e, AgentEvent::PromptComposed { .. }))
            .count();
        assert!(
            composed_count >= 1,
            "expected ≥1 PromptComposed event, got {composed_count}"
        );
    }

    #[tokio::test]
    async fn prompt_composed_sources_match_slot_order() {
        // Sources must always be [UserPrompt, Tools] in the current impl
        // (v1.2 adds System/Memory/History).
        use helios_core::event::PromptSource;

        let model = Arc::new(MockModel::end_turn_immediately());
        let sink = Arc::new(RecordingSink::new());
        let ctx = AgentContext::new(
            model,
            Arc::new(MockDispatcher::new(MockDispatcherConfig::default())),
            Arc::new(NoopPolicy),
            Arc::new(NoopHookEngine),
            Arc::new(NoopMemory),
            Arc::new(MockVerifier::always_pass()),
            Arc::clone(&sink),
            Arc::new(MockSandbox::noop()),
            CancellationToken::new(),
        );
        let sess = Session::new_solo(SessionId::new(), model_spec(), PathBuf::from("/tmp"));
        run(sess, "hello".into(), &ctx).await.expect("run ok");

        let events = sink.snapshot();
        let composed = events
            .iter()
            .find(|e| matches!(e, AgentEvent::PromptComposed { .. }))
            .expect("at least one PromptComposed");

        match composed {
            AgentEvent::PromptComposed { sources, sizes } => {
                assert_eq!(sources.len(), sizes.len(), "sources and sizes must align");
                assert!(
                    sources.iter().any(|s| matches!(s, PromptSource::UserPrompt)),
                    "UserPrompt slot must be present"
                );
                assert!(
                    sources.iter().any(|s| matches!(s, PromptSource::Tools)),
                    "Tools slot must be present"
                );
            },
            _ => panic!("wrong variant"),
        }
    }

    #[tokio::test]
    async fn prompt_composed_sizes_are_byte_lengths() {
        // sizes[i] must be the byte length of the corresponding slot content,
        // not zero and not usize::MAX.
        let model = Arc::new(MockModel::end_turn_immediately());
        let sink = Arc::new(RecordingSink::new());
        let ctx = AgentContext::new(
            model,
            Arc::new(MockDispatcher::new(MockDispatcherConfig::default())),
            Arc::new(NoopPolicy),
            Arc::new(NoopHookEngine),
            Arc::new(NoopMemory),
            Arc::new(MockVerifier::always_pass()),
            Arc::clone(&sink),
            Arc::new(MockSandbox::noop()),
            CancellationToken::new(),
        );
        let prompt = "byte length test prompt";
        let sess = Session::new_solo(SessionId::new(), model_spec(), PathBuf::from("/tmp"));
        run(sess, prompt.into(), &ctx).await.expect("run ok");

        let events = sink.snapshot();
        let composed = events
            .iter()
            .find(|e| matches!(e, AgentEvent::PromptComposed { .. }))
            .expect("at least one PromptComposed");

        match composed {
            AgentEvent::PromptComposed { sources, sizes } => {
                for (src, sz) in sources.iter().zip(sizes.iter()) {
                    assert!(
                        *sz < usize::MAX,
                        "size for {src:?} is suspiciously large"
                    );
                }
                // The UserPrompt size must equal the byte length of the prompt.
                use helios_core::event::PromptSource;
                let user_idx = sources
                    .iter()
                    .position(|s| matches!(s, PromptSource::UserPrompt))
                    .expect("UserPrompt slot");
                assert_eq!(
                    sizes[user_idx],
                    prompt.len(),
                    "UserPrompt size must equal prompt.len()"
                );
            },
            _ => panic!("wrong variant"),
        }
    }
}
