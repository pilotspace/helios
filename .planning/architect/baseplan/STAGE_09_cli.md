# STAGE 09 — `helios-cli` Headless Mode

**Paste into Claude Code after Stage 08 is green.**

---

You are the **Principal Rust Engineer** continuing Helios. Stage 08 shipped the agent loop. Now we build the `helios` binary with headless mode. This is the first end-user-visible artifact.

## What exists

- All infrastructure crates (Stages 00-08).
- `helios-engine::run()` that takes a session + prompt and executes the loop.

Read `helios-blueprint.md` §12 (wire protocol) and §20 (latency budget) before planning.

## Your mission for this stage

Build `helios-cli` with:

1. **The `helios` binary** (`cargo install --path crates/helios-cli --bin helios`).
2. **Subcommands**: `helios -p "prompt"` (headless), `helios session list`, `helios session show ID`, `helios session fork ID`, `helios eval`, `helios import claude-code`.
3. **Configuration loading** — HELIOS.md hierarchy, settings.json layering, `.env` files.
4. **NDJSON output** that matches Claude Code's `stream-json` shape (via `helios-wire`).
5. **Import tool** to migrate Claude Code settings.

**TUI (`helios` with no subcommand → interactive mode) is deferred to Stage 10.** For Stage 09, `helios` without args prints a help message.

## Explicit scope

### `crates/helios-cli/Cargo.toml`
Dependencies:
- `clap = { version = "4.5", features = ["derive"] }`
- `tracing-subscriber = { workspace = true }`
- `color-eyre = "0.6"` for nice panic output
- All helios crates except `helios-tui`, `helios-sdk-py`, `helios-sdk-ts`, `helios-cp`

### `crates/helios-cli/src/main.rs`

```rust
use clap::Parser;
use color_eyre::Result;

#[derive(Parser)]
#[command(name = "helios", version, about = "Agent harness — Claude Code class")]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,

    /// Run in headless mode with this prompt
    #[arg(short, long)]
    prompt: Option<String>,

    /// Model to use (default: claude-sonnet-4-5)
    #[arg(long, default_value = "claude-sonnet-4-5")]
    model: String,

    /// Output format for headless mode
    #[arg(long, default_value = "stream-json")]
    output_format: OutputFormat,

    /// Permission mode: default, acceptEdits, plan, bypass, dontAsk
    #[arg(long, default_value = "default")]
    permission_mode: String,

    /// Allowed tools (comma-separated)
    #[arg(long)]
    allowed_tools: Option<String>,

    /// Maximum turns before error
    #[arg(long, default_value = "50")]
    max_turns: u32,

    /// Resume a session by ID
    #[arg(long)]
    resume: Option<String>,

    /// Skip HELIOS.md/hooks/plugins
    #[arg(long)]
    bare: bool,

    /// DANGER: skip all permission prompts (CI only, must be inside a sandbox)
    #[arg(long)]
    dangerously_skip_permissions: bool,
}

#[derive(clap::Subcommand)]
enum Command {
    Session(SessionCmd),
    Eval(EvalCmd),
    Import(ImportCmd),
    Replay(ReplayCmd),     // placeholder; Stage 15
}

#[tokio::main]
async fn main() -> Result<()> {
    color_eyre::install()?;
    setup_tracing()?;
    let cli = Cli::parse();

    match (&cli.command, &cli.prompt) {
        (Some(cmd), _)           => run_subcommand(cmd).await,
        (None, Some(_))          => run_headless(cli).await,
        (None, None)             => print_help_and_exit(),
    }
}
```

### `crates/helios-cli/src/headless.rs`

The heart of Stage 09. Constructs the full `AgentContext` and calls `helios-engine::run()`:

