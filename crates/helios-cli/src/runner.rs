//! Shared runner builder — Wave 2 (plan 08-01) ships the headless
//! `-p`-prompt composition via [`CliRunnerBuilder::build_and_run_prompt`].
//!
//! Wave 3 (plan 08-02) will append `build_eval_context` for `helios eval` /
//! `helios replay`.
//!
//! # Wave-2 wiring choices (drifts from plan prose)
//!
//! The plan's pseudo-code named production impls (`TestRunnerVerifier`,
//! `HookEngineImpl`, `PermissionPolicy`, `LunarisPort`) that would each
//! require extra configuration the CLI does not yet surface. The `--model
//! mock:…` smoke path therefore wires `helios_engine::testing::{NoopMemory,
//! NoopHookEngine, NoopVerifier, NoopSandbox}` — all are publicly exported
//! (`pub mod testing` in `helios-engine/src/lib.rs`). The real-Anthropic
//! path is blocked by a pre-flight `ANTHROPIC_API_KEY` check that exits 1
//! before any registry / memory / sandbox construction runs; this means
//! Wave 2 ships a complete mock-end-to-end path and a clean "set
//! ANTHROPIC_API_KEY" diagnostic for the prod path. Wave 3 (plan 08-02)
//! composes live Lunaris + TestRunnerVerifier when the `eval` subcommand
//! lands.
//!
//! See `08-01-SUMMARY.md §Drifts` for the full record.

use std::path::PathBuf;
use std::sync::Arc;

use helios_core::error::{HeliosError, HeliosResult, ModelError};
use helios_core::event::StreamEvent;
use helios_core::id::SessionId;
use helios_core::model::{ModelSpec, Provider, StopReason};
use helios_core::session::{Session, state};
use helios_core::traits::{EventSink, Model};
use helios_engine::context::{AgentContext, Mode};
use helios_engine::hooks::CommandHookEngine;
use helios_engine::policy::Policy;
use helios_engine::testing::{NoopMemory, NoopSandbox, NoopVerifier};
use helios_eval::runner::{LiveModelMockStackEvalRunner, MockEvalRunner};
use helios_provider::MockModel;
use helios_tools::dispatcher::ToolDispatcher;
use helios_tools::registry::ToolRegistry;
use tokio_util::sync::CancellationToken;

use crate::cli::OutputFormat;
use crate::sinks::FanOutSink;
use crate::sinks::buffered::BufferedJsonSink;
use crate::sinks::pretty_text::PrettyTextSink;
use crate::sinks::stream_json::StreamJsonSink;
use crate::verify_tracker::VerifyTrackerSink;

/// Subset of the parsed [`crate::cli::Cli`] forwarded to
/// [`CliRunnerBuilder`]. Mirrors plan spec `<tasks>` — new fields land as
/// waves 2-3 need them.
#[derive(Clone, Debug, Default)]
pub struct CliFlags {
    /// Raw `--model` value (e.g. `anthropic:claude-opus-4-7`,
    /// `mock:canned`, `openrouter:…`).
    pub model: Option<String>,
    /// Planner tier (two-tier).
    pub planner: Option<String>,
    /// Executor tier (two-tier).
    pub executor: Option<String>,
    /// Output format — `None` selects auto (TTY → `Text`, else `StreamJson`).
    pub output_format: Option<OutputFormat>,
    /// Skip settings.json + `.env`.
    pub bare: bool,
    /// Replace `TerminalBypassConsent` with `StaticAllow`.
    pub dangerously_skip_permissions: bool,
    /// Turn cap override (`None` → engine default 50).
    pub max_turns: Option<u32>,
    /// Permission-mode override.
    pub permission_mode: Option<Mode>,
    /// Working directory override (falls back to `current_dir()`).
    pub cwd: Option<PathBuf>,
    /// RNG seed (Wave 3 — plumbed into `EvalRunner::new`). `None` →
    /// `EvalRunner` falls back to wall-clock-ms at construction time (see
    /// `Reproducibility::capture`).
    pub seed: Option<u64>,
}

/// Build-time finished session + verify tracker returned from
/// [`CliRunnerBuilder::build_and_run_prompt`].
pub struct PromptRun {
    /// Finished session (post-`run()`).
    pub session: Session<state::Finished>,
    /// Verify tracker to snapshot before mapping exit code.
    pub verify_tracker: Arc<VerifyTrackerSink>,
}

