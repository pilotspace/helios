//! `helios eval <suite>` subcommand entry point.
//!
//! Wave-1 stub: surface returns a typed "not yet wired" error so `main()`
//! maps it to exit 1. Body lands in Wave 3 (plan 08-02).

use helios_core::error::{HeliosResult, ModelError};

/// Run the `eval` subcommand.
///
/// Wave-1 stub — returns `HeliosError::Model(ModelError("not yet wired — Wave 3"))`.
#[allow(clippy::needless_pass_by_value)]
pub async fn run(suite: String, _subset: Option<u32>, _seed: Option<u64>) -> HeliosResult<()> {
    Err(ModelError(format!(
        "eval subcommand not yet wired — Wave 3 (plan 08-02): requested suite {suite}"
    ))
    .into())
}
