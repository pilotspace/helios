//! `helios session <action>` subcommand body.
//!
//! Wave-3 (plan 08-02) implementation:
//!
//! - `list`    — honors `HELIOS_MOCK_SESSIONS` (comma-separated session ids)
//!   for the mock test path. Without the env var, emits an empty list +
//!   `MEM-LIST-01` deferred notice. Real `Lunaris::list_sessions()` wiring
//!   lands in v0.2.0 (`MemoryPort::list_sessions` does not yet exist — see
//!   `08-02-SUMMARY.md §Drifts D-A`).
//! - `show`    — parses the session id, renders a minimal JSON stub
//!   (episode list is empty under the NoopMemory wave-3 path).
//! - `fork`    — D-17 stub: validates id, prints `SESSION-FORK-01` notice.
//! - `delete`  — B-08 stub: validates id, prints `MEM-DELETE-01` notice.
//!   Malformed id → exit 1.

use std::str::FromStr;

use helios_core::error::{HeliosError, HeliosResult, ModelError};
use helios_core::id::SessionId;

use crate::cli::{OutputFormat, SessionCmd};
use crate::runner::CliFlags;

/// Wave-1 stub signature preserved for compat. Forwards to [`run_action`].
pub async fn run(action: SessionCmd) -> HeliosResult<()> {
    run_action(action, CliFlags::default()).await
}

/// Wave-3 entrypoint — dispatches the `SessionCmd` variant to one of
/// [`run_list`] / [`run_show`] / [`run_fork`] / [`run_delete`].
pub async fn run_action(action: SessionCmd, flags: CliFlags) -> HeliosResult<()> {
    match action {
        SessionCmd::List { limit } => run_list(limit, flags).await,
        SessionCmd::Show { id } => run_show(id, flags).await,
        SessionCmd::Fork { id } => run_fork(id).await,
        SessionCmd::Delete { id, yes } => run_delete(id, yes).await,
    }
}

/// List known sessions. Wave-3 mock path reads a comma-separated list of
/// session ids from `HELIOS_MOCK_SESSIONS`; the first `limit` are returned.
pub async fn run_list(limit: u32, flags: CliFlags) -> HeliosResult<()> {
    let mock_env = std::env::var("HELIOS_MOCK_SESSIONS").ok();
    let sessions: Vec<String> = match mock_env {
        Some(csv) if !csv.is_empty() => csv
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .take(limit as usize)
            .map(str::to_owned)
            .collect(),
        _ => Vec::new(),
    };

    let fmt = flags.output_format.unwrap_or(OutputFormat::Json);
    match fmt {
        OutputFormat::Text => {
            if sessions.is_empty() {
                println!("no sessions (MEM-LIST-01 — session listing deferred to v0.2.0)");
            } else {
                for s in &sessions {
                    println!("{s}");
                }
            }
        },
        _ => {
            let note = if sessions.is_empty() {
                "MEM-LIST-01 — session listing deferred to v0.2.0"
            } else {
                ""
            };
            let payload = serde_json::json!({
                "sessions": sessions,
                "note": note,
            });
            println!("{payload}");
        },
    }
    Ok(())
}

/// Show a single session. Wave-3 stub validates the id and renders a
/// minimal JSON payload — the NoopMemory backing yields no episodes under
/// the mock path, so we surface the id + empty transcript with a
/// `MEM-SHOW-01` tracking tag.
pub async fn run_show(id: String, flags: CliFlags) -> HeliosResult<()> {
    let sid = SessionId::from_str(&id)
        .map_err(|e| HeliosError::Model(ModelError(format!("invalid session id {id:?}: {e}"))))?;
    let fmt = flags.output_format.unwrap_or(OutputFormat::Json);
    match fmt {
        OutputFormat::Text => {
            println!(
                "session: {sid}\n(no episodes — MEM-SHOW-01: Lunaris read wiring deferred to v0.2.0)"
            );
        },
        _ => {
            let payload = serde_json::json!({
                "session_id": sid.to_string(),
                "episodes": [],
                "note": "MEM-SHOW-01 — session transcript read deferred to v0.2.0",
            });
            println!("{payload}");
        },
    }
    Ok(())
}

/// Fork stub (D-17). Validates the id, prints the deferred notice, exits 0.
pub async fn run_fork(id: String) -> HeliosResult<()> {
    let _sid = SessionId::from_str(&id)
        .map_err(|e| HeliosError::Model(ModelError(format!("invalid session id {id:?}: {e}"))))?;
    println!("fork is a v0.2.0 feature, tracked as SESSION-FORK-01");
    Ok(())
}

/// Delete stub (B-08). Validates the id, prints the deferred notice, exits 0.
/// Malformed id → exit 1 via returned error.
pub async fn run_delete(id: String, _yes: bool) -> HeliosResult<()> {
    let _sid = SessionId::from_str(&id)
        .map_err(|e| HeliosError::Model(ModelError(format!("invalid session id {id:?}: {e}"))))?;
    println!("session delete is a v0.2.0 feature, tracked as MEM-DELETE-01");
    Ok(())
}
