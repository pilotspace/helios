//! Terminal-Bench 2.0 primary benchmark suite — the v0.1.0-alpha ship gate.
//!
//! TB-2 owns task orchestration, Docker setup, timeouts, and verification.
//! Helios is the submitted agent: `tb run` invokes the Python shim at
//! [`DEFAULT_AGENT_SHIM`], which spawns `helios -p` per task. Helios's role
//! here is therefore asymmetric w.r.t. the other [`BenchmarkSuite`] impls —
//! [`TerminalBenchTwo::load_tasks`] returns synthetic rows sized to
//! `--subset` so the scorecard row allocator can preallocate; real task IDs
//! + pass/fail land post-run via [`TerminalBenchTwo::parse_results`].
//!
//! D-18 hard rule: TB-2 submission rules forbid resource / timeout
//! overrides. [`TerminalBenchTwo::build_tb_command`] enforces a conservative
//! whitelist and surfaces any violation via
//! [`EvalError::TB2ForbiddenOverride`].

use std::path::{Path, PathBuf};

use async_trait::async_trait;
use helios_core::model::ModelSpec;
use serde::{Deserialize, Serialize};
use tokio::process::Command;

use super::BenchmarkSuite;
use crate::{BenchmarkTask, Contamination, EvalError, EvalResult, Risk, TaskMetadata, TaskOutcome};

/// Default relative path to the Python agent shim invoked by `tb run`.
/// Resolved relative to the caller's `current_dir()` at build-command
/// assembly time.
pub const DEFAULT_AGENT_SHIM: &str = "crates/helios-eval/tools/tb2-agent-helios.py";

/// `TerminalBenchTwo` — the v0.1.0-alpha primary ship-gate suite.
#[derive(Clone, Debug)]
pub struct TerminalBenchTwo {
    /// Path to the TB-2 agent shim script the upstream `tb run` CLI
    /// invokes per task. Defaults to [`DEFAULT_AGENT_SHIM`].
    pub agent_shim_path: PathBuf,
}

impl Default for TerminalBenchTwo {
    fn default() -> Self {
        Self::new()
    }
}

impl TerminalBenchTwo {
    /// Construct with the default shim path.
    #[must_use]
    pub fn new() -> Self {
        Self {
            agent_shim_path: PathBuf::from(DEFAULT_AGENT_SHIM),
        }
    }

    /// Construct with a caller-supplied shim path (tests).
    #[must_use]
    pub fn with_shim(agent_shim_path: PathBuf) -> Self {
        Self { agent_shim_path }
    }

    /// Build a `tb run ...` [`Command`] honoring the D-18 whitelist.
    ///
    /// # Errors
    ///
    /// - [`EvalError::TB2ForbiddenOverride`] when `flags.forbidden` contains
    ///   any flag outside [`WHITELISTED_FLAGS`]. The upstream CLI surface is
    ///   narrow so the Rust side only needs to validate the flags it emits
    ///   — this guard exists for callers that thread user-supplied flag
    ///   strings through (CLI `--` passthrough hypothesized for v0.2.0).
    pub fn build_tb_command(&self, flags: &Tb2Flags) -> EvalResult<Command> {
        // D-18: reject forbidden flags BEFORE any Command construction so the
        // error surfaces without spawning a subprocess.
        for flag in &flags.forbidden {
            if !is_whitelisted(flag) {
                return Err(EvalError::TB2ForbiddenOverride { flag: flag.clone() });
            }
        }

        let mut cmd = Command::new("tb");
        // `kill_on_drop(true)` matches the `HostExecutor` pattern — if this
        // future is cancelled mid-run, the child `tb` process does not
        // linger.
        cmd.kill_on_drop(true);
        cmd.arg("run");
        cmd.arg("--agent");
        cmd.arg(&self.agent_shim_path);

        if let Some(n) = flags.subset {
            cmd.arg("--n");
            cmd.arg(n.to_string());
        }
        if let Some(dir) = &flags.results_dir {
            cmd.arg("--results-dir");
            cmd.arg(dir);
        }

        // Model selection is forwarded to the shim via env vars (D-13)
        // rather than `tb` CLI flags — the shim reads
        // `HELIOS_TB2_PLANNER` / `HELIOS_TB2_EXECUTOR`. Parsing the
        // `planner:executor` format is the CLI dispatcher's responsibility
        // so this layer stays stateless.
        if let Some((planner, executor)) = &flags.planner_executor {
            cmd.env("HELIOS_TB2_PLANNER", planner);
            cmd.env("HELIOS_TB2_EXECUTOR", executor);
        } else if let Some(single) = &flags.single_model {
            cmd.env("HELIOS_TB2_PLANNER", single);
            cmd.env("HELIOS_TB2_EXECUTOR", single);
        }

        Ok(cmd)
    }