/// Handle returned by [`CliRunnerBuilder::build_eval_context`].
///
/// Phase 9b adds the `LiveModelMockStack` variant (real model, mock
/// dispatcher/verifier/sandbox). Call-sites dispatch through the enum
/// methods rather than holding the concrete type directly.
// Manual Debug: the inner EvalRunner<…> types contain non-Debug fields
// (parking_lot::Mutex, Arc<dyn …>). We emit a simple discriminant string.
pub enum EvalRunnerHandle {
    /// Full mock stack — used when `--model mock:…` is supplied.
    Mock(MockEvalRunner),
    /// Live model, mock everything else — used when
    /// `--model openrouter:…` is supplied (Phase 9b).
    LiveModelMockStack(LiveModelMockStackEvalRunner),
}

impl std::fmt::Debug for EvalRunnerHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Mock(_) => write!(f, "EvalRunnerHandle::Mock"),
            Self::LiveModelMockStack(_) => write!(f, "EvalRunnerHandle::LiveModelMockStack"),
        }
    }
}

impl EvalRunnerHandle {
    /// Run every task in `tasks` sequentially, returning a [`helios_eval::Scorecard`].
    ///
    /// Dispatches to the inner runner's [`helios_eval::runner::EvalRunner::run_suite`].
    ///
    /// # Errors
    ///
    /// Surfaces the first [`helios_eval::EvalError`] produced by the inner run.
    pub async fn run_suite<S: helios_eval::suite::BenchmarkSuite>(
        &self,
        suite: &S,
        tasks: &[helios_eval::task::BenchmarkTask],
    ) -> helios_eval::EvalResult<helios_eval::Scorecard> {
        match self {
            Self::Mock(r) => r.run_suite(suite, tasks).await,
            Self::LiveModelMockStack(r) => r.run_suite(suite, tasks).await,
        }
    }

    /// Read-only historical diff via [`helios_eval::runner::EvalRunner::replay`].
    ///
    /// # Errors
    ///
    /// Surfaces the [`helios_eval::EvalError`] produced by the inner replay.
    pub async fn replay(
        &self,
        scorecard_path: &std::path::Path,
        sid: helios_core::id::SessionId,
        as_of: Option<helios_core::id::HlcStamp>,
    ) -> helios_eval::EvalResult<helios_eval::ReplayReport> {
        match self {
            Self::Mock(r) => r.replay(scorecard_path, sid, as_of).await,
            Self::LiveModelMockStack(r) => r.replay(scorecard_path, sid, as_of).await,
        }
    }
}

/// Wave-2 runner builder. Wave 3 extends with `build_eval_context`.
pub struct CliRunnerBuilder;

