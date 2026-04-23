//! `helios replay --session <id> --as-of <hlc>` subcommand entry point.
//!
//! Wave-1 stub: surface returns a typed "not yet wired" error so `main()`
//! maps it to exit 1. Body lands in Wave 3 (plan 08-02).

use helios_core::error::{HeliosResult, ModelError};

/// Run the `replay` subcommand.
///
/// Wave-1 stub — returns `HeliosError::Model(ModelError("not yet wired — Wave 3"))`.
pub async fn run(session: String, as_of: String) -> HeliosResult<()> {
    Err(ModelError(format!(
        "replay subcommand not yet wired — Wave 3 (plan 08-02): session={session} as_of={as_of}"
    ))
    .into())
}
