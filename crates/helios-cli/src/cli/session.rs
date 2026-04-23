//! `helios session <action>` subcommand entry point.
//!
//! Wave-1 stub: surface returns a typed "not yet wired" error so `main()`
//! maps it to exit 1. Body lands in Wave 3 (plan 08-02).

use helios_core::error::{HeliosResult, ModelError};

use super::SessionCmd;

/// Run the `session` subcommand.
///
/// Wave-1 stub — returns `HeliosError::Model(ModelError("not yet wired — Wave 3"))`.
pub async fn run(action: SessionCmd) -> HeliosResult<()> {
    Err(ModelError(format!(
        "session subcommand not yet wired — Wave 3 (plan 08-02): action={action:?}"
    ))
    .into())
}