impl CliRunnerBuilder {
    /// Wire and run the `-p`-prompt headless path end-to-end.
    ///
    /// # Errors
    ///
    /// - `HeliosError::Model("OpenRouter is not supported for the -p prompt path …")` when
    ///   `--model openrouter:…` / `--planner openrouter:…` / `--executor
    ///   openrouter:…` is supplied. OpenRouter is wired for `helios eval` (Phase 9b);
    ///   the `-p` prompt path is deferred to Phase 9c+.
    /// - `HeliosError::Model("set ANTHROPIC_API_KEY")` when the resolved
    ///   provider is Anthropic and `ANTHROPIC_API_KEY` is unset.
    /// - Any error produced by the engine run.
    pub async fn build_and_run_prompt(prompt: String, flags: CliFlags) -> HeliosResult<PromptRun> {
        // OpenRouter gate for the -p prompt path — eval path is wired (Phase 9b);
        // prompt path is deferred to Phase 9c+.
        for candidate in [&flags.model, &flags.planner, &flags.executor] {
            if candidate
                .as_deref()
                .map(|s| s.starts_with("openrouter:"))
                .unwrap_or(false)
            {
                return Err(HeliosError::Model(ModelError(
                    "OpenRouter is not supported for the -p prompt path — \
                     use `helios eval --model openrouter:…` instead (Phase 9b). \
                     Prompt-path OpenRouter wiring is Phase 9c+."
                        .into(),
                )));
            }
        }

        // Resolve the effective cwd — never panic on a missing cwd.
        let cwd = match flags.cwd.clone() {
            Some(c) => c,
            None => std::env::current_dir().map_err(HeliosError::from)?,
        };

        // Model resolution — `mock:<script>` bucket routes to a NoopMemory /
        // NoopSandbox / NoopVerifier / NoopHookEngine composition with a
        // `MockModel` scripted via `HELIOS_MOCK_SCRIPT`. Otherwise we
        // precheck `ANTHROPIC_API_KEY` before any live wiring — the
        // production-provider path is completed in Wave 3 alongside `eval`.
        let (model_spec, is_mock) = resolve_model_spec(&flags)?;
        if !is_mock {
            require_anthropic_key()?;
            return Err(HeliosError::Model(ModelError(
                "anthropic live wiring not available in Wave 2 — pass `--model \
                 mock:canned` for headless smoke, or wait for Phase 9"
                    .into(),
            )));
        }

        // --- Mock path wiring ----------------------------------------------
        let cancel = CancellationToken::new();
        // Install SIGINT handler that flips `cancel` on first press and
        // hard-aborts on second press within 500 ms.
        crate::signal::install_ctrlc(cancel.clone());

        // Build the mock model from HELIOS_MOCK_SCRIPT (default = canned
        // end-turn).
        let mock_model = build_mock_model();
        let model_arc = Arc::new(mock_model);

        let registry = Arc::new(ToolRegistry::new());
        let dispatcher_arc = Arc::new(ToolDispatcher::new(registry));
        let policy_arc = Arc::new(Policy::default());
        let hooks_arc = Arc::new(CommandHookEngine::new(Vec::new()));
        let memory_arc = Arc::new(NoopMemory);
        let verifier_arc = Arc::new(NoopVerifier);
        let sandbox_arc: Arc<NoopSandbox> = Arc::new(NoopSandbox);

        // Decide the user-facing sink per flags / TTY sniff.
        let verify_tracker = Arc::new(VerifyTrackerSink::new());
        let user_sink: Arc<dyn EventSink> = pick_user_sink(&flags);
        let fan_sink = Arc::new(FanOutSink::new(vec![
            user_sink,
            verify_tracker.clone() as Arc<dyn EventSink>,
        ]));

        let mut ctx = AgentContext::new(
            model_arc,
            dispatcher_arc,
            policy_arc,
            hooks_arc,
            memory_arc,
            verifier_arc,
            fan_sink,
            sandbox_arc,
            cancel.clone(),
        );
        if let Some(mt) = flags.max_turns {
            ctx.max_turns = mt;
        }
        if let Some(m) = flags.permission_mode {
            ctx.permission_mode = m;
        }

        let session = Session::<state::Idle>::new_solo(SessionId::new(), model_spec, cwd);
        // 08-5-00: engine now returns `SessionOutcome` bundling the
        // terminal session with the final `VerifyReport`. CLI path
        // does not consume signals today (Phase 9 wires them into the
        // TUI / NDJSON event stream); pull the `.finished` field.
        let outcome = helios_engine::run::run(session, prompt, &ctx).await?;
        let finished = outcome.finished;

        // Emit a synthetic SessionFinished event so NDJSON consumers have a
        // deterministic "we reached the end" marker. The engine does not
        // emit this variant itself in Wave-2 (see `helios-engine/src/run.rs`
        // branch table) — the CLI owns the marker. Documented as drift
        // D-session-finished-synthesis in 08-01-SUMMARY.
        use helios_core::event::AgentEvent;
        use helios_core::model::TokenUsage;
        ctx.sink
            .emit(AgentEvent::SessionFinished {
                usage: TokenUsage {
                    prompt_tokens: 0,
                    completion_tokens: 0,
                    cache_read_tokens: 0,
                    cache_creation_tokens: 0,
                },
            })
            .await;

        Ok(PromptRun {
            session: finished,
            verify_tracker,
        })
    }

