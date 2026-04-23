//! `TestRunnerVerifier` — default [`Verifier`] impl per Phase 4 CONTEXT §D-08.
//!
//! # Strategy dispatch
//!
//! [`VerifyStrategy`] has three variants:
//!
//! - [`VerifyStrategy::CargoTest`] — `cargo test [--workspace] [-p pkg] [--features csv] [-- test_name]`
//! - [`VerifyStrategy::Pytest`] — `pytest [-k keyword] [path] [extra_args...]`
//! - [`VerifyStrategy::Custom`] — caller-supplied `{cmd, args, env}`; exit-code-based coarse parse.
//!
//! Each invocation flows through [`helios_core::traits::Sandbox::exec`] — no
//! direct `tokio::process::Command` escape hatch (same security invariant as
//! the `Bash` tool, CONTEXT §D-07).
//!
//! # Capture + timeout + excerpt bounds
//!
//! - Combined stdout+stderr capped at [`DEFAULT_CAPTURE_CAP_BYTES`] (8 MB); on
//!   overflow a `"output truncated at 8 MB"` marker lands in
//!   [`VerifyReport::failure_excerpts`] (threat T-04-05-01).
//! - Default [`DEFAULT_TIMEOUT_MS`] wall timeout (120 s). When the sandbox
//!   reports `wall_ms` exceeding the configured timeout, the verifier returns
//!   [`VerifyOutcome::Error`] with `reason = "verify_timeout: Xms"`.
//! - Sandbox-layer errors (backend crash, exec returning `Err`) branch to
//!   [`VerifyOutcome::Error`] with `reason = "sandbox_error: ..."`.
//! - Failure excerpts capped at [`DEFAULT_EXCERPT_CAP`] entries times
//!   [`DEFAULT_EXCERPT_BYTES`] bytes each = 80 KB max feed to the planner
//!   (threat T-04-05-02).
//!
//! # Parser choice: plain-text regex
//!
//! `CargoTest` / Pytest parsers target the stable-rustc / pytest 8.x *plain-text*
//! summary lines (not JSON). Rationale (CONTEXT §D-08): `cargo test
//! --format=json` requires nightly-only `-Z unstable-options`, and `cargo
//! nextest` adds ~5 MB to eval containers. Regex-miss outputs zero counts
//! (threat T-04-05-04) — the planner reads "no tests ran" from a
//! `Pass { passed=0, failed=0 }` report rather than a spurious success.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use futures::StreamExt;
use helios_core::error::HeliosResult;
use helios_core::id::{HlcStamp, VerifyReportId};
use helios_core::plan::PlanStep;
use helios_core::tool::OutputStream;
use helios_core::traits::{Sandbox, SandboxCommand, SandboxEvent, SandboxLimits, Verifier};
use helios_core::verify::{VerifyArtifacts, VerifyOutcome, VerifyReport};
use serde::{Deserialize, Serialize};

pub mod cargo;
pub mod custom;
pub mod pytest;

/// Default cap on combined captured stdout+stderr bytes (8 MB).
pub const DEFAULT_CAPTURE_CAP_BYTES: usize = 8 * 1024 * 1024;
/// Default wall-clock timeout for a verify run (120 s, matches Bash default).
pub const DEFAULT_TIMEOUT_MS: u64 = 120_000;
/// Default max number of failure excerpts forwarded to the planner.
pub const DEFAULT_EXCERPT_CAP: usize = 20;
/// Default byte cap per failure excerpt.
pub const DEFAULT_EXCERPT_BYTES: usize = 4096;
/// Marker string pushed into `failure_excerpts` when capture cap is hit.
pub const TRUNCATED_MARKER: &str = "output truncated at 8 MB";

/// Verify-strategy ADT. Each variant encodes the shape of the command to run
/// plus a strategy-specific plain-text parser selection.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum VerifyStrategy {
    /// `cargo test` with the canonical stable-rustc plain-text parser.
    CargoTest {
        /// Pass `--workspace`.
        #[serde(default)]
        workspace: bool,
        /// `-p <pkg>` when `Some`.
        #[serde(default)]
        package: Option<String>,
        /// Positional test-name filter after `--`.
        #[serde(default)]
        test_name: Option<String>,
        /// `--features a,b,c` when non-empty.
        #[serde(default)]
        features: Vec<String>,
    },
    /// `pytest` with the pytest 8.x plain-text summary parser.
    Pytest {
        /// Positional path (file or directory). `None` = current working dir.
        #[serde(default)]
        path: Option<String>,
        /// `-k <keyword>` filter.
        #[serde(default)]
        keyword: Option<String>,
        /// Additional args appended verbatim.
        #[serde(default)]
        extra_args: Vec<String>,
    },
    /// Caller-supplied command; exit-code-based coarse parse.
    Custom {
        /// Executable name (resolved against the sandbox's `PATH`).
        cmd: String,
        /// Argument vector passed verbatim.
        #[serde(default)]
        args: Vec<String>,
        /// Additional env layered on top of the sandbox default env.
        #[serde(default)]
        env: Vec<(String, String)>,
    },
}

