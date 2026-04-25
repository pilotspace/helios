//! Session IPC commands — streaming pipeline wired in Phase 3.
//!
//! This module provides:
//! - [`test_stream`]: Phase 2 demo command (kept for backwards compatibility)
//! - [`send_message`]: Full streaming pipeline via MockModel (Phase 3 → Phase 5 BYOK)
//! - [`stop_session`]: CancellationToken abort for in-flight sessions
//!
//! # Design
//!
//! `send_message` spawns a streaming loop in the calling tokio task (Tauri
//! commands are already async-dispatched by the Tauri runtime). The loop
//! reads [`helios_core::event::StreamEvent`]s from a [`helios_provider::MockModel`]
//! and converts them to [`crate::events::StudioEvent`] sends on the IPC
//! [`Channel`].
//!
//! The `CancellationToken` from [`crate::app_state::ActiveSession`] is checked
//! via `tokio::select!` so a concurrent `stop_session` call will interrupt the
//! stream within one poll cycle.
//!
//! # Phase note
//!
//! Phase 3 uses `MockModel` with a scripted response. Real API providers
//! (Anthropic, OpenAI) are wired in Phase 5 (BYOK).

use futures::StreamExt;
use tauri::State;
use tauri::ipc::Channel;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::app_state::{ActiveSession, AppState};
use crate::events::StudioEvent;

/// Test streaming command that sends [`StudioEvent`] variants through a channel.
///
/// Sends four events in sequence to prove the `Channel<StudioEvent>` pipeline
/// works end-to-end: two `TokenChunk`, one `AssistantMessage`, one `PhaseComplete`.
/// Kept from Phase 2 for integration test continuity.
///
/// # Errors
///
/// Returns `Err(String)` if the channel send fails (e.g., frontend window closed).
#[tauri::command]
#[specta::specta]
pub async fn test_stream(channel: Channel<StudioEvent>) -> Result<(), String> {
    channel
        .send(StudioEvent::TokenChunk {
            text: "Hello from ".to_string(),
            index: 0,
        })
        .map_err(|e| e.to_string())?;

    channel
        .send(StudioEvent::TokenChunk {
            text: "Helios Studio!".to_string(),
            index: 0,
        })
        .map_err(|e| e.to_string())?;

    channel
        .send(StudioEvent::AssistantMessage {
            message_id: "test-msg-001".to_string(),
            content: "Hello from Helios Studio!".to_string(),
            model: "test-model".to_string(),
        })
        .map_err(|e| e.to_string())?;

    channel
        .send(StudioEvent::PhaseComplete {
            phase: "test".to_string(),
            success: true,
        })
        .map_err(|e| e.to_string())?;

    Ok(())
}