    /// Wave-3 shared entrypoint for `helios eval` / `helios replay` /
    /// `helios-eval-bin`.
    ///
    /// Mirrors [`CliRunnerBuilder::build_and_run_prompt`]'s precheck surface
    /// (OpenRouter gate, Anthropic-key precheck, mock-path wiring) and
    /// assembles an [`EvalRunnerHandle`] together with the
    /// [`VerifyTrackerSink`] observer.
    ///
    /// Phase 9b unblocks `openrouter:*` specs — a
    /// [`LiveModelMockStackEvalRunner`] is assembled with the real
    /// `OpenRouterModel` in the model slot and mock/noop deps everywhere
    /// else. Anthropic and OpenAI gates remain intact.
    ///
    /// # Errors
    ///
    /// - `HeliosError::Model("set ANTHROPIC_API_KEY …")` when the resolved
    ///   provider is Anthropic and the env var is unset.
    /// - `HeliosError::Model("anthropic live wiring not available …")` when a
    ///   valid Anthropic key is present but the live stack is not yet assembled.
    /// - `HeliosError::Model("OPENROUTER_API_KEY unset")` when
    ///   `--model openrouter:…` is used and the env var is missing.
    pub async fn build_eval_context(
        flags: CliFlags,
    ) -> HeliosResult<(EvalRunnerHandle, Arc<VerifyTrackerSink>)> {
        let (model_spec, is_mock) = resolve_model_spec(&flags)?;

        let cwd = match flags.cwd.clone() {
            Some(c) => c,
            None => std::env::current_dir().map_err(HeliosError::from)?,
        };

        // Per-run workspace_root lives under the effective cwd so per-task
        // subdirs don't escape the user's intended tree.
        let workspace_root = cwd.join(format!(".helios-eval-run-{}", std::process::id()));
        std::fs::create_dir_all(&workspace_root).map_err(HeliosError::from)?;

        let verify_tracker = Arc::new(VerifyTrackerSink::new());

        if is_mock {
            let runner = helios_eval::runner::MockEvalRunner::with_mocks_for_bin(
                model_spec,
                flags.seed,
                workspace_root,
            );
            return Ok((EvalRunnerHandle::Mock(runner), verify_tracker));
        }

        // Live provider paths.
        match &model_spec {
            ModelSpec::Single {
                provider: Provider::OpenRouter,
                name: model_id,
                ..
            } => {
                // Phase 9b: live OpenRouter path.
                let model = helios_provider::openrouter::OpenRouterModel::from_env(model_id)
                    .map_err(|e| HeliosError::Model(ModelError(format!("openrouter: {e}"))))?;
                let model_arc: Arc<dyn Model> = Arc::new(model);
                let runner = LiveModelMockStackEvalRunner::with_live_model_mock_stack(
                    model_arc,
                    model_spec,
                    flags.seed,
                    workspace_root,
                );
                Ok((EvalRunnerHandle::LiveModelMockStack(runner), verify_tracker))
            },
            ModelSpec::Single {
                provider: Provider::Ollama,
                name: model_id,
                ..
            } => {
                // v1.0.1: live Ollama path. OLLAMA_HOST env optional
                // (defaults to http://localhost:11434).
                let model = helios_provider::ollama::OllamaModel::new(model_id).map_err(|e| {
                    HeliosError::Model(ModelError(format!("ollama: {e}")))
                })?;
                let model_arc: Arc<dyn Model> = Arc::new(model);
                let runner = LiveModelMockStackEvalRunner::with_live_model_mock_stack(
                    model_arc,
                    model_spec,
                    flags.seed,
                    workspace_root,
                );
                Ok((EvalRunnerHandle::LiveModelMockStack(runner), verify_tracker))
            },
            ModelSpec::Single {
                provider: Provider::Anthropic,
                ..
            } => {
                require_anthropic_key()?;
                Err(HeliosError::Model(ModelError(
                    "anthropic live wiring not available in Wave 3 — pass `--model \
                     mock:canned` for eval smoke, or `--model openrouter:<slug>` for \
                     Phase 9b live eval"
                        .into(),
                )))
            },
            other => Err(HeliosError::Model(ModelError(format!(
                "live eval not yet wired for provider in spec {other:?}"
            )))),
        }
    }
}