/// Default [`Verifier`] implementation backed by [`Sandbox::exec`].
///
/// Construction through [`TestRunnerVerifier::new`] populates sensible caps;
/// adjust the public fields directly if a caller needs a non-default budget.
pub struct TestRunnerVerifier {
    /// Verify strategy (`CargoTest` / `Pytest` / `Custom`).
    pub strategy: VerifyStrategy,
    /// Sandbox backend the exec flows through.
    pub sandbox: Arc<dyn Sandbox>,
    /// Wall-clock timeout. `Duration::from_millis(DEFAULT_TIMEOUT_MS)` by default.
    pub timeout: Duration,
    /// Max number of failure-excerpt entries forwarded to the planner.
    pub failure_excerpt_cap: usize,
    /// Max bytes per failure excerpt.
    pub failure_excerpt_bytes: usize,
    /// Combined-capture cap (bytes) — defaults to [`DEFAULT_CAPTURE_CAP_BYTES`].
    pub capture_cap_bytes: usize,
}

impl TestRunnerVerifier {
    /// Construct a verifier with default caps + timeout.
    #[must_use]
    pub fn new(strategy: VerifyStrategy, sandbox: Arc<dyn Sandbox>) -> Self {
        Self {
            strategy,
            sandbox,
            timeout: Duration::from_millis(DEFAULT_TIMEOUT_MS),
            failure_excerpt_cap: DEFAULT_EXCERPT_CAP,
            failure_excerpt_bytes: DEFAULT_EXCERPT_BYTES,
            capture_cap_bytes: DEFAULT_CAPTURE_CAP_BYTES,
        }
    }

    /// Translate the current strategy into a [`SandboxCommand`].
    fn build_cmd(&self) -> SandboxCommand {
        match &self.strategy {
            VerifyStrategy::CargoTest {
                workspace,
                package,
                test_name,
                features,
            } => {
                let mut args: Vec<String> = vec!["test".into()];
                if *workspace {
                    args.push("--workspace".into());
                }
                if let Some(p) = package {
                    args.push("-p".into());
                    args.push(p.clone());
                }
                if !features.is_empty() {
                    args.push("--features".into());
                    args.push(features.join(","));
                }
                if let Some(name) = test_name {
                    args.push("--".into());
                    args.push(name.clone());
                }
                SandboxCommand {
                    cmd: "cargo".into(),
                    args,
                    env: vec![],
                    cwd: None,
                }
            },
            VerifyStrategy::Pytest {
                path,
                keyword,
                extra_args,
            } => {
                let mut args: Vec<String> = Vec::new();
                if let Some(k) = keyword {
                    args.push("-k".into());
                    args.push(k.clone());
                }
                if let Some(p) = path {
                    args.push(p.clone());
                }
                for a in extra_args {
                    args.push(a.clone());
                }
                SandboxCommand {
                    cmd: "pytest".into(),
                    args,
                    env: vec![],
                    cwd: None,
                }
            },
            VerifyStrategy::Custom { cmd, args, env } => SandboxCommand {
                cmd: cmd.clone(),
                args: args.clone(),
                env: env.clone(),
                cwd: None,
            },
        }
    }

