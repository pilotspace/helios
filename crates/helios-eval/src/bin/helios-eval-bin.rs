//! `helios-eval-bin` — thin benchmark harness binary.
//!
//! Parses argv, builds an [`EvalRunner`] wired to the mock engine harness
//! (Phase 7's job is CLI plumbing; Phase 8 swaps in real provider +
//! sandbox), runs the selected suite end-to-end, and emits a
//! [`Scorecard`] to stdout in JSON (default) or Markdown, or writes it to
//! the file paths supplied via `--output` / `--output-md`.
//!
//! # Subcommands
//!
//! - `swe-pro | tau-retail | tau-airline | gaia-l1` — run the named
//!   benchmark suite.
//! - `replay --scorecard PATH --session SID [--as-of HLC]` — read-only
//!   historical diff via `EvalRunner::replay` (EVAL-04).
//!
//! # Flags
//!
//! | Flag | Meaning |
//! |------|---------|
//! | `--subset N` | Load only the first `N` tasks. |
//! | `--two-tier` | Use two-tier model spec (default). |
//! | `--single-model` | Use a single `ModelSpec`. |
//! | `--model SPEC` | Model slug(s). Colon-separated for two-tier (`"planner:executor"`). |
//! | `--provider P` | `anthropic \| openai \| openrouter \| mock` (default `mock`; live providers surface shaped errors on missing env vars). |
//! | `--seed N` | RNG seed. |
//! | `--format FMT` | `json` or `md` — stdout format (default `json`). |
//! | `--output PATH` | Write JSON scorecard to `PATH`. Silences stdout. |
//! | `--output-md PATH` | Write Markdown scorecard to `PATH`. Silences stdout. |
//! | `--strict-no-contamination` | Reject scorecards whose rows report `Risk::High`. |
//! | `--replay PATH` | Load `(seed, ModelSpec)` from a prior scorecard. |
//!
//! # Exit codes
//!
//! - `0` — success.
//! - `1` — runtime error (bad args, IO, parse, engine).
//! - `64` — EX_USAGE (no subcommand).

use std::path::PathBuf;
use std::process::ExitCode;

use helios_core::id::{HlcStamp, SessionId};
use helios_core::model::{ModelSpec, Provider};
use helios_eval::runner::MockEvalRunner;
use helios_eval::suite::{BenchmarkSuite, GaiaLevel1, SweBenchPro, TauBenchAirline, TauBenchRetail};
use helios_eval::Scorecard;

#[tokio::main(flavor = "multi_thread")]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(args).await {
        Ok(()) => ExitCode::from(0),
        Err(e) => {
            eprintln!("helios-eval-bin: {e}");
            ExitCode::from(1)
        },
    }
}