/// Send a user message and stream the assistant response through a [`Channel`].
///
/// # Streaming pipeline
///
/// 1. Creates a [`CancellationToken`] and stores an [`ActiveSession`] in app state.
/// 2. Emits `PhaseStart { phase: "act" }`.
/// 3. Constructs a [`helios_provider::MockModel`] with a scripted echo response
///    (Phase 3 demo — Phase 5 replaces with real provider from BYOK settings).
/// 4. Streams [`helios_core::event::StreamEvent`]s, converting each `TextDelta`
///    to a `TokenChunk` event sent on the channel.
/// 5. After the stream ends (or is cancelled), emits `AssistantMessage` with the
///    accumulated content (if any), then `PhaseComplete`, and clears the session.
///
/// # Cancellation
///
/// `stop_session` calls `CancellationToken::cancel()` on the stored session.
/// The stream loop uses `tokio::select!` to observe cancellation within one poll.
/// On cancel: emits `Error { code: "cancelled" }` and skips `AssistantMessage`.
///
/// # Errors
///
/// Returns `Err(String)` on channel send failure or model stream error.
#[tauri::command]
#[specta::specta]
pub async fn send_message(
    content: String,
    channel: Channel<StudioEvent>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    use helios_core::model::{ModelRequest, ModelSpec, Phase, Provider};
    use helios_core::traits::Model;
    use helios_provider::MockModel;

    let cancel = CancellationToken::new();
    let session_id = Uuid::new_v4().to_string();
    let message_id = Uuid::new_v4().to_string();

    // --- Store active session (T-03-09: prevent concurrent sessions) ----
    {
        let mut active = state.active_session.write().await;
        if active.is_some() {
            return Err("A session is already active".to_string());
        }
        *active = Some(ActiveSession {
            session_id: session_id.clone(),
            cancel: cancel.clone(),
        });
    }

    // Ensure active_session is cleared in all exit paths via a guard pattern.
    // We use a local helper closure called at every return point below.
    let clear_session = {
        let state_ref = state.inner().active_session.clone();
        move || {
            // Spawn a fire-and-forget clear task — avoids async in drop.
            let arc = state_ref.clone();
            tokio::spawn(async move {
                let mut lock = arc.write().await;
                *lock = None;
            });
        }
    };

    // --- Emit PhaseStart ------------------------------------------------
    if let Err(e) = channel.send(StudioEvent::PhaseStart {
        phase: "act".to_string(),
    }) {
        clear_session();
        return Err(e.to_string());
    }

    // --- Build MockModel scripted response (Phase 3 demo) ---------------
    //
    // The response echoes the user's message back with a markdown wrapper
    // and a Rust code block to exercise syntax highlighting. Phase 5 wires
    // real Anthropic / OpenAI providers from BYOK settings.
    let response_text = format!(
        "I received your message:\n\n> {}\n\nHere is a **streaming response** from \
         Helios Studio.\n\n```rust\nfn main() {{\n    println!(\"Hello from Helios!\");\n}}\
         \n```\n\nThis response was generated by MockModel (Phase 3 demo). \
         Real model providers are wired in Phase 5 (BYOK).",
        content
    );

    let model = MockModel::builder().push_text_turn(&response_text).build();

    let req = ModelRequest {
        system: String::new(),
        messages: vec![],
        tools: vec![],
        model_spec: ModelSpec::Single {
            provider: Provider::Mock,
            name: "mock-studio".into(),
            version: None,
        },
        phase: Phase::Act,
        max_tokens: None,
    };

    let stream = match model.stream(req, cancel.clone()).await {
        Ok(s) => s,
        Err(e) => {
            clear_session();
            return Err(e.to_string());
        },
    };

    tokio::pin!(stream);

    // --- Stream events through the IPC channel --------------------------
    //
    // Accumulate text from TextDelta events. A single AssistantMessage is
    // sent AFTER the loop (not inside) to avoid the double-send bug:
    // text_turn always ends with MessageStop, so sending inside the arm
    // AND in the post-loop fallback would emit two AssistantMessage events.
    //
    // Post-loop logic:
    //   - cancelled  → emit Error { code: "cancelled" }, skip AssistantMessage
    //   - otherwise  → emit AssistantMessage if any content accumulated
    let mut accumulated_content = String::new();
    let mut was_cancelled = false;

    loop {
        tokio::select! {
            _ = cancel.cancelled() => {
                was_cancelled = true;
                break;
            }
            event = stream.next() => {
                match event {
                    None => break, // stream ended naturally
                    Some(stream_event) => {
                        use helios_core::event::StreamEvent;
                        match stream_event {
                            StreamEvent::TextDelta { text, index } => {
                                accumulated_content.push_str(&text);
                                // 15 ms inter-token delay simulates realistic
                                // streaming cadence for the Phase 3 demo.
                                tokio::time::sleep(
                                    std::time::Duration::from_millis(15)
                                ).await;
                                if let Err(e) = channel.send(StudioEvent::TokenChunk {
                                    text,
                                    index,
                                }) {
                                    clear_session();
                                    return Err(e.to_string());
                                }
                            }
                            StreamEvent::MessageStop => {
                                // Stream finished cleanly — break to post-loop handling.
                                break;
                            }
                            _ => {
                                // MessageStart, ContentBlockStart, ContentBlockStop,
                                // MessageDelta, etc. — not surfaced to frontend in Phase 3.
                            }
                        }
                    }
                }
            }
        }
    }

    // --- Post-loop: emit terminal events --------------------------------
    if was_cancelled {
        // T-03-09: cancellation path — emit Error, skip AssistantMessage.
        let _ = channel.send(StudioEvent::Error {
            message: "Interrupted".to_string(),
            code: "cancelled".to_string(),
        });
    } else if !accumulated_content.is_empty() {
        // Normal completion — emit the final assembled message.
        if let Err(e) = channel.send(StudioEvent::AssistantMessage {
            message_id: message_id.clone(),
            content: accumulated_content,
            model: "mock-studio".to_string(),
        }) {
            clear_session();
            return Err(e.to_string());
        }
    }

    // Emit PhaseComplete regardless of cancellation so the frontend
    // can always transition out of the streaming state.
    let _ = channel.send(StudioEvent::PhaseComplete {
        phase: "act".to_string(),
        success: !was_cancelled,
    });

    clear_session();
    Ok(())
}

