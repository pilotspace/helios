//! clap 4 derive tree for the `helios` binary.
//!
//! Layout is pinned by plan 08-00 (single-writer invariant). Later waves
//! may add helper `fn`s / `impl`s in this file but MUST NOT introduce new
//! fields, variants, or `pub mod` lines (see 08-TASK-GRAPH.md).
//!
//! **Phase 8.5 extension (plan 08-5-02):** The plan authority for
//! phase 8.5 supersedes the phase-8 single-writer pin where TB-2 is
//! concerned — the `Tb2` variant on `Commands` is mandated by D-16 +
//! plan 08-5-02 Task 2 (the variant ships the primary ship-gate
//! CLI surface). Future phases MUST NOT treat this relaxation as a
//! blanket license; only the TB-2 variant is allowed in this file.

use clap::{Parser, Subcommand, ValueEnum};

pub mod eval;
pub mod mcp;
pub mod replay;
pub mod session;

/// Top-level CLI.
#[derive(Parser, Debug)]
#[command(
    name = "helios",
    version = env!("CARGO_PKG_VERSION"),
    about = "Memory-first Rust agent harness",
    propagate_version = true,
    arg_required_else_help = false,
)]
pub struct Cli {
    /// Headless one-shot prompt. Mutually exclusive with subcommands —
    /// enforced at dispatch time (clap's subcommand groups cannot be
    /// named in `conflicts_with` under the derive API, so `main()` /
    /// dispatch surfaces the typed error).
    #[arg(short = 'p', long = "prompt", value_name = "PROMPT")]
    pub prompt: Option<String>,

    /// Stream format (default: stream-json on non-TTY, text on TTY).
    #[arg(long, value_enum)]
    pub output_format: Option<OutputFormat>,

    /// Skip settings.json AND .env (parity with claude-code `--bare`).
    #[arg(long)]
    pub bare: bool,

    /// Replace `TerminalBypassConsent` with `StaticAllow` — DANGEROUS.
    #[arg(long)]
    pub dangerously_skip_permissions: bool,

    /// Single model (mutually exclusive with `--planner` / `--executor`).
    #[arg(long, conflicts_with_all = ["planner", "executor"])]
    pub model: Option<String>,

    /// Planner tier of a two-tier model (requires `--executor`).
    #[arg(long, requires = "executor")]
    pub planner: Option<String>,

    /// Executor tier of a two-tier model (requires `--planner`).
    #[arg(long, requires = "planner")]
    pub executor: Option<String>,

    /// Debug: print composed HELIOS.md and exit 0.
    #[arg(long)]
    pub debug_helios_md: bool,

    /// Motion mode for the TUI — `full` (default) or `reduced` for users
    /// with low vestibular tolerance / CI. Falls back to `HELIOS_MOTION`.
    #[arg(long, value_enum, env = "HELIOS_MOTION")]
    pub motion: Option<MotionFlag>,

    /// Extra-padding "cozy" TUI density for long sessions.
    #[arg(long, env = "HELIOS_COZY")]
    pub cozy: bool,

    /// Colorblind-safe palette (swaps copper→fog on the red/green axis).
    #[arg(long, env = "HELIOS_COLORBLIND")]
    pub colorblind: bool,

    /// Contrast mode — `normal` (default) or `high`.
    #[arg(long, value_enum, env = "HELIOS_CONTRAST")]
    pub contrast: Option<ContrastFlag>,

    /// Subcommand (mutually exclusive with `-p`).
    #[command(subcommand)]
    pub command: Option<Commands>,
}

/// `--motion` flag values.
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotionFlag {
    /// Full animation (default).
    Full,
    /// Reduced motion — every pattern locks to frame 0.
    Reduced,
}

/// `--contrast` flag values.
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContrastFlag {
    /// Normal palette.
    Normal,
    /// High-contrast overrides for mid-luminance grays.
    High,
}