/// Parse `flags.model` into a [`ModelSpec`] + a `is_mock` flag. Two-tier
/// (`--planner` + `--executor`) composes two `Single` specs.
#[allow(clippy::result_large_err)]
fn resolve_model_spec(flags: &CliFlags) -> HeliosResult<(ModelSpec, bool)> {
    if let Some(m) = &flags.model {
        let spec = parse_single_spec(m)?;
        let is_mock = matches!(
            &spec,
            ModelSpec::Single {
                provider: Provider::Mock,
                ..
            }
        );
        return Ok((spec, is_mock));
    }
    // Default: `anthropic:claude-opus-4-7` single-tier.
    Ok((
        ModelSpec::Single {
            provider: Provider::Anthropic,
            name: "claude-opus-4-7".into(),
            version: None,
        },
        false,
    ))
}

#[allow(clippy::result_large_err)]
fn parse_single_spec(s: &str) -> HeliosResult<ModelSpec> {
    // Split on first ':' — `<provider>:<name>` (version deferred).
    let (provider_part, name_part) = s.split_once(':').unwrap_or((s, ""));
    let provider = match provider_part {
        "anthropic" => Provider::Anthropic,
        "openai" => Provider::OpenAI,
        "openrouter" => Provider::OpenRouter,
        "ollama" => Provider::Ollama,
        "mock" => Provider::Mock,
        other => {
            return Err(HeliosError::Model(ModelError(format!(
                "unknown provider: {other}"
            ))));
        },
    };
    let name = if name_part.is_empty() {
        "default".to_string()
    } else {
        name_part.to_string()
    };
    Ok(ModelSpec::Single {
        provider,
        name,
        version: None,
    })
}

#[allow(clippy::result_large_err)]
fn require_anthropic_key() -> HeliosResult<()> {
    if std::env::var("ANTHROPIC_API_KEY").is_err() {
        return Err(HeliosError::Model(ModelError(
            "set ANTHROPIC_API_KEY to use the Anthropic provider".into(),
        )));
    }
    Ok(())
}

/// Build a scripted `MockModel`. `HELIOS_MOCK_SCRIPT` selects named
/// scenarios; default script is a single end-turn message so the engine
/// reaches `SessionFinished` without tool dispatch.
fn build_mock_model() -> MockModel {
    let script = std::env::var("HELIOS_MOCK_SCRIPT").unwrap_or_default();
    let mut builder = MockModel::builder();
    match script.as_str() {
        "infinite-tool-use" => {
            // For max-turns tests — each call pushes a single text turn; the
            // engine loops until `max_turns` fires because the script is
            // replenished per turn (we enqueue many copies).
            for _ in 0..32 {
                builder = builder.push_events(vec![
                    StreamEvent::MessageDelta {
                        stop_reason: Some(StopReason::EndTurn),
                        usage: None,
                    },
                    StreamEvent::MessageStop,
                ]);
            }
        },
        _ => {
            // Default canned — one end-turn pair.
            builder = builder.push_events(vec![
                StreamEvent::MessageDelta {
                    stop_reason: Some(StopReason::EndTurn),
                    usage: None,
                },
                StreamEvent::MessageStop,
            ]);
        },
    }
    builder.build()
}

/// Pick the user-facing sink per `--output-format` flag and TTY sniffing.
fn pick_user_sink(flags: &CliFlags) -> Arc<dyn EventSink> {
    use std::io::IsTerminal;
    let fmt = flags.output_format.unwrap_or_else(|| {
        if std::io::stdout().is_terminal() {
            OutputFormat::Text
        } else {
            OutputFormat::StreamJson
        }
    });
    match fmt {
        OutputFormat::StreamJson => {
            Arc::new(StreamJsonSink::new_stdout(SessionId::new())) as Arc<dyn EventSink>
        },
        OutputFormat::Json => Arc::new(BufferedJsonSink::new()) as Arc<dyn EventSink>,
        OutputFormat::Text => {
            let force = std::io::stdout().is_terminal();
            Arc::new(PrettyTextSink::new_stdout(force)) as Arc<dyn EventSink>
        },
    }
}

#[cfg(test)]
mod tests {
    use super::{
        CliFlags, CliRunnerBuilder, EvalRunnerHandle, parse_single_spec, resolve_model_spec,
    };
    use helios_core::model::{ModelSpec, Provider};

    #[test]
    fn parse_spec_mock() {
        let s = parse_single_spec("mock:canned").expect("mock parses");
        match s {
            ModelSpec::Single { provider, name, .. } => {
                assert_eq!(provider, Provider::Mock);
                assert_eq!(name, "canned");
            },
            _ => panic!("expected Single"),
        }
    }

