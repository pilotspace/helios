//! Session IPC commands — streaming demo for Phase 2.
//!
//! This module demonstrates the [`tauri::ipc::Channel`]`<`[`StudioEvent`]`>`
//! streaming pipeline. The `test_stream` command sends a fixed sequence of
//! events to prove the Channel works end-to-end before Phase 3 adds real
//! session management.
//!
//! Real session commands (start_session, stop_session, resume_session) are
//! implemented in Phase 3 (Chat Composer).

use tauri::ipc::Channel;

use crate::events::StudioEvent;

/// Test streaming command that sends [`StudioEvent`] variants through a channel.
///
/// Sends four events in sequence to prove the `Channel<StudioEvent>` pipeline
/// works end-to-end: two `TokenChunk`, one `AssistantMessage`, one `PhaseComplete`.
/// This command is replaced with real session streaming in Phase 3.
///
/// # Errors
///
/// Returns `Err(String)` if the channel send fails (e.g., frontend window closed).
#[tauri::command]
#[specta::specta]
pub async fn test_stream(channel: Channel<StudioEvent>) -> Result<(), String> {
    // Send first token chunk
    channel
        .send(StudioEvent::TokenChunk {
            text: "Hello from ".to_string(),
            index: 0,
        })
        .map_err(|e| e.to_string())?;

    // Send second token chunk
    channel
        .send(StudioEvent::TokenChunk {
            text: "Helios Studio!".to_string(),
            index: 0,
        })
        .map_err(|e| e.to_string())?;

    // Send accumulated assistant message
    channel
        .send(StudioEvent::AssistantMessage {
            message_id: "test-msg-001".to_string(),
            content: "Hello from Helios Studio!".to_string(),
            model: "test-model".to_string(),
        })
        .map_err(|e| e.to_string())?;

    // Send phase completion signal
    channel
        .send(StudioEvent::PhaseComplete {
            phase: "test".to_string(),
            success: true,
        })
        .map_err(|e| e.to_string())?;

    Ok(())
}

#[cfg(test)]
mod tests {
    /// Compile-time check: test_stream is annotated correctly.
    #[test]
    fn test_session_module_compiles() {
        // If this file compiles, Channel<StudioEvent> + #[specta::specta]
        // are syntactically correct.
    }
}