/// Top-level subcommands.
#[derive(Subcommand, Debug)]
pub enum Commands {
    /// Run a benchmark suite (swe-pro | tau-bench | gaia | all).
    Eval {
        /// Suite identifier (e.g. `swe-pro`, `tau-bench`, `gaia`). The
        /// special value `all` dispatches into the Phase-8.5 ship-gate
        /// aggregator (`run_all_benchmarks`).
        suite: String,
        /// Limit the number of instances for a smoke subset.
        #[arg(long)]
        subset: Option<u32>,
        /// RNG seed for deterministic subset selection.
        #[arg(long)]
        seed: Option<u64>,
        /// Output format for the scorecard emitter. `text` / `md` renders
        /// the D-27 ship-gate markdown; `json` emits the raw
        /// [`helios_eval::AlphaShipGateReport`] JSON.
        #[arg(long, value_parser = parse_eval_output_format)]
        output: Option<OutputFormat>,
    },

    /// Read-only historical replay via `MemoryPort::as_of`.
    Replay {
        /// Session identifier to replay.
        #[arg(long)]
        session: String,
        /// HLC timestamp to read `as_of`.
        #[arg(long)]
        as_of: String,
    },

    /// Session management subcommands.
    Session {
        /// Session action.
        #[command(subcommand)]
        action: SessionCmd,
    },

    /// MCP (Model Context Protocol) server management.
    Mcp {
        /// MCP action.
        #[command(subcommand)]
        action: McpCmd,
    },

    /// Emit a shell completion script to stdout.
    Completion {
        /// Target shell.
        shell: clap_complete::Shell,
    },

    /// Run the Terminal-Bench 2.0 primary ship-gate suite (plan 08-5-02,
    /// D-16). Shells out to the upstream `tb run` CLI via
    /// `TerminalBenchTwo::build_tb_command`; rejects any flag outside
    /// the D-18 whitelist at dispatch time.
    Tb2 {
        /// `tb run --n <N>` — truncate the dataset to the first N tasks.
        #[arg(long)]
        subset: Option<u32>,
        /// Model spec — `planner:executor` for two-tier (default) or a
        /// single model name when paired with `--single-model`.
        #[arg(long)]
        model: Option<String>,
        /// Output format for the scorecard emitter.
        #[arg(long, value_enum)]
        output: Option<OutputFormat>,
        /// Route the run through a two-tier planner/executor composition
        /// (default).
        #[arg(long, default_value_t = true)]
        two_tier: bool,
        /// Route the run through a single-model composition (mutually
        /// informative with `--two-tier`; the last one set wins, matching
        /// clap's default override semantics).
        #[arg(long)]
        single_model: bool,
    },

    /// Run the full v0.1.0-alpha ship-gate gauntlet (plan 08-5-04, D-28):
    /// TB-2 primary + SWE-Pro secondary + τ-Retail / τ-Airline / GAIA-L1
    /// reporting + PerfCollector + ChaosCollector, composed into a single
    /// [`helios_eval::AlphaShipGateReport`] and emitted as markdown
    /// (default) or JSON.
    All {
        /// Per-suite subset cap — passed to each suite's `load_tasks`.
        #[arg(long)]
        subset: Option<u32>,
        /// RNG seed for deterministic subset selection.
        #[arg(long)]
        seed: Option<u64>,
        /// Output format (default: md).
        #[arg(long, value_enum)]
        output: Option<OutputFormat>,
        /// Model spec (single model; or `planner:executor` when paired
        /// with `--two-tier`).
        #[arg(long)]
        model: Option<String>,
        /// Route through two-tier composition (default).
        #[arg(long, default_value_t = true)]
        two_tier: bool,
    },
}