    #[test]
    fn parse_spec_openrouter_resolves_provider() {
        // Phase 9b: openrouter: must now parse successfully (no longer gated).
        let spec = parse_single_spec("openrouter:google/gemma-4-26b-a4b-it:free")
            .expect("openrouter must parse in Phase 9b");
        match spec {
            ModelSpec::Single { provider, name, .. } => {
                assert_eq!(provider, Provider::OpenRouter);
                // The full slug after the first ':' is the model name.
                assert_eq!(name, "google/gemma-4-26b-a4b-it:free");
            },
            _ => panic!("expected Single"),
        }
    }

    #[test]
    fn parse_spec_openrouter_free_model_slug_preserved() {
        // Verify that the ':free' suffix inside the model slug is NOT treated
        // as a second provider/name split — only the first ':' is split on.
        let spec = parse_single_spec("openrouter:meta-llama/llama-3.2-3b-instruct:free")
            .expect("llama free slug must parse");
        match spec {
            ModelSpec::Single { provider, name, .. } => {
                assert_eq!(provider, Provider::OpenRouter);
                assert_eq!(name, "meta-llama/llama-3.2-3b-instruct:free");
            },
            _ => panic!("expected Single"),
        }
    }

    #[test]
    fn resolve_default_is_anthropic() {
        let (spec, is_mock) = resolve_model_spec(&CliFlags::default()).expect("default resolves");
        assert!(!is_mock);
        match spec {
            ModelSpec::Single { provider, .. } => assert_eq!(provider, Provider::Anthropic),
            _ => panic!("expected Single"),
        }
    }

    #[test]
    fn resolve_mock_is_mock() {
        let flags = CliFlags {
            model: Some("mock:canned".into()),
            ..CliFlags::default()
        };
        let (_spec, is_mock) = resolve_model_spec(&flags).expect("mock resolves");
        assert!(is_mock);
    }

    #[test]
    fn resolve_openrouter_is_not_mock() {
        let flags = CliFlags {
            model: Some("openrouter:google/gemma-4-26b-a4b-it:free".into()),
            ..CliFlags::default()
        };
        let (spec, is_mock) = resolve_model_spec(&flags).expect("openrouter resolves");
        assert!(!is_mock, "OpenRouter must not be treated as mock");
        match spec {
            ModelSpec::Single { provider, .. } => assert_eq!(provider, Provider::OpenRouter),
            _ => panic!("expected Single"),
        }
    }

    #[tokio::test]
    async fn build_eval_context_openrouter_missing_key_surfaces_shaped_error() {
        // When OPENROUTER_API_KEY is absent, build_eval_context must fail with
        // a shaped error mentioning the missing key — NOT the old Phase 9 gate.
        // We inject a known-absent env var name by temporarily unsetting it
        // only if it's not set (Edition 2024 makes env::remove_var unsafe;
        // we rely on the key being absent in CI / test isolation).
        if std::env::var("OPENROUTER_API_KEY").is_ok() {
            // Key is present in the test environment — skip: we can't safely
            // unset it under Edition 2024's unsafe constraint.
            return;
        }
        let flags = CliFlags {
            model: Some("openrouter:meta-llama/llama-3.2-3b-instruct:free".into()),
            ..CliFlags::default()
        };
        let err = CliRunnerBuilder::build_eval_context(flags)
            .await
            .expect_err("missing key must error");
        let msg = err.to_string();
        assert!(
            msg.contains("OPENROUTER_API_KEY")
                || msg.contains("missing_api_key")
                || msg.contains("openrouter"),
            "error must reference the missing key, got: {msg}"
        );
        // Must NOT say "Phase 9" — the old gate is gone.
        assert!(
            !msg.contains("Phase 9"),
            "old gate message must be absent, got: {msg}"
        );
    }

    #[tokio::test]
    async fn build_eval_context_mock_returns_mock_handle_variant() {
        let flags = CliFlags {
            model: Some("mock:canned".into()),
            ..CliFlags::default()
        };
        let (handle, _tracker) = CliRunnerBuilder::build_eval_context(flags)
            .await
            .expect("mock context must build");
        assert!(
            matches!(handle, EvalRunnerHandle::Mock(_)),
            "mock model must yield Mock variant"
        );
    }
}