    /// Spawn the `tb run` subprocess and await its termination, returning
    /// any [`EvalError::TB2Subprocess`] on spawn/wait failure.
    ///
    /// # Errors
    ///
    /// - [`EvalError::TB2ForbiddenOverride`] forwarded from
    ///   [`Self::build_tb_command`].
    /// - [`EvalError::TB2Subprocess`] if spawning or waiting fails.
    pub async fn run_subprocess(&self, flags: &Tb2Flags) -> EvalResult<std::process::ExitStatus> {
        let mut cmd = self.build_tb_command(flags)?;
        let status = cmd
            .status()
            .await
            .map_err(|source| EvalError::TB2Subprocess { source })?;
        Ok(status)
    }

    /// Parse every `result.json` under
    /// `<results_root>/tasks/<task_id>/result.json` into
    /// [`Tb2TaskResult`]s.
    ///
    /// D-14 fallback: on individual-file schema drift (missing required
    /// field or type mismatch) the parser returns
    /// [`EvalError::TB2SchemaDrift`]. A missing `tasks/` directory is
    /// surfaced as a plain [`EvalError::Io`] — callers should treat that
    /// as "tb run did not produce output" and fall back to exit-code
    /// inspection.
    ///
    /// # Errors
    ///
    /// - [`EvalError::Io`] when the results directory cannot be read.
    /// - [`EvalError::TB2SchemaDrift`] for any per-task `result.json` that
    ///   fails to parse against the D-14 schema.
    pub fn parse_results(&self, results_root: &Path) -> EvalResult<Vec<Tb2TaskResult>> {
        let tasks_dir = results_root.join("tasks");
        let mut entries: Vec<PathBuf> = Vec::new();
        for entry in std::fs::read_dir(&tasks_dir)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                let result_path = entry.path().join("result.json");
                if result_path.exists() {
                    entries.push(result_path);
                }
            }
        }
        // Stable ordering so callers (and insta snapshots) see deterministic
        // task-row sequencing independent of filesystem enumeration order.
        entries.sort();

        let mut out = Vec::with_capacity(entries.len());
        for path in entries {
            let bytes = std::fs::read(&path)?;
            let raw: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| {
                EvalError::TB2SchemaDrift {
                    path: path.display().to_string(),
                    reason: format!("invalid JSON: {e}"),
                }
            })?;
            let task_id = raw
                .get("task_id")
                .and_then(|v| v.as_str())
                .map(str::to_owned)
                .ok_or_else(|| EvalError::TB2SchemaDrift {
                    path: path.display().to_string(),
                    reason: "missing or non-string field `task_id`".to_owned(),
                })?;
            let passed = raw.get("passed").and_then(|v| v.as_bool()).ok_or_else(|| {
                EvalError::TB2SchemaDrift {
                    path: path.display().to_string(),
                    reason: "missing or non-bool field `passed`".to_owned(),
                }
            })?;
            let duration_s = raw
                .get("duration_s")
                .and_then(serde_json::Value::as_f64)
                .unwrap_or(0.0);
            let image_digest = raw
                .get("image_digest")
                .and_then(|v| v.as_str())
                .map(str::to_owned);
            out.push(Tb2TaskResult {
                task_id,
                passed,
                duration_s,
                image_digest,
            });
        }
        Ok(out)
    }

    /// Synthesize a [`BenchmarkTask`] carrying the pre-run stub metadata
    /// the scorecard pipeline needs. Populated with `expected.tb2_passed`
    /// after [`Self::parse_results`] completes. Used by the CLI dispatcher
    /// — exposed so Task 2 tests can exercise the scoring glue without
    /// spinning up `tb run`.
    #[must_use]
    pub fn synthesize_task(id: &str, passed: bool, image_digest: Option<&str>) -> BenchmarkTask {
        BenchmarkTask {
            id: id.to_owned(),
            input: serde_json::json!({}),
            expected: serde_json::json!({
                "tb2_passed": passed,
                "tb2_image_digest": image_digest,
            }),
            metadata: TaskMetadata {
                suite: "tb2".to_owned(),
                source_revision: None,
                repo_cutoff_date: None,
            },
        }
    }
}