async fn run(args: Vec<String>) -> Result<(), String> {
    if args.is_empty() {
        return Err("usage: helios-eval-bin <suite|replay> [flags]".into());
    }
    let subcommand = args[0].clone();
    let rest = &args[1..];

    if subcommand == "replay" {
        return do_replay(rest).await;
    }

    let opts = parse_flags(rest)?;
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let model_spec = build_model_spec(opts.model.as_deref(), opts.two_tier, &opts.provider)?;
    let workspace_root = std::env::temp_dir().join(format!(
        "helios-eval-bin-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&workspace_root).map_err(|e| format!("workspace_root: {e}"))?;

    let runner = MockEvalRunner::with_mocks_for_bin(model_spec.clone(), opts.seed, workspace_root);

    let scorecard = match subcommand.as_str() {
        "swe-pro" => run_suite(&runner, &SweBenchPro, &fixtures, opts.subset).await?,
        "tau-retail" => run_suite(&runner, &TauBenchRetail, &fixtures, opts.subset).await?,
        "tau-airline" => run_suite(&runner, &TauBenchAirline, &fixtures, opts.subset).await?,
        "gaia-l1" => run_suite(&runner, &GaiaLevel1, &fixtures, opts.subset).await?,
        other => return Err(format!("unknown suite: {other}")),
    };

    let _ = scorecard
        .emit(opts.strict)
        .map_err(|e| format!("emit: {e}"))?;

    // File emissions take precedence — stdout stays quiet when a file path
    // is supplied (D-35 evidence-run convention).
    let mut wrote_file = false;
    if let Some(path) = &opts.output {
        write_json(&scorecard, path)?;
        wrote_file = true;
    }
    if let Some(path) = &opts.output_md {
        write_md(&scorecard, path)?;
        wrote_file = true;
    }
    if !wrote_file {
        match opts.format.as_str() {
            "md" => println!("{}", scorecard.render_markdown()),
            _ => println!(
                "{}",
                scorecard.to_json().map_err(|e| format!("to_json: {e}"))?
            ),
        }
    }
    Ok(())
}

async fn run_suite<S: BenchmarkSuite>(
    runner: &MockEvalRunner,
    suite: &S,
    fixtures_root: &std::path::Path,
    subset: Option<usize>,
) -> Result<Scorecard, String> {
    let tasks = suite
        .load_tasks(fixtures_root, subset)
        .await
        .map_err(|e| format!("load_tasks: {e}"))?;
    runner
        .run_suite(suite, &tasks)
        .await
        .map_err(|e| format!("run_suite: {e}"))
}

fn write_json(sc: &Scorecard, path: &std::path::Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create parent {parent:?}: {e}"))?;
    }
    let json = sc.to_json().map_err(|e| format!("to_json: {e}"))?;
    std::fs::write(path, json).map_err(|e| format!("write {path:?}: {e}"))?;
    Ok(())
}

fn write_md(sc: &Scorecard, path: &std::path::Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create parent {parent:?}: {e}"))?;
    }
    std::fs::write(path, sc.render_markdown()).map_err(|e| format!("write {path:?}: {e}"))?;
    Ok(())
}

async fn do_replay(args: &[String]) -> Result<(), String> {
    // replay --scorecard PATH --session SID [--as-of HLC]
    let mut scorecard_path: Option<PathBuf> = None;
    let mut session: Option<String> = None;
    let mut as_of: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--scorecard" => {
                scorecard_path = Some(PathBuf::from(expect_value(args, i)?));
                i += 2;
            },
            "--session" => {
                session = Some(expect_value(args, i)?.to_owned());
                i += 2;
            },
            "--as-of" => {
                as_of = Some(expect_value(args, i)?.to_owned());
                i += 2;
            },
            other => return Err(format!("unknown replay flag: {other}")),
        }
    }
    let scorecard_path = scorecard_path.ok_or("replay: --scorecard required")?;
    let session_str = session.ok_or("replay: --session required")?;
    let sid: SessionId = session_str
        .parse()
        .map_err(|e| format!("invalid session id {session_str}: {e}"))?;
    let as_of_hlc = match as_of.as_deref() {
        Some(s) => Some(parse_hlc(s)?),
        None => None,
    };

    // Replay is a read-only history diff — build a mock runner with an
    // arbitrary (seed, spec) so we reach the `replay` entry point. The
    // runner's memory port is the NoopMemory from the mock harness, which
    // returns empty as_of results. For an evidence replay, run the binary
    // against a scorecard whose episodes were actually persisted.
    let model_spec = ModelSpec::Single {
        provider: Provider::Mock,
        name: "mock".into(),
        version: None,
    };
    let workspace = std::env::temp_dir();
    let runner = MockEvalRunner::with_mocks_for_bin(model_spec, None, workspace);
    let report = runner
        .replay(&scorecard_path, sid, as_of_hlc)
        .await
        .map_err(|e| format!("replay: {e}"))?;
    let json = serde_json::to_string_pretty(&report)
        .map_err(|e| format!("replay report json: {e}"))?;
    println!("{json}");
    Ok(())
}

fn parse_hlc(s: &str) -> Result<HlcStamp, String> {
    // Accepts either the Display form `hlc(wall,counter,node)` or three
    // comma-separated integers. Kept minimal — Phase 8's CLI can replace
    // with a proper parser.
    let inside = s
        .strip_prefix("hlc(")
        .and_then(|r| r.strip_suffix(')'))
        .unwrap_or(s);
    let parts: Vec<&str> = inside.split(',').map(str::trim).collect();
    if parts.len() != 3 {
        return Err(format!("invalid hlc {s:?}; expected wall,counter,node"));
    }
    let wall: u64 = parts[0].parse().map_err(|e| format!("wall: {e}"))?;
    let counter: u32 = parts[1].parse().map_err(|e| format!("counter: {e}"))?;
    let node: u16 = parts[2].parse().map_err(|e| format!("node: {e}"))?;
    Ok(HlcStamp::from_parts(wall, counter, node))
}