```rust
async fn run_headless(cli: Cli) -> Result<()> {
    // 1. Load config hierarchy
    let config = load_config(&cli).await?;

    // 2. Build the dependencies
    let memory = InMemoryPort::new();   // no Lunaris in Stage 09
    let dispatcher = build_dispatcher(&config)?;  // registers builtins + user tools
    let hooks = CommandHookEngine::from_settings(&config.settings)?;
    let policy = FiveLayerCascade::from_settings(&config.settings)?;
    let sandbox = SandboxFactory::detect(&config.cwd, NetworkPolicy::All).await?;
    let model = build_model(&cli.model, &config)?;
    let sink: Arc<dyn EventSink> = match cli.output_format {
        OutputFormat::StreamJson => Arc::new(StreamJsonSink::new(std::io::stdout())),
        OutputFormat::Json       => Arc::new(BufferedJsonSink::new()),
        OutputFormat::Text       => Arc::new(PrettyTextSink::new()),
    };

    let cancel = CancellationToken::new();
    install_signal_handlers(cancel.clone());

    let ctx = AgentContext {
        model: Arc::new(model),
        dispatch: Arc::new(dispatcher),
        policy: Arc::new(policy),
        hooks: Arc::new(hooks),
        memory: Arc::new(memory),
        sink,
        sandbox: Arc::new(sandbox),
        cancel,
        watchdog: Duration::from_secs(45),
        compact_threshold: 0.80,
        max_turns: cli.max_turns,
    };

    let session = Session::new(SessionId::new(), config.model_spec.clone())
        .with_cwd(config.cwd.clone())
        .with_permission_mode(parse_permission_mode(&cli.permission_mode)?);

    let prompt = cli.prompt.unwrap();
    let finished = helios_engine::run(session, prompt, ctx).await?;

    match cli.output_format {
        OutputFormat::Json => { /* print final buffered JSON */ }
        _ => {}
    }

    Ok(())
}
```

### `crates/helios-cli/src/sinks.rs`

Three `EventSink` impls:

- `StreamJsonSink` — writes NDJSON to stdout using `helios-wire::NdjsonEncoder`. One event per line. For scripting.
- `BufferedJsonSink` — buffers all events, prints one JSON object at the end. For `--output-format json`.
- `PrettyTextSink` — human-friendly terminal output with ANSI colors (use `owo-colors = "4"`). For `--output-format text`.

Each must handle `ask_user()` — headless mode has no UI, so `ask_user()` returns `false` by default (denies the ask) unless `--dangerously-skip-permissions` is set (then returns `true`).

### `crates/helios-cli/src/config.rs`

```rust
pub struct Config {
    pub cwd:          PathBuf,
    pub model_spec:   ModelSpec,
    pub settings:     Settings,
    pub helios_md:    String,  // merged hierarchy
    pub env:          BTreeMap<String, String>,
}

pub async fn load_config(cli: &Cli) -> Result<Config> {
    let cwd = std::env::current_dir()?;

    // Settings layering per Claude Code convention:
    //   /etc/helios/settings.json  (enterprise)
    //   ~/.helios/settings.json    (user)
    //   ./.helios/settings.json    (project)
    //   ./.helios/settings.local.json  (local, gitignored)
    let settings = if cli.bare { Settings::default() } else { load_settings_hierarchy(&cwd).await? };

    // HELIOS.md hierarchy (merged at run time by compose_system, but we surface it for debug)
    let helios_md = if cli.bare { String::new() } else { merge_helios_md(&cwd).await? };

    // Model spec from registry
    let model_spec = ModelSpec::from_str(&cli.model)?;

    // Env from .env files + actual env
    let env = load_env(&cwd)?;

    Ok(Config { cwd, model_spec, settings, helios_md, env })
}
```

### `crates/helios-cli/src/import.rs`

The migration path:

```rust
async fn import_claude_code(source: &Path) -> Result<()> {
    let claude_settings: ClaudeSettings = serde_json::from_reader(File::open(source)?)?;
    let helios_settings = translate_settings(&claude_settings);
    let out = Path::new("./.helios/settings.json");
    tokio::fs::create_dir_all(out.parent().unwrap()).await?;
    tokio::fs::write(out, serde_json::to_string_pretty(&helios_settings)?).await?;
    println!("Imported {} → {}", source.display(), out.display());
    Ok(())
}
```

Support Claude Code's most common fields: `permissions.allow`, `permissions.deny`, `permissions.ask`, `hooks` (with `command` type), `mcpServers` (for Stage 12 — for now just pass through unchanged with a note). Produce warnings for fields we don't yet support (e.g., `mcpServers` in Stage 09).