    /// Drive the sandbox to completion, capping combined stdout+stderr at
    /// [`Self::capture_cap_bytes`]. Returns
    /// `(stdout_bytes, stderr_bytes, exit_code, wall_ms, truncated)`.
    async fn run_to_completion(&self) -> HeliosResult<(Vec<u8>, Vec<u8>, i32, u64, bool)> {
        let cmd = self.build_cmd();
        let limits = SandboxLimits {
            wall_timeout_ms: u64::try_from(self.timeout.as_millis()).unwrap_or(u64::MAX),
            memory_mb: 1024,
        };
        let mut stream = self.sandbox.exec(cmd, limits).await?;
        let mut stdout_bytes: Vec<u8> = Vec::new();
        let mut stderr_bytes: Vec<u8> = Vec::new();
        let mut combined: usize = 0;
        let mut truncated = false;
        let mut exit_code: i32 = 0;
        let mut wall_ms: u64 = 0;
        while let Some(ev) = stream.next().await {
            match ev {
                SandboxEvent::Started => {},
                SandboxEvent::Line { stream: s, text } => {
                    // +1 for a synthetic newline so downstream regex with
                    // `(?m)^...$` anchors work as cargo/pytest expect.
                    let needed = text.len() + 1;
                    if combined + needed > self.capture_cap_bytes {
                        truncated = true;
                        continue;
                    }
                    combined += needed;
                    let dst = match s {
                        OutputStream::Stdout => &mut stdout_bytes,
                        OutputStream::Stderr => &mut stderr_bytes,
                    };
                    dst.extend_from_slice(text.as_bytes());
                    dst.push(b'\n');
                },
                SandboxEvent::Finished {
                    exit_code: e,
                    wall_ms: w,
                } => {
                    exit_code = e;
                    wall_ms = w;
                    break;
                },
            }
        }
        Ok((stdout_bytes, stderr_bytes, exit_code, wall_ms, truncated))
    }
}

#[async_trait]
impl Verifier for TestRunnerVerifier {
    async fn verify(
        &self,
        step: &PlanStep,
        _artifacts: &VerifyArtifacts,
    ) -> HeliosResult<VerifyOutcome> {
        let (stdout_bytes, stderr_bytes, exit_code, wall_ms, truncated) =
            match self.run_to_completion().await {
                Ok(tuple) => tuple,
                Err(e) => {
                    return Ok(VerifyOutcome::Error {
                        reason: format!("sandbox_error: {e}"),
                    });
                },
            };

        // Timeout branch: sandbox reported a wall_ms that exceeds the
        // configured deadline. This handles the "backend didn't enforce
        // wall_timeout_ms" case defensively.
        let timeout_ms = u64::try_from(self.timeout.as_millis()).unwrap_or(u64::MAX);
        if wall_ms > timeout_ms {
            return Ok(VerifyOutcome::Error {
                reason: format!("verify_timeout: {wall_ms} ms (budget {timeout_ms} ms)"),
            });
        }

        let stdout = String::from_utf8_lossy(&stdout_bytes);
        let stderr = String::from_utf8_lossy(&stderr_bytes);

        // Dispatch to strategy-specific parser. Parsers return `ParsedCounts`
        // so `verifier/mod.rs` is the sole author of the VerifyReport envelope
        // (id / step_id / hlc fields).
        let parsed = match &self.strategy {
            VerifyStrategy::CargoTest { .. } => cargo::parse(
                &stdout,
                &stderr,
                self.failure_excerpt_cap,
                self.failure_excerpt_bytes,
            ),
            VerifyStrategy::Pytest { .. } => pytest::parse(
                &stdout,
                &stderr,
                self.failure_excerpt_cap,
                self.failure_excerpt_bytes,
            ),
            VerifyStrategy::Custom { .. } => {
                custom::parse(exit_code, &stderr, self.failure_excerpt_bytes)
            },
        };

        let mut failure_excerpts = parsed.failure_excerpts;
        if truncated {
            failure_excerpts.push(TRUNCATED_MARKER.into());
        }

        let duration_ms = u32::try_from(wall_ms).unwrap_or(u32::MAX);
        let is_custom = matches!(self.strategy, VerifyStrategy::Custom { .. });
        let is_fail = parsed.failed_count > 0 || (is_custom && exit_code != 0);

        let report = VerifyReport {
            id: VerifyReportId::new(),
            step_id: step.id,
            passed: !is_fail,
            passed_count: parsed.passed_count,
            failed_count: parsed.failed_count,
            skipped_count: parsed.skipped_count,
            failure_excerpts,
            duration_ms,
            hlc: HlcStamp::ZERO,
            // Per-test signal extraction (e.g. `pass:tests::foo` /
            // `fail:tests::bar`) requires parser extension; tracked
            // separately. Empty here keeps wire-compat for production
            // verifiers that do not yet emit per-test names.
            signals: Vec::new(),
        };

        Ok(if is_fail {
            VerifyOutcome::Fail(report)
        } else {
            VerifyOutcome::Pass(report)
        })
    }
}