/// Cancel the currently active session.
///
/// Triggers the [`CancellationToken`] stored in [`AppState::active_session`].
/// The `send_message` loop observes the cancellation via `tokio::select!` and
/// emits `StudioEvent::Error { code: "cancelled" }` before exiting.
///
/// `CancellationToken::cancel()` is idempotent — calling this after the stream
/// has already completed is a no-op (T-03-10: accepted risk, no harm).
///
/// # Errors
///
/// Returns `Err(String)` if no session is currently active.
#[tauri::command]
#[specta::specta]
pub async fn stop_session(state: State<'_, AppState>) -> Result<(), String> {
    let active = state.active_session.read().await;
    if let Some(session) = active.as_ref() {
        session.cancel.cancel();
        Ok(())
    } else {
        Err("No active session to stop".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Compile-time check: all commands are annotated correctly.
    /// If this file compiles, Channel<StudioEvent> + #[specta::specta]
    /// are syntactically correct for all commands including Phase 4 additions.
    #[test]
    fn test_session_module_compiles() {}

    /// T-03-09: ActiveSession correctly stores and exposes CancellationToken.
    #[test]
    fn test_active_session_cancel_token_is_propagated() {
        let parent = CancellationToken::new();
        let child = parent.child_token();
        let session = ActiveSession {
            session_id: "test-01".to_string(),
            cancel: child,
        };
        assert!(!session.cancel.is_cancelled());
        parent.cancel();
        assert!(
            session.cancel.is_cancelled(),
            "child token must be cancelled when parent is cancelled"
        );
    }

    /// T-03-10: cancel() is idempotent -- calling it twice does not panic.
    #[test]
    fn test_cancellation_token_is_idempotent() {
        let token = CancellationToken::new();
        token.cancel();
        token.cancel(); // second call must not panic
        assert!(token.is_cancelled());
    }

    /// SessionMetaResponse has the expected fields from a SessionMeta conversion.
    #[test]
    fn test_session_meta_response_from_session_meta() {
        let now = chrono::Utc::now().timestamp_millis();
        let meta = SessionMeta {
            id: "s1".into(),
            title: "Test chat".into(),
            pinned: true,
            created_at: now,
            updated_at: now,
            project_id: Some("proj-1".into()),
            parent_session_id: None,
            titled: false,
            messages: Vec::new(),
        };
        let resp = SessionMetaResponse::from(&meta);
        assert_eq!(resp.id, "s1");
        assert_eq!(resp.title, "Test chat");
        assert!(resp.pinned);
        assert_eq!(resp.project_id.as_deref(), Some("proj-1"));
        assert!(resp.parent_session_id.is_none());
    }

    /// generate_mock_title takes first sentence up to 40 chars.
    #[test]
    fn test_generate_mock_title_short_sentence() {
        let title = generate_mock_title("Hello world.");
        assert_eq!(title, "Hello world");
    }

    /// generate_mock_title truncates at 40 chars with ellipsis.
    #[test]
    fn test_generate_mock_title_long_content() {
        let long = "This is a very long sentence that exceeds forty characters by quite a lot.";
        let title = generate_mock_title(long);
        assert!(title.len() <= 43, "title should be at most 40 chars + '...': {title}");
        assert!(title.ends_with("..."), "long title should end with ellipsis: {title}");
    }

    /// generate_mock_title handles empty input.
    #[test]
    fn test_generate_mock_title_empty() {
        let title = generate_mock_title("");
        assert!(title.is_empty());
    }

    /// generate_mock_title strips newlines.
    #[test]
    fn test_generate_mock_title_strips_newlines() {
        let title = generate_mock_title("Hello\nworld. More text.");
        assert_eq!(title, "Hello world");
    }
}
