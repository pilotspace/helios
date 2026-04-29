//! `helios replay --session <id> --as-of <hlc>` subcommand body.
//!
//! Wave-3 (plan 08-02) implementation: reads the scorecard path from
//! the `HELIOS_SCORECARD` env var (Wave 1 clap derive is locked and does
//! not expose `--scorecard`; see 08-02-SUMMARY.md §Drifts
//! D-replay-scorecard-env), parses `<session>` + `<as-of>`, and calls
//! the real `EvalRunner::replay(&path, sid, Some(hlc))` entry point
//! produced by `CliRunnerBuilder::build_eval_context`.

use std::path::PathBuf;
use std::str::FromStr;

use helios_core::error::{HeliosError, HeliosResult, ModelError};
use helios_core::id::{HlcStamp, SessionId};

use crate::cli::OutputFormat;
use crate::runner::{CliFlags, CliRunnerBuilder};

/// Wave-1 stub signature preserved for the existing `main.rs` dispatch.
/// Forwards to [`run_replay`] with an empty [`CliFlags`].
pub async fn run(session: String, as_of: String) -> HeliosResult<()> {
    run_replay(session, as_of, CliFlags::default()).await
}

/// Wave-3 entrypoint. Parses the session id + HLC, resolves the scorecard
/// from `HELIOS_SCORECARD`, and emits a `ReplayReport` JSON on stdout.
///
/// # Errors
///
/// - `HeliosError::Model` when `HELIOS_SCORECARD` is unset, the session id
///   is malformed, the HLC string is malformed, or any error propagates
///   from [`CliRunnerBuilder::build_eval_context`].
/// - `HeliosError::Model` wrapping `EvalError` when the underlying
///   `EvalRunner::replay` call fails (scorecard read / parse / memory
///   lookup).
pub async fn run_replay(session_id: String, as_of: String, flags: CliFlags) -> HeliosResult<()> {
    let scorecard_path = std::env::var("HELIOS_SCORECARD")
        .map(PathBuf::from)
        .map_err(|_| {
            HeliosError::Model(ModelError(
                "HELIOS_SCORECARD env var required (Wave-3 drift — see 08-02-SUMMARY)".into(),
            ))
        })?;

    let sid = SessionId::from_str(&session_id).map_err(|e| {
        HeliosError::Model(ModelError(format!(
            "invalid session id {session_id:?}: {e}"
        )))
    })?;
    let hlc = parse_hlc(&as_of)?;

    let fmt = flags.output_format.unwrap_or(OutputFormat::Json);
    let (handle, _tracker) = CliRunnerBuilder::build_eval_context(flags).await?;
    let report = handle
        .replay(&scorecard_path, sid, Some(hlc))
        .await
        .map_err(|e| HeliosError::Model(ModelError(format!("replay: {e}"))))?;

    match fmt {
        OutputFormat::Text => {
            println!("{}", report.diff_summary);
        },
        _ => {
            let json = serde_json::to_string(&report)
                .map_err(|e| HeliosError::Model(ModelError(format!("replay json: {e}"))))?;
            println!("{json}");
        },
    }
    Ok(())
}

/// Parse `hlc(wall,counter,node)` or `wall,counter,node` into an [`HlcStamp`].
#[allow(clippy::result_large_err)]
fn parse_hlc(s: &str) -> HeliosResult<HlcStamp> {
    let inside = s.strip_prefix("hlc(").and_then(|r| r.strip_suffix(')'));
    let body = inside.unwrap_or(s);
    let parts: Vec<&str> = body.split(',').map(str::trim).collect();
    if parts.len() != 3 {
        return Err(HeliosError::Model(ModelError(format!(
            "invalid hlc {s:?}; expected `hlc(wall,counter,node)`"
        ))));
    }
    let wall: u64 = parts[0]
        .parse()
        .map_err(|e| HeliosError::Model(ModelError(format!("hlc wall: {e}"))))?;
    let counter: u32 = parts[1]
        .parse()
        .map_err(|e| HeliosError::Model(ModelError(format!("hlc counter: {e}"))))?;
    let node: u16 = parts[2]
        .parse()
        .map_err(|e| HeliosError::Model(ModelError(format!("hlc node: {e}"))))?;
    Ok(HlcStamp::from_parts(wall, counter, node))
}

#[cfg(test)]
mod tests {
    use super::parse_hlc;

    #[test]
    fn parse_hlc_accepts_paren_form() {
        let h = parse_hlc("hlc(10,2,3)").expect("parse");
        assert_eq!(h.wall_ms, 10);
        assert_eq!(h.counter, 2);
        assert_eq!(h.node_id, 3);
    }

    #[test]
    fn parse_hlc_accepts_bare_form() {
        let h = parse_hlc("5, 0, 0").expect("parse");
        assert_eq!(h.wall_ms, 5);
    }

    #[test]
    fn parse_hlc_rejects_malformed() {
        assert!(parse_hlc("oops").is_err());
    }
}