### `crates/helios-cli/src/session.rs`

```rust
enum SessionCmd {
    List,
    Show { id: String },
    Fork { id: String },     // placeholder; Stage 15
    Delete { id: String },
}

async fn list_sessions() -> Result<()> {
    // Scan ~/.helios/projects/<encoded_cwd>/*.jsonl, print table of id, model, cost, duration
}

async fn show_session(id: &str) -> Result<()> {
    // Parse the JSONL file and pretty-print the transcript
}
```

### `crates/helios-cli/src/eval.rs`

A minimal eval runner — runs a suite of prompts against the loop and reports pass/fail.

```rust
enum EvalCmd {
    Run { suite: String, n: Option<u32> },
}

async fn run_eval(suite: &str, n: Option<u32>) -> Result<()> {
    // For now: read suite YAML from eval-suites/{suite}.yaml with fields
    //   - name: swe-bench-lite
    //     tasks:
    //       - id: task-1
    //         prompt: "..."
    //         expected: "..."   # matcher
    // Run each task, collect results, print summary.
}
```

## Hard constraints

- **`helios -p "..."` with no other flags must work.** Happy-path of the product.
- **`--dangerously-skip-permissions` must only be honored if the effective user is inside a sandbox or container.** Check for `/.dockerenv` or `CONTAINER` env. If not, print a warning and still honor (it's user choice), but log loudly.
- **Ctrl+C must cancel cleanly.** Install a signal handler that triggers `cancel.cancel()`. The loop's `biased select!` picks this up immediately.
- **No panics reach the terminal.** `color_eyre` prints nice error reports; `tracing` logs details.
- **Exit codes:**
  - `0` — session finished EndTurn
  - `1` — runtime error (network, model, file not found)
  - `2` — cancelled by user
  - `3` — policy denied something critical
  - `4` — max turns exceeded

## Out of scope

- TUI mode (interactive `helios` with no args) — Stage 10.
- `helios replay --as-of T` — Stage 15.
- `helios mcp-server` — Stage 12.
- `helios cp up` — control plane stage.
- Shell completion scripts — polish after alpha.
- Windows support for signal handling — `ctrl_c` only; no SIGTERM graceful shutdown on Windows yet.

## Process

1. **ExitPlanMode** with file layout and subcommand plan.
2. Implement `Cli` parsing with clap, then stub every subcommand as "not yet implemented."
3. Implement `run_headless` end-to-end with `MockModel` — the happiest possible path.
4. Build `StreamJsonSink` and test it against captured NDJSON.
5. Implement config loading with tests against fixture directory layouts.
6. Implement `helios session list/show`.
7. Implement `helios import claude-code` with snapshot tests against real Claude Code `settings.json`.
8. Implement `helios eval` last — it's useful but not critical for the alpha.

## Acceptance criteria

```bash
cargo fmt --check
cargo clippy -p helios-cli -- -D warnings
cargo test -p helios-cli --all-features
cargo install --path crates/helios-cli --bin helios --force
helios --version
helios --help
helios -p "write a hello world in python" --model mock:canned-response --output-format stream-json
```

The last command must produce NDJSON on stdout that a downstream consumer can pipe into `jq`.

Plus:

- `helios import claude-code --from tests/fixtures/sample-claude-settings.json` succeeds and produces valid `./.helios/settings.json`.
- `helios session list` produces a table (empty is fine at this stage).
- ≥10 CLI integration tests using `assert_cmd` crate.
- Help output is readable and accurate.

## Handoff to Stage 10

Stage 10 (`helios-tui`) adds the interactive mode. It uses the same `AgentContext` + `run()` but with a `TuiSink` implementing `EventSink` that renders into ratatui. The TUI's entry point is `helios` with no subcommand.

Make sure `helios-cli` is structured so `helios-tui` can depend on it (or on shared code from `helios-cli::config`, `helios-cli::sinks` minus the headless ones). Extract reusable config loading into `helios-cli/src/config.rs` as a library target alongside the binary.

---

**Begin with ExitPlanMode.**