// --- Flag parsing -----------------------------------------------------------

struct Opts {
    subset: Option<usize>,
    two_tier: bool,
    model: Option<String>,
    provider: String,
    seed: Option<u64>,
    format: String,
    output: Option<PathBuf>,
    output_md: Option<PathBuf>,
    strict: bool,
}

fn parse_flags(args: &[String]) -> Result<Opts, String> {
    let mut opts = Opts {
        subset: None,
        two_tier: true,
        model: None,
        provider: "mock".to_owned(),
        seed: None,
        format: "json".to_owned(),
        output: None,
        output_md: None,
        strict: false,
    };
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--subset" => {
                opts.subset = Some(
                    expect_value(args, i)?
                        .parse()
                        .map_err(|e| format!("--subset: {e}"))?,
                );
                i += 2;
            },
            "--two-tier" => {
                opts.two_tier = true;
                i += 1;
            },
            "--single-model" => {
                opts.two_tier = false;
                i += 1;
            },
            "--model" => {
                opts.model = Some(expect_value(args, i)?.to_owned());
                i += 2;
            },
            "--provider" => {
                opts.provider = expect_value(args, i)?.to_owned();
                i += 2;
            },
            "--seed" => {
                opts.seed = Some(
                    expect_value(args, i)?
                        .parse()
                        .map_err(|e| format!("--seed: {e}"))?,
                );
                i += 2;
            },
            "--format" => {
                opts.format = expect_value(args, i)?.to_owned();
                i += 2;
            },
            "--output" => {
                opts.output = Some(PathBuf::from(expect_value(args, i)?));
                i += 2;
            },
            "--output-md" => {
                opts.output_md = Some(PathBuf::from(expect_value(args, i)?));
                i += 2;
            },
            "--strict-no-contamination" => {
                opts.strict = true;
                i += 1;
            },
            "--replay" => {
                // --replay PATH — bind to output for EVAL-06 reconstruction.
                // Today the mock runner path ignores this; Phase 8's CLI
                // will wire `from_scorecard` + fresh-runner-with-replay.
                let _path = expect_value(args, i)?;
                i += 2;
            },
            other => return Err(format!("unknown flag: {other}")),
        }
    }
    Ok(opts)
}

fn expect_value<'a>(args: &'a [String], idx: usize) -> Result<&'a str, String> {
    args.get(idx + 1)
        .map(String::as_str)
        .ok_or_else(|| format!("{} expects a value", args[idx]))
}

fn build_model_spec(
    model: Option<&str>,
    two_tier: bool,
    provider: &str,
) -> Result<ModelSpec, String> {
    let prov = match provider {
        "anthropic" => Provider::Anthropic,
        "openai" => Provider::OpenAI,
        "mock" => Provider::Mock,
        // OpenRouter slugs are plumbed via `Provider::Custom` — the
        // pricing sink's `:free` short-circuit (D-33) matches on the slug
        // suffix regardless of provider variant.
        "openrouter" => Provider::Custom,
        other => return Err(format!("unknown provider: {other}")),
    };
    let slug = model.unwrap_or("mock");
    if two_tier {
        if let Some((planner, executor)) = slug.split_once(':') {
            return Ok(ModelSpec::TwoTier {
                planner: Box::new(ModelSpec::Single {
                    provider: prov,
                    name: planner.to_owned(),
                    version: None,
                }),
                executor: Box::new(ModelSpec::Single {
                    provider: prov,
                    name: executor.to_owned(),
                    version: None,
                }),
            });
        }
        // Fall through to Single when the slug has no `:` — e.g. the
        // mock default doesn't carry a planner:executor pair.
    }
    Ok(ModelSpec::Single {
        provider: prov,
        name: slug.to_owned(),
        version: None,
    })
}