/// `helios mcp <action>` subcommands.
#[derive(Subcommand, Debug)]
pub enum McpCmd {
    /// List configured MCP servers with tool count + connection status.
    List,
    /// Append a new MCP server to the project-local settings file.
    Add {
        /// Server name.
        name: String,
        /// Stdio command (mutually exclusive with --http).
        #[arg(long, conflicts_with = "http", num_args = 1..)]
        stdio: Option<Vec<String>>,
        /// HTTP endpoint URL (mutually exclusive with --stdio).
        #[arg(long, conflicts_with = "stdio")]
        http: Option<String>,
    },
    /// Remove a configured MCP server from the project-local settings file.
    Remove {
        /// Server name.
        name: String,
    },
    /// Connect, list tools, then disconnect — print a summary.
    Test {
        /// Server name.
        name: String,
    },
}

/// `helios session <action>` subcommands.
#[derive(Subcommand, Debug)]
pub enum SessionCmd {
    /// List known sessions.
    List {
        /// Maximum number of sessions to list.
        #[arg(long, default_value_t = 20)]
        limit: u32,
    },
    /// Show a session by id.
    Show {
        /// Session identifier.
        id: String,
    },
    /// Fork a session (D-17 — stub through v0.1.0-alpha).
    Fork {
        /// Session identifier to fork.
        id: String,
    },
    /// Delete a session.
    Delete {
        /// Session identifier to delete.
        id: String,
        /// Skip the confirmation prompt.
        #[arg(short = 'y', long)]
        yes: bool,
    },
}

/// Parse `--output` for `eval`: accepts the standard [`OutputFormat`]
/// values plus `md` (alias for `text`) so the plan-08-5-04 acceptance
/// criterion `helios eval all --output md` works verbatim.
fn parse_eval_output_format(s: &str) -> Result<OutputFormat, String> {
    match s.to_ascii_lowercase().as_str() {
        "md" | "text" => Ok(OutputFormat::Text),
        "json" => Ok(OutputFormat::Json),
        "stream-json" | "streamjson" | "ndjson" => Ok(OutputFormat::StreamJson),
        other => Err(format!(
            "invalid --output value {other:?} (expected md|text|json|stream-json)"
        )),
    }
}

/// Stream output formats the binary supports.
#[derive(Copy, Clone, Debug, Eq, PartialEq, ValueEnum)]
pub enum OutputFormat {
    /// NDJSON lines wrapping `AgentEvent` (default headless).
    StreamJson,
    /// Single JSON object summarising the final state.
    Json,
    /// Human-readable pretty text (default TTY).
    Text,
}

#[cfg(test)]
mod tests {
    use super::{Cli, Commands, OutputFormat, SessionCmd};
    use clap::{CommandFactory, Parser};

    #[test]
    fn cli_command_builds() {
        // Smoke: clap derive compiles and `command()` is callable.
        let _ = Cli::command();
    }

    #[test]
    fn parses_prompt_flag() {
        let cli = Cli::try_parse_from(["helios", "-p", "hello"]).expect("parse -p");
        assert_eq!(cli.prompt.as_deref(), Some("hello"));
        assert!(cli.command.is_none());
    }

    #[test]
    fn parses_session_subcommand() {
        let cli = Cli::try_parse_from(["helios", "session", "list", "--limit", "5"])
            .expect("parse session list");
        match cli.command {
            Some(Commands::Session {
                action: SessionCmd::List { limit },
            }) => assert_eq!(limit, 5),
            other => panic!("unexpected parse: {other:?}"),
        }
    }

    #[test]
    fn output_format_value_enum_accepts_text() {
        let cli = Cli::try_parse_from(["helios", "--output-format", "text", "-p", "hi"])
            .expect("parse text");
        assert_eq!(cli.output_format, Some(OutputFormat::Text));
    }

    #[test]
    fn prompt_and_subcommand_both_parse() {
        // clap's derive cannot conflict `-p` with a subcommand group name;
        // dispatch-time check lives in `main()`. Smoke: parse succeeds
        // and populates both fields; `main()`'s dispatch will prefer the
        // `-p` branch over the subcommand.
        let cli = Cli::try_parse_from(["helios", "-p", "hi", "session", "list"])
            .expect("parse should succeed — conflict is dispatch-time");
        assert_eq!(cli.prompt.as_deref(), Some("hi"));
        assert!(cli.command.is_some());
    }
}
