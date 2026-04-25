//! Tool implementations for the 5 artifact CRUD operations.
//!
//! Each tool implements `helios_core::traits::Tool` and is registered
//! into the `ToolRegistry` by the engine's tool setup. Wave 2 plans
//! (06-02 through 06-05) own the individual tool files.

use futures::stream::{self, BoxStream};
use helios_core::id::ToolCallId;
use helios_core::tool::{ToolEvent, ToolResult};
use serde_json::json;

pub mod create;
pub mod diff;
pub mod get;
pub mod list;
pub mod update;

/// Construct a synthetic `Started` -> `Finished(is_error=true)` stream.
///
/// Mirrors the dispatcher's own `synthetic_error_stream` shape exactly so
/// consumers cannot distinguish whether validation tripped at the dispatcher
/// or inside the tool body.
pub(crate) fn synthetic_error_stream(
    call_id: ToolCallId,
    error: &str,
    detail: &str,
) -> BoxStream<'static, ToolEvent> {
    let events = vec![
        ToolEvent::Started { call_id },
        ToolEvent::Finished {
            call_id,
            result: ToolResult {
                call_id,
                is_error: true,
                output: json!({ "error": error, "detail": detail }),
            },
        },
    ];
    Box::pin(stream::iter(events))
}