/// Strategy-parser return envelope. Parsers fill the count triple + excerpts;
/// the Verifier composes the full [`VerifyReport`] around it (owning the id /
/// `step_id` / `hlc` fields the parser has no business inventing).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ParsedCounts {
    /// Number of tests that passed.
    pub passed_count: u32,
    /// Number of tests that failed.
    pub failed_count: u32,
    /// Number of tests that were skipped / ignored.
    pub skipped_count: u32,
    /// Failure excerpts (bounded by the caller's cap * bytes).
    pub failure_excerpts: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::MockSandbox;
    use helios_core::id::PlanNodeId;
    use helios_core::plan::{PlanStep, PlanStepStatus};

    fn mk_step() -> PlanStep {
        PlanStep {
            id: PlanNodeId::new(),
            parent: None,
            summary: "verify target".into(),
            detail: None,
            status: PlanStepStatus::InProgress,
        }
    }

    fn mk_artifacts() -> VerifyArtifacts {
        VerifyArtifacts::default()
    }

    #[test]
    fn test_verifier_strategy_enum_serde() {
        let variants = [
            VerifyStrategy::CargoTest {
                workspace: true,
                package: Some("helios-tools".into()),
                test_name: Some("verifier".into()),
                features: vec!["test-util".into()],
            },
            VerifyStrategy::Pytest {
                path: Some("tests/".into()),
                keyword: Some("smoke".into()),
                extra_args: vec!["-x".into()],
            },
            VerifyStrategy::Custom {
                cmd: "make".into(),
                args: vec!["test".into()],
                env: vec![("CI".into(), "1".into())],
            },
        ];
        for v in variants {
            let j = serde_json::to_string(&v).expect("serialize VerifyStrategy");
            let back: VerifyStrategy =
                serde_json::from_str(&j).expect("deserialize VerifyStrategy");
            assert_eq!(v, back);
        }
    }

    #[tokio::test]
    async fn test_verifier_captures_output_up_to_8mb() {
        // Script 9 x 1 MB lines — combined > 8 MB cap. Expect truncation marker.
        let big_line = "x".repeat(1024 * 1024);
        let mut events: Vec<SandboxEvent> = Vec::new();
        for _ in 0..9 {
            events.push(SandboxEvent::Line {
                stream: OutputStream::Stdout,
                text: big_line.clone(),
            });
        }
        events.push(SandboxEvent::Finished {
            exit_code: 0,
            wall_ms: 50,
        });
        let mock = MockSandbox::builder().push_exec(events).build();
        let verifier = TestRunnerVerifier::new(
            VerifyStrategy::Custom {
                cmd: "echo".into(),
                args: vec![],
                env: vec![],
            },
            Arc::new(mock),
        );

        let outcome = verifier
            .verify(&mk_step(), &mk_artifacts())
            .await
            .expect("verify ok");
        let report = match outcome {
            VerifyOutcome::Pass(r) => r,
            other => panic!("expected Pass, got {other:?}"),
        };
        assert!(
            report
                .failure_excerpts
                .iter()
                .any(|e| e == TRUNCATED_MARKER),
            "expected truncation marker among excerpts, got {:?}",
            report.failure_excerpts
        );
    }

    #[tokio::test]
    async fn test_verifier_timeout_branches_to_error() {
        // Sandbox reports wall_ms=200_000 but we set a 100 ms timeout.
        let mock = MockSandbox::builder()
            .push_exec(vec![SandboxEvent::Finished {
                exit_code: 0,
                wall_ms: 200_000,
            }])
            .build();
        let mut verifier = TestRunnerVerifier::new(
            VerifyStrategy::Custom {
                cmd: "sleep".into(),
                args: vec!["600".into()],
                env: vec![],
            },
            Arc::new(mock),
        );
        verifier.timeout = Duration::from_millis(100);

        let outcome = verifier
            .verify(&mk_step(), &mk_artifacts())
            .await
            .expect("verify ok");
        match outcome {
            VerifyOutcome::Error { reason } => {
                assert!(
                    reason.contains("verify_timeout"),
                    "missing verify_timeout prefix: {reason}"
                );
                assert!(
                    reason.contains("200000"),
                    "missing actual wall_ms in reason: {reason}"
                );
            },
            other => panic!("expected Error, got {other:?}"),
        }
    }

    /// Test-only Sandbox that always errors on `exec`.
    struct ExplodingSandbox;

    #[async_trait]
    impl Sandbox for ExplodingSandbox {
        async fn exec(
            &self,
            _cmd: SandboxCommand,
            _limits: SandboxLimits,
        ) -> HeliosResult<futures::stream::BoxStream<'static, SandboxEvent>> {
            Err(helios_core::error::HeliosError::Memory(
                helios_core::error::MemoryError("simulated backend crash".into()),
            ))
        }
        async fn snapshot(&self) -> HeliosResult<helios_core::traits::SnapshotHandle> {
            unimplemented!()
        }
        async fn restore(&self, _h: &helios_core::traits::SnapshotHandle) -> HeliosResult<()> {
            unimplemented!()
        }
    }

    #[tokio::test]
    async fn test_verifier_sandbox_error_branches_to_error() {
        let verifier = TestRunnerVerifier::new(
            VerifyStrategy::Custom {
                cmd: "cargo".into(),
                args: vec!["test".into()],
                env: vec![],
            },
            Arc::new(ExplodingSandbox),
        );
        let outcome = verifier
            .verify(&mk_step(), &mk_artifacts())
            .await
            .expect("verify ok");
        match outcome {
            VerifyOutcome::Error { reason } => {
                assert!(
                    reason.starts_with("sandbox_error:"),
                    "reason must start with sandbox_error prefix: {reason}"
                );
                assert!(
                    reason.contains("simulated backend crash"),
                    "reason must carry underlying error: {reason}"
                );
            },
            other => panic!("expected Error, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn test_verifier_custom_nonzero_exit_is_fail() {
        let mock = MockSandbox::builder()
            .push_exec(vec![
                SandboxEvent::Line {
                    stream: OutputStream::Stderr,
                    text: "compile error: missing trait bound".into(),
                },
                SandboxEvent::Finished {
                    exit_code: 1,
                    wall_ms: 12,
                },
            ])
            .build();
        let verifier = TestRunnerVerifier::new(
            VerifyStrategy::Custom {
                cmd: "cargo".into(),
                args: vec!["check".into()],
                env: vec![],
            },
            Arc::new(mock),
        );
        let outcome = verifier
            .verify(&mk_step(), &mk_artifacts())
            .await
            .expect("verify ok");
        let report = match outcome {
            VerifyOutcome::Fail(r) => r,
            other => panic!("expected Fail, got {other:?}"),
        };
        assert_eq!(report.failed_count, 1);
        assert!(
            report
                .failure_excerpts
                .iter()
                .any(|e| e.contains("compile error")),
            "expected stderr excerpt in failures, got {:?}",
            report.failure_excerpts
        );
    }

    #[test]
    fn test_verifier_build_cmd_cargo_test_wires_flags() {
        let v = TestRunnerVerifier::new(
            VerifyStrategy::CargoTest {
                workspace: true,
                package: Some("helios-tools".into()),
                test_name: Some("verifier".into()),
                features: vec!["test-util".into(), "extra".into()],
            },
            Arc::new(MockSandbox::builder().build()),
        );
        let cmd = v.build_cmd();
        assert_eq!(cmd.cmd, "cargo");
        assert_eq!(cmd.args[0], "test");
        assert!(cmd.args.iter().any(|a| a == "--workspace"));
        assert!(cmd.args.iter().any(|a| a == "-p"));
        assert!(cmd.args.iter().any(|a| a == "helios-tools"));
        assert!(cmd.args.iter().any(|a| a == "--features"));
        assert!(cmd.args.iter().any(|a| a == "test-util,extra"));
        assert!(cmd.args.iter().any(|a| a == "--"));
        assert!(cmd.args.iter().any(|a| a == "verifier"));
    }

    #[test]
    fn test_verifier_build_cmd_pytest_wires_flags() {
        let v = TestRunnerVerifier::new(
            VerifyStrategy::Pytest {
                path: Some("tests/".into()),
                keyword: Some("smoke".into()),
                extra_args: vec!["-x".into()],
            },
            Arc::new(MockSandbox::builder().build()),
        );
        let cmd = v.build_cmd();
        assert_eq!(cmd.cmd, "pytest");
        assert!(cmd.args.iter().any(|a| a == "-k"));
        assert!(cmd.args.iter().any(|a| a == "smoke"));
        assert!(cmd.args.iter().any(|a| a == "tests/"));
        assert!(cmd.args.iter().any(|a| a == "-x"));
    }
}