/// Whitelisted `tb run` override flags per D-18.
const WHITELISTED_FLAGS: &[&str] = &[
    "--subset",
    "--n",
    "--model",
    "--output",
    "--two-tier",
    "--single-model",
    "--agent",
    "--results-dir",
];

fn is_whitelisted(flag: &str) -> bool {
    // Normalize `--flag=value` to `--flag` for whitelist lookup.
    let key = flag.split_once('=').map_or(flag, |(k, _)| k);
    WHITELISTED_FLAGS.contains(&key)
}

/// User-supplied flag bundle for [`TerminalBenchTwo::build_tb_command`].
///
/// The CLI dispatcher constructs this from parsed `helios eval tb2` flags;
/// `forbidden` carries any stray flag strings the caller wants validated
/// against the D-18 whitelist (empty in normal operation).
#[derive(Clone, Debug, Default)]
pub struct Tb2Flags {
    /// `tb run --n <N>` — truncate the dataset to the first N tasks.
    pub subset: Option<u32>,
    /// Results directory to pass as `--results-dir <dir>` (tempdir in
    /// normal operation).
    pub results_dir: Option<PathBuf>,
    /// Two-tier planner / executor model names (forwarded as env vars to
    /// the shim). `Some((planner, executor))` wins over
    /// [`Self::single_model`].
    pub planner_executor: Option<(String, String)>,
    /// Single-model spec (forwarded as both planner + executor env vars
    /// for the mock single-tier smoke).
    pub single_model: Option<String>,
    /// Extra flag strings the caller wants validated — any entry not in
    /// [`WHITELISTED_FLAGS`] triggers
    /// [`EvalError::TB2ForbiddenOverride`].
    pub forbidden: Vec<String>,
}

/// One parsed `result.json` entry from the `tb run` results directory.
///
/// Shape pinned to the D-14 upstream schema:
/// `{ task_id, passed, duration_s, agent_output_path?, image_digest? }`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tb2TaskResult {
    /// Task identifier (matches [`BenchmarkTask::id`]).
    pub task_id: String,
    /// Whether the task passed per `tb run`.
    pub passed: bool,
    /// Wall-clock seconds `tb run` reports for this task.
    pub duration_s: f64,
    /// Docker image digest `tb run` records (e.g. `sha256:...`).
    pub image_digest: Option<String>,
}

#[async_trait]
impl BenchmarkSuite for TerminalBenchTwo {
    fn id(&self) -> &'static str {
        "tb2"
    }

    async fn load_tasks(
        &self,
        _root: &Path,
        subset: Option<usize>,
    ) -> EvalResult<Vec<BenchmarkTask>> {
        // TB-2 owns task discovery. Return `subset` synthetic rows so the
        // scorecard row allocator can preallocate; the CLI dispatcher
        // overwrites these with real task IDs + digests post-run via
        // [`Self::parse_results`]. When `subset` is None we return an empty
        // vec — callers must pass a concrete subset when orchestrating
        // through this suite.
        let n = subset.unwrap_or(0);
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            out.push(Self::synthesize_task(
                &format!("tb2-pending-{i}"),
                false,
                None,
            ));
        }
        Ok(out)
    }

    fn score(&self, task: &BenchmarkTask, outcome: &TaskOutcome) -> EvalResult<bool> {
        // The CLI dispatcher constructs a synthetic TaskOutcome from
        // `Tb2TaskResult.passed`; we delegate to that truth-of-record. The
        // upstream `tb run` harness is the authority on pass/fail — no
        // Helios-side signal computation.
        let passed_outcome = matches!(outcome, TaskOutcome::Passed { .. });
        let task_passed = task
            .expected
            .as_object()
            .and_then(|m| m.get("tb2_passed"))
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        Ok(passed_outcome && task_passed)
    }

    fn contamination_risk(&self, _task: &BenchmarkTask, _model: &ModelSpec) -> Contamination {
        // D "Claude's Discretion": TB-2 2.0 dataset landed 2026; post-dates
        // Claude 4.x, Haiku 4.x, GPT-5.x cutoffs. Default to Low with a
        // one-line rationale. If the SEAL leaderboard contamination audit
        // later surfaces tasks with known pre-cutoff provenance, swap this
        // for a per-task classifier.
        Contamination {
            risk: Risk::Low,
            reason: "TB-2 dataset post-dates major model cutoffs".to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{TerminalBenchTwo, Tb2Flags, Tb2TaskResult, WHITELISTED_FLAGS, is_whitelisted};
    use crate::EvalError;

    #[test]
    fn whitelist_accepts_allowed_flags() {
        for f in WHITELISTED_FLAGS {
            assert!(is_whitelisted(f), "{f} must be whitelisted");
        }
        assert!(
            is_whitelisted("--subset=3"),
            "value-form --subset=3 must normalize"
        );
    }

    #[test]
    fn whitelist_rejects_override_flags() {
        for f in ["--timeout", "--memory", "--cpu-quota", "--network-isolate"] {
            assert!(!is_whitelisted(f), "{f} must NOT be whitelisted");
        }
    }

    #[test]
    fn build_tb_command_rejects_forbidden_flag() {
        let suite = TerminalBenchTwo::new();
        let flags = Tb2Flags {
            forbidden: vec!["--timeout".to_owned()],
            ..Tb2Flags::default()
        };
        let err = suite
            .build_tb_command(&flags)
            .expect_err("must reject --timeout");
        match err {
            EvalError::TB2ForbiddenOverride { flag } => {
                assert_eq!(flag, "--timeout");
            },
            other => panic!("wrong variant: {other:?}"),
        }
    }

    #[test]
    fn build_tb_command_accepts_whitelist() {
        let suite = TerminalBenchTwo::new();
        let flags = Tb2Flags {
            subset: Some(3),
            planner_executor: Some(("opus-4.7".into(), "haiku-4.5".into())),
            forbidden: vec!["--subset".to_owned()],
            ..Tb2Flags::default()
        };
        let cmd = suite
            .build_tb_command(&flags)
            .expect("whitelisted flag must succeed");
        // Smoke: the `tb` binary name is what gets spawned.
        assert_eq!(
            cmd.as_std().get_program(),
            std::ffi::OsStr::new("tb"),
            "must spawn tb"
        );
    }

    #[test]
    fn tb2_task_result_roundtrip() {
        let r = Tb2TaskResult {
            task_id: "simple-web-server".to_owned(),
            passed: true,
            duration_s: 42.3,
            image_digest: Some("sha256:abc".to_owned()),
        };
        let j = serde_json::to_string(&r).expect("serialize");
        let back: Tb2TaskResult = serde_json::from_str(&j).expect("deserialize");
        assert_eq!(r, back);
    }
}
