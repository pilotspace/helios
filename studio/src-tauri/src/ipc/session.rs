//! Session IPC commands -- streaming pipeline + lifecycle management.
//!
//! This module provides:
//! - [`test_stream`]: Phase 2 demo command (kept for backwards compatibility)
//! - [`send_message`]: Full streaming pipeline via MockModel (Phase 3 -> Phase 5 BYOK)
//! - [`stop_session`]: CancellationToken abort for in-flight sessions
//! - [`list_sessions`]: List all session metadata for sidebar display
//! - [`create_session`]: Create a new empty session
//! - [`resume_session`]: Resume a session, returning stored messages
//! - [`fork_session`]: Fork a session from a parent turn
//! - [`rename_session`]: Rename a session title
//! - [`delete_session`]: Delete a session
//! - [`pin_session`]: Toggle pin status on a session
//!
//! # Design
//!
//! `send_message` spawns a streaming loop in the calling tokio task (Tauri
//! commands are already async-dispatched by the Tauri runtime). The loop
//! reads [`helios_core::event::StreamEvent`]s from a resolved BYOK model
//! (via [`crate::services::model_config::resolve_model`]) wrapped in a
//! [`crate::services::resilience::ResilientModelWrapper`], and converts
//! them to [`crate::events::StudioEvent`] sends on the IPC [`Channel`].
//! Resilience events (rate limit, circuit breaker) are forwarded inline.
//!
//! The `CancellationToken` from [`crate::app_state::ActiveSession`] is checked
//! via `tokio::select!` so a concurrent `stop_session` call will interrupt the
//! stream within one poll cycle.
//!
//! # Phase note
//!
//! Phase 5 resolves real models from BYOK configuration via
//! [`crate::services::model_config::resolve_model`]. Falls back to
//! `MockModel` if no providers are configured (dev mode).
//! Auto-titling uses `generate_mock_title` in Phase 4; real
//! model-based titling is a future enhancement.

use futures::StreamExt;
use serde::{Deserialize, Serialize};
use tauri::State;
use tauri::ipc::Channel;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use helios_core::traits::Dispatcher as _;

use crate::app_state::{ActiveSession, AppState, SessionMeta, StoredMessage};
use crate::events::StudioEvent;
use crate::services::export::{ExportFormat, ExportResult, SessionExporter};

/// Session metadata response for frontend consumption.
/// Excludes internal fields (messages, titled) that the frontend doesn't need.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct SessionMetaResponse {
    /// Session identifier.
    pub id: String,
    /// Display title.
    pub title: String,
    /// Whether pinned to sidebar top.
    pub pinned: bool,
    /// Unix timestamp (ms) when created.
    pub created_at: i64,
    /// Unix timestamp (ms) when last updated.
    pub updated_at: i64,
    /// Project this session belongs to.
    pub project_id: Option<String>,
    /// Parent session ID if forked.
    pub parent_session_id: Option<String>,
}

impl From<&SessionMeta> for SessionMetaResponse {
    fn from(meta: &SessionMeta) -> Self {
        Self {
            id: meta.id.clone(),
            title: meta.title.clone(),
            pinned: meta.pinned,
            created_at: meta.created_at,
            updated_at: meta.updated_at,
            project_id: meta.project_id.clone(),
            parent_session_id: meta.parent_session_id.clone(),
        }
    }
}

// ---------------------------------------------------------------------------
// Session lifecycle IPC commands (Phase 4)
// ---------------------------------------------------------------------------

/// List all sessions for sidebar display.
///
/// Returns `Vec<SessionMetaResponse>` sorted by most recent `updated_at`.
///
/// # Errors
///
/// Returns `Err(String)` on internal state error (should not happen).
#[tauri::command]
#[specta::specta]
pub async fn list_sessions(state: State<'_, AppState>) -> Result<Vec<SessionMetaResponse>, String> {
    let sessions = state.sessions.read().await;
    let mut list: Vec<SessionMetaResponse> = sessions
        .list()
        .iter()
        .map(SessionMetaResponse::from)
        .collect();
    // Sort by updated_at descending (most recent first) for sidebar display
    list.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    Ok(list)
}

/// Create a new empty session.
///
/// # Errors
///
/// Returns `Err(String)` on internal state error.
#[tauri::command]
#[specta::specta]
pub async fn create_session(
    project_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<SessionMetaResponse, String> {
    let meta = {
        let mut sessions = state.sessions.write().await;
        sessions.create(project_id)
    }; // write lock dropped before spawning I/O
    let resp = SessionMetaResponse::from(&meta);
    spawn_save(std::sync::Arc::clone(&state.persistence), meta);
    Ok(resp)
}

/// Resume a session by id, returning all stored messages.
///
/// Returns `Vec<StoredMessage>` directly as the IPC result (not streamed
/// through channel events). The channel is used only for the `SessionResumed`
/// lifecycle event signal.
///
/// # Errors
///
/// Returns `Err(String)` if the session does not exist.
#[tauri::command]
#[specta::specta]
pub async fn resume_session(
    session_id: String,
    channel: Channel<StudioEvent>,
    state: State<'_, AppState>,
) -> Result<Vec<StoredMessage>, String> {
    let sessions = state.sessions.read().await;
    let session = sessions
        .get(&session_id)
        .ok_or_else(|| format!("Session not found: {session_id}"))?;

    let messages = session.messages.clone();
    let message_count = messages.len() as u32;
    let recap = generate_session_recap(&messages);

    // Emit SessionResumed lifecycle event through the channel only
    let _ = channel.send(StudioEvent::SessionResumed {
        session_id,
        message_count,
        recap,
    });

    Ok(messages)
}

/// Update sibling IDs for messages after a regeneration.
///
/// This syncs the frontend's branch structure to backend storage so it persists
/// across session switches.
///
/// # Errors
///
/// Returns `Err(String)` if the session does not exist.
#[tauri::command]
#[specta::specta]
pub async fn update_message_siblings(
    session_id: String,
    updates: Vec<(String, Vec<String>)>, // (message_id, sibling_ids)
    state: State<'_, AppState>,
) -> Result<(), String> {
    let snapshot = {
        let mut sessions = state.sessions.write().await;
        let session = sessions
            .get_mut(&session_id)
            .ok_or_else(|| format!("Session not found: {session_id}"))?;

        for (msg_id, sibling_ids) in updates {
            if let Some(msg) = session.messages.iter_mut().find(|m| m.id == msg_id) {
                msg.sibling_ids = Some(sibling_ids);
            }
        }
        session.updated_at = chrono::Utc::now().timestamp_millis();
        session.clone()
    };
    spawn_save(std::sync::Arc::clone(&state.persistence), snapshot);
    Ok(())
}

/// Fork a session from a parent, creating a new branch at the given turn index.
///
/// # Errors
///
/// Returns `Err(String)` if the parent session does not exist.
#[tauri::command]
#[specta::specta]
pub async fn fork_session(
    session_id: String,
    from_turn_index: u32,
    state: State<'_, AppState>,
) -> Result<SessionMetaResponse, String> {
    let meta = {
        let mut sessions = state.sessions.write().await;
        sessions
            .fork(&session_id, from_turn_index as usize)
            .ok_or_else(|| format!("Parent session not found: {session_id}"))?
    }; // write lock dropped before spawning I/O
    let resp = SessionMetaResponse::from(&meta);
    spawn_save(std::sync::Arc::clone(&state.persistence), meta);
    Ok(resp)
}

/// Rename a session by id.
///
/// # Errors
///
/// Returns `Err(String)` if the session does not exist.
#[tauri::command]
#[specta::specta]
pub async fn rename_session(
    session_id: String,
    title: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let snapshot = {
        let mut sessions = state.sessions.write().await;
        let session = sessions
            .get_mut(&session_id)
            .ok_or_else(|| format!("Session not found: {session_id}"))?;
        session.title = title;
        session.updated_at = chrono::Utc::now().timestamp_millis();
        session.clone()
    }; // write lock dropped before spawning I/O
    spawn_save(std::sync::Arc::clone(&state.persistence), snapshot);
    Ok(())
}

/// Delete a session by id.
///
/// # Errors
///
/// Returns `Err(String)` if the session does not exist.
#[tauri::command]
#[specta::specta]
pub async fn delete_session(session_id: String, state: State<'_, AppState>) -> Result<(), String> {
    {
        let mut sessions = state.sessions.write().await;
        sessions
            .remove(&session_id)
            .ok_or_else(|| format!("Session not found: {session_id}"))?;
    } // write lock dropped before spawning I/O
    spawn_delete(std::sync::Arc::clone(&state.persistence), session_id);
    Ok(())
}

/// Toggle pin status on a session.
///
/// # Errors
///
/// Returns `Err(String)` if the session does not exist.
#[tauri::command]
#[specta::specta]
pub async fn pin_session(session_id: String, state: State<'_, AppState>) -> Result<(), String> {
    let snapshot = {
        let mut sessions = state.sessions.write().await;
        let session = sessions
            .get_mut(&session_id)
            .ok_or_else(|| format!("Session not found: {session_id}"))?;
        session.pinned = !session.pinned;
        session.updated_at = chrono::Utc::now().timestamp_millis();
        session.clone()
    }; // write lock dropped before spawning I/O
    spawn_save(std::sync::Arc::clone(&state.persistence), snapshot);
    Ok(())
}

// ---------------------------------------------------------------------------
// Existing Phase 2/3 commands
// ---------------------------------------------------------------------------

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
/// 2. Stores user message in SessionManager for resume/titling.
/// 3. Emits `PhaseStart { phase: "act" }`.
/// 4. Constructs a [`helios_provider::MockModel`] with a scripted echo response.
/// 5. Streams [`helios_core::event::StreamEvent`]s, converting each `TextDelta`
///    to a `TokenChunk` event sent on the channel.
/// 6. After the stream ends, stores assistant message, checks auto-titling trigger,
///    emits `AssistantMessage` + `PhaseComplete`, and clears the session.
///
/// # Auto-titling (CHAT-14)
///
/// After storing the assistant message, checks cumulative user input across all
/// messages in the session. If `total_user_chars / 4 >= 50` (200+ chars), spawns
/// a detached task to generate a mock title from the assistant response content
/// and emit `SessionTitled`. Fires at most once per session (`titled` flag).
///
/// # Cancellation
///
/// `stop_session` calls `CancellationToken::cancel()` on the stored session.
/// The stream loop uses `tokio::select!` to observe cancellation within one poll.
///
/// # Errors
///
/// Returns `Err(String)` on channel send failure or model stream error.
#[tauri::command]
#[specta::specta]
pub async fn send_message(
    content: String,
    session_id: Option<String>,
    model_id: Option<String>,
    custom_instructions: Option<String>,
    is_regeneration: Option<bool>,
    channel: Channel<StudioEvent>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    use helios_core::model::{ModelRequest, ModelSpec, Phase};
    use helios_core::traits::Model;

    use crate::services::model_config::resolve_model;
    use crate::services::resilience::ResilienceEvent;

    let cancel = CancellationToken::new();
    let session_id = session_id.unwrap_or_else(|| Uuid::new_v4().to_string());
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

    // Ensure active_session is cleared in all exit paths.
    // Note: We use a macro-style helper instead of spawning to avoid race conditions
    // where regeneration happens before the spawned clear task completes.
    let active_session_arc = state.inner().active_session.clone();
    macro_rules! clear_session {
        () => {{
            let mut lock = active_session_arc.write().await;
            *lock = None;
        }};
    }

    // --- Store user message in SessionManager for resume/titling ---------
    // Skip storing user message when regenerating (avoids duplicate user entries)
    let skip_user_msg = is_regeneration.unwrap_or(false);
    let user_msg_snapshot = {
        let mut sessions = state.sessions.write().await;
        // Create session in SessionManager if not yet tracked (Phase 3 send_message
        // creates session_id locally; Phase 4 promotes it to SessionManager).
        if sessions.get(&session_id).is_none() {
            let now = chrono::Utc::now().timestamp_millis();
            let meta = SessionMeta {
                id: session_id.clone(),
                title: "New chat".to_string(),
                pinned: false,
                created_at: now,
                updated_at: now,
                project_id: None,
                parent_session_id: None,
                titled: false,
                messages: Vec::new(),
            };
            sessions.insert(meta);
        }
        if let Some(session) = sessions.get_mut(&session_id) {
            if !skip_user_msg {
                session.messages.push(StoredMessage {
                    id: Uuid::new_v4().to_string(),
                    role: "user".to_string(),
                    content: content.clone(),
                    model: None,
                    created_at: chrono::Utc::now().timestamp_millis(),
                    parent_id: None,
                    sibling_ids: None,
                });
            }
            Some(session.clone())
        } else {
            None
        }
    }; // write lock dropped before spawning I/O
    if let Some(snapshot) = user_msg_snapshot {
        spawn_save(std::sync::Arc::clone(&state.persistence), snapshot);
    }

    // --- Emit PhaseStart ------------------------------------------------
    if let Err(e) = channel.send(StudioEvent::PhaseStart {
        phase: "act".to_string(),
    }) {
        clear_session!();
        return Err(e.to_string());
    }

    // --- Resolve model from BYOK config (Phase 5) -----------------------
    let model = {
        let config = state.models.read().await;
        resolve_model(&config, &state.keychain, model_id.as_deref())?
    };

    // Subscribe to resilience events for forwarding to the frontend
    let mut events_rx = model.events_rx();

    // Extract the model name for the AssistantMessage event
    let model_name = match model.spec() {
        ModelSpec::Single { name, .. } => name.clone(),
        ModelSpec::TwoTier { planner, .. } => format!("{:?}", planner),
    };

    // --- Plan mode instruction injection (AGT-02) -----------------------
    // Read permission_mode from AgentServices (std::sync::RwLock: read, clone, drop).
    // Must not hold guard across any .await point.
    let mut system_instruction = {
        let mode = state
            .agent_services
            .permission_mode
            .read()
            .map_err(|e| format!("Permission mode lock poisoned: {e}"))?
            .clone();
        build_mode_system_instruction(&mode).unwrap_or_default()
    };

    // --- Custom instructions from frontend settings -----------------------
    if let Some(instructions) = &custom_instructions {
        if !instructions.is_empty() {
            if !system_instruction.is_empty() {
                system_instruction.push_str("\n\n");
            }
            system_instruction.push_str(instructions);
        }
    }

    // --- Memory auto-recall (GAP-B2: thesis-critical) --------------------
    // Query MemoryPort for entries relevant to the user's message and inject
    // recalled context into the system instruction. Emits MemoryRecalled so
    // the frontend renders CitationChips with bi-temporal tooltips.
    {
        let is_incognito = {
            let sessions = state.incognito_sessions.read().await;
            sessions.contains(&session_id)
        };
        let project_id = {
            let sessions = state.sessions.read().await;
            sessions.get(&session_id).and_then(|s| s.project_id.clone())
        };
        let memory_port = {
            let svc = state.memory_service.read().await;
            svc.arc_port()
        };
        let recall =
            recall_memories_for_context(memory_port, &content, project_id.as_deref(), is_incognito)
                .await;
        if !recall.system_context.is_empty() {
            system_instruction.push_str(&recall.system_context);
            let _ = channel.send(StudioEvent::MemoryRecalled {
                hits: recall.citation_hits,
            });
        }
    }

    // --- Build conversation history from stored messages ------------------
    let mut messages = {
        use helios_core::model::{ContentBlock, Message, Role};
        let sessions = state.sessions.read().await;
        sessions
            .get(&session_id)
            .map(|s| {
                s.messages
                    .iter()
                    .map(|m| Message {
                        role: match m.role.as_str() {
                            "assistant" => Role::Assistant,
                            "tool" => Role::Tool,
                            _ => Role::User,
                        },
                        content: vec![ContentBlock::Text {
                            text: m.content.clone(),
                        }],
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    };

    // --- Context window compaction (best-effort, no LLM call) --------------
    // Compacts older messages into a summary when the conversation history
    // exceeds ~80 000 tokens (320 000 chars).  No-op for short conversations.
    compact_messages_if_needed(&mut messages);

    // --- Register tool schemas so the model can use tools ------------------
    let tool_registry = std::sync::Arc::new(helios_tools::ToolRegistry::with_defaults(true));
    let tool_schemas: Vec<helios_core::tool::ToolSchema> = tool_registry.all_schemas();
    let tool_dispatcher = helios_tools::ToolDispatcher::new(tool_registry);

    let mut req = ModelRequest {
        system: system_instruction,
        messages,
        tools: tool_schemas,
        model_spec: model.spec().clone(),
        phase: Phase::Act,
        max_tokens: None,
    };

    // --- Multi-turn agent loop with tool dispatch -----------------------
    // The outer loop handles tool-use continuations: stream → collect tool
    // calls → dispatch → build continuation request → stream again.
    // Max MAX_TOOL_TURNS iterations to prevent infinite loops.
    const MAX_TOOL_TURNS: u32 = 10;
    let mut accumulated_content = String::new();
    let mut was_cancelled = false;

    for _turn in 0..MAX_TOOL_TURNS {
        let stream = match model.stream(req.clone(), cancel.clone()).await {
            Ok(s) => s,
            Err(e) => {
                clear_session!();
                return Err(e.to_string());
            },
        };

        tokio::pin!(stream);

        // Per-turn accumulators — keyed by content-block index.
        // `tool_use_starts` captures (tool_use_id, name) per block index.
        // `tool_input_json` accumulates InputJsonDelta fragments per block index.
        let mut tool_use_starts: std::collections::HashMap<
            u32,
            (helios_core::id::ToolCallId, String),
        > = std::collections::HashMap::new();
        let mut tool_input_json: std::collections::HashMap<u32, String> =
            std::collections::HashMap::new();
        let mut stop_reason: Option<helios_core::model::StopReason> = None;
        // Content blocks accumulated for the assistant message in the conversation
        // history (text + tool_use blocks).
        let mut assistant_blocks: Vec<helios_core::model::ContentBlock> = Vec::new();
        let mut turn_text = String::new();

        // T13: ChunkCoalescer — batch TokenChunk events within a 16ms window
        // into a single TokenBatch for ≥40fps rendering without per-chunk IPC.
        let mut coalescer = crate::events::bridge::ChunkCoalescer::new();
        let mut flush_interval =
            tokio::time::interval(std::time::Duration::from_millis(16));
        // Consume the first tick immediately (interval fires on creation).
        flush_interval.tick().await;

        // --- Inner stream loop for one model turn ----------------------
        loop {
            tokio::select! {
                _ = cancel.cancelled() => {
                    was_cancelled = true;
                    break;
                }
                // Flush coalesced chunks every 16ms (≥40fps).
                _ = flush_interval.tick() => {
                    if let Some(batch) = coalescer.flush() {
                        let _ = channel.send(batch);
                    }
                }
                // Forward resilience events (rate limit, circuit breaker) to frontend
                Ok(()) = events_rx.changed() => {
                    if let Some(ev) = events_rx.borrow_and_update().clone() {
                        let studio_ev = match ev {
                            ResilienceEvent::RateLimited { retry_after_ms } => {
                                StudioEvent::RateLimited { retry_after_ms }
                            },
                            ResilienceEvent::CircuitOpened { probe_in } => {
                                StudioEvent::CircuitState {
                                    provider: model_name.clone(),
                                    state: "open".to_string(),
                                    fallback: None,
                                    probe_in_ms: Some(probe_in.as_millis() as u64),
                                }
                            },
                            ResilienceEvent::CircuitRecovered => {
                                StudioEvent::CircuitState {
                                    provider: model_name.clone(),
                                    state: "recovered".to_string(),
                                    fallback: None,
                                    probe_in_ms: None,
                                }
                            },
                            ResilienceEvent::FallingBack { from, to } => {
                                StudioEvent::CircuitState {
                                    provider: from,
                                    state: "open".to_string(),
                                    fallback: Some(to),
                                    probe_in_ms: None,
                                }
                            },
                            ResilienceEvent::RetryAttempt { .. } => {
                                // Retry attempts are internal; not surfaced to frontend
                                continue;
                            },
                        };
                        let _ = channel.send(studio_ev);
                    }
                }
                event = stream.next() => {
                    match event {
                        None => break,
                        Some(stream_event) => {
                            use helios_core::event::StreamEvent;
                            match stream_event {
                                StreamEvent::TextDelta { text, index: _ } => {
                                    accumulated_content.push_str(&text);
                                    turn_text.push_str(&text);
                                    // Push into coalescer; the 16ms interval
                                    // arm above will flush as TokenBatch.
                                    coalescer.push(&text);
                                }
                                StreamEvent::ToolUseStart { index, tool_use_id, name } => {
                                    // ToolDispatch is emitted later in the dispatch loop
                                    // with parsed input_preview — not here (avoids duplicate
                                    // events per call_id).
                                    tool_use_starts.insert(index, (tool_use_id, name));
                                    tool_input_json.entry(index).or_default();
                                }
                                StreamEvent::InputJsonDelta { index, json } => {
                                    tool_input_json.entry(index).or_default().push_str(&json);
                                }
                                StreamEvent::ContentBlockStop { index } => {
                                    // Finalise a tool-use content block when the block closes.
                                    if let Some((tool_use_id, name)) = tool_use_starts.get(&index) {
                                        let raw_json = tool_input_json.remove(&index).unwrap_or_default();
                                        let input: serde_json::Value = serde_json::from_str(&raw_json)
                                            .unwrap_or(serde_json::Value::Object(serde_json::Map::new()));
                                        assistant_blocks.push(helios_core::model::ContentBlock::ToolUse {
                                            id: *tool_use_id,
                                            name: name.clone(),
                                            input,
                                        });
                                    }
                                }
                                StreamEvent::MessageDelta { stop_reason: sr, .. } => {
                                    if sr.is_some() {
                                        stop_reason = sr;
                                    }
                                }
                                StreamEvent::MessageStop => {
                                    break;
                                }
                                _ => {
                                    // MessageStart, ContentBlockStart, ThinkingDelta,
                                    // ReasoningDelta, Ping, Error — not acted on here.
                                }
                            }
                        }
                    }
                }
            }
        }

        // T13: Flush any remaining coalesced chunks after stream ends.
        if let Some(batch) = coalescer.flush() {
            let _ = channel.send(batch);
        }

        // Prepend accumulated text as a Text content block if non-empty.
        if !turn_text.is_empty() {
            assistant_blocks.insert(
                0,
                helios_core::model::ContentBlock::Text { text: turn_text },
            );
        }

        // If cancelled or not a tool-use stop reason, break the outer loop.
        if was_cancelled || stop_reason != Some(helios_core::model::StopReason::ToolUse) {
            break;
        }

        // --- Dispatch tool calls and build continuation request ---------
        // Early-out if cancellation arrived between inner stream end and here.
        if cancel.is_cancelled() {
            was_cancelled = true;
            break;
        }

        // Collect pending tool calls from the assistant's tool_use blocks.
        let pending_tool_calls: Vec<helios_core::tool::ToolCall> = assistant_blocks
            .iter()
            .filter_map(|block| {
                if let helios_core::model::ContentBlock::ToolUse { id, name, input } = block {
                    Some(helios_core::tool::ToolCall {
                        id: *id,
                        name: name.clone(),
                        input: input.clone(),
                    })
                } else {
                    None
                }
            })
            .collect();

        if pending_tool_calls.is_empty() {
            break;
        }

        // Build a minimal ToolCtx for dispatching tools in the studio context.
        // TODO: build real ToolCtx with scratchpad + sandbox once Studio wires
        // Phase 5 AgentContext. Currently only Read (filesystem fallback) and
        // Bash (when sandbox is None it runs locally with a WARN) will work;
        // Write/Edit/Grep will fail with is_error=true which flows back to the
        // model correctly.
        let cwd = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("/tmp"));
        let tool_ctx = helios_core::tool::ToolCtx::for_test(
            helios_core::tool::SessionSnapshot {
                id: helios_core::id::SessionId::new(),
                cwd: cwd.clone(),
                permission_mode: helios_core::permission::PermissionMode::BypassPermissions,
                depth: 0,
            },
            cancel.clone(),
        );

        // Dispatch each tool call and collect results.
        let mut tool_result_blocks: Vec<helios_core::model::ContentBlock> = Vec::new();
        for call in &pending_tool_calls {
            // Forward ToolDispatch with input preview to frontend
            let input_preview: String = call.input.to_string().chars().take(200).collect();
            let _ = channel.send(StudioEvent::ToolDispatch {
                call_id: call.id.to_string(),
                tool_name: call.name.clone(),
                input_preview,
            });

            // Dispatch via ToolDispatcher (returns BoxStream<ToolEvent>)
            let mut tool_ctx_for_call = tool_ctx.clone();
            tool_ctx_for_call.cwd = cwd.clone();
            let tool_result: helios_core::tool::ToolResult = match tool_dispatcher
                .dispatch(call.clone(), tool_ctx_for_call)
                .await
            {
                Ok(tool_stream) => {
                    tokio::pin!(tool_stream);
                    let mut result: Option<helios_core::tool::ToolResult> = None;
                    while let Some(tool_event) = StreamExt::next(&mut tool_stream).await {
                        match tool_event {
                            helios_core::tool::ToolEvent::Finished { result: r, .. } => {
                                result = Some(r);
                            },
                            _ => {
                                // Started, Progress, Output — could forward to frontend
                            },
                        }
                    }
                    result.unwrap_or_else(|| helios_core::tool::ToolResult {
                        call_id: call.id,
                        is_error: true,
                        output: serde_json::json!({ "error": "tool stream ended without result" }),
                    })
                },
                Err(e) => {
                    let err_msg: String = e.to_string();
                    helios_core::tool::ToolResult {
                        call_id: call.id,
                        is_error: true,
                        output: serde_json::json!({ "error": err_msg }),
                    }
                },
            };

            // Forward ToolResult to frontend
            let summary: String = tool_result.output.to_string().chars().take(500).collect();
            let _ = channel.send(StudioEvent::ToolResult {
                call_id: tool_result.call_id.to_string(),
                success: !tool_result.is_error,
                summary,
            });

            tool_result_blocks.push(helios_core::model::ContentBlock::ToolResult {
                tool_use_id: tool_result.call_id,
                content: tool_result.output.to_string(),
                is_error: tool_result.is_error,
            });
        }

        // Build continuation: append assistant message (with tool_use blocks)
        // and a user message with tool_result blocks to the conversation.
        use helios_core::model::{Message, Role};
        req.messages.push(Message {
            role: Role::Assistant,
            content: assistant_blocks,
        });
        req.messages.push(Message {
            role: Role::User,
            content: tool_result_blocks,
        });
    }

    // --- Post-loop: emit terminal events --------------------------------
    if was_cancelled {
        let _ = channel.send(StudioEvent::Error {
            message: "Interrupted".to_string(),
            code: "cancelled".to_string(),
        });
    } else if !accumulated_content.is_empty()
        && let Err(e) = channel.send(StudioEvent::AssistantMessage {
            message_id: message_id.clone(),
            content: accumulated_content.clone(),
            model: model_name.clone(),
        })
    {
        clear_session!();
        return Err(e.to_string());
    }

    // --- Store assistant message in SessionManager ----------------------
    let assistant_msg_snapshot = {
        let mut sessions = state.sessions.write().await;
        if let Some(session) = sessions.get_mut(&session_id) {
            session.messages.push(StoredMessage {
                id: message_id.clone(),
                role: "assistant".to_string(),
                content: accumulated_content.clone(),
                model: Some(model_name.clone()),
                created_at: chrono::Utc::now().timestamp_millis(),
                parent_id: None,
                sibling_ids: None,
            });
            session.updated_at = chrono::Utc::now().timestamp_millis();
            Some(session.clone())
        } else {
            None
        }
    }; // write lock dropped before spawning I/O
    if let Some(snapshot) = assistant_msg_snapshot {
        spawn_save(std::sync::Arc::clone(&state.persistence), snapshot);
    }

    // --- Auto-titling: CHAT-14 trigger on cumulative user input tokens ---
    // Trigger: sum of all user message chars / 4 >= 50 tokens (>= 200 chars).
    // Never use first user message as title. Title is derived from assistant
    // response content. Uses MockModel in Phase 4; real provider in Phase 5.
    if !was_cancelled {
        let sessions_arc = state.inner().sessions.clone();
        let persistence_arc = std::sync::Arc::clone(&state.persistence);
        let sid = session_id.clone();
        let content_preview = accumulated_content.chars().take(200).collect::<String>();
        let channel_clone = channel.clone();
        tokio::spawn(async move {
            let titled_snapshot = {
                let mut sessions = sessions_arc.write().await;
                if let Some(session) = sessions.get_mut(&sid)
                    && !session.titled
                {
                    // Calculate cumulative user input token approximation
                    let user_chars: usize = session
                        .messages
                        .iter()
                        .filter(|m| m.role == "user")
                        .map(|m| m.content.len())
                        .sum();
                    if user_chars / 4 >= 50 {
                        let title = generate_mock_title(&content_preview);
                        session.title = title.clone();
                        session.titled = true;
                        session.updated_at = chrono::Utc::now().timestamp_millis();
                        let _ = channel_clone.send(StudioEvent::SessionTitled {
                            session_id: sid,
                            title,
                        });
                        Some(session.clone())
                    } else {
                        None
                    }
                } else {
                    None
                }
            }; // write lock dropped before spawning I/O
            if let Some(snapshot) = titled_snapshot {
                spawn_save(persistence_arc, snapshot);
            }
        });
    }

    // Emit PhaseComplete regardless of cancellation
    let _ = channel.send(StudioEvent::PhaseComplete {
        phase: "act".to_string(),
        success: !was_cancelled,
    });

    clear_session!();
    Ok(())
}

/// Cancel the currently active session.
///
/// Triggers the [`CancellationToken`] stored in [`AppState::active_session`].
/// `CancellationToken::cancel()` is idempotent -- calling this after the stream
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

// ---------------------------------------------------------------------------
// Export IPC command (Plan 12-02, SET-07)
// ---------------------------------------------------------------------------

/// Core export logic: look up session in manager, run exporter.
///
/// Extracted for testability without Tauri runtime dependency.
///
/// # Errors
///
/// Returns `Err(String)` if `session_id` is not found in `manager`.
pub(crate) fn export_session_from_manager(
    manager: &crate::app_state::SessionManager,
    session_id: &str,
    format: ExportFormat,
) -> Result<ExportResult, String> {
    let session = manager
        .get(session_id)
        .ok_or_else(|| format!("Session not found: {session_id}"))?;
    let messages = session.messages.clone();
    Ok(SessionExporter::export(session, &messages, format))
}

/// Export a session as Markdown or JSON, returning the formatted content string.
///
/// The frontend receives the [`ExportResult`] and uses `tauri-plugin-dialog` +
/// `tauri-plugin-fs` to save to disk or write to clipboard (Plan 12-08).
///
/// # Errors
///
/// Returns `Err(String)` if the session does not exist in the session manager.
#[tauri::command]
#[specta::specta]
pub async fn session_export(
    session_id: String,
    format: ExportFormat,
    state: State<'_, AppState>,
) -> Result<ExportResult, String> {
    let sessions = state.sessions.read().await;
    export_session_from_manager(&sessions, &session_id, format)
}

// ---------------------------------------------------------------------------
// Persistence helpers
// ---------------------------------------------------------------------------

/// Spawn a background task that persists `session` to disk.
///
/// Fetches the [`SessionPersistence`] handle from the `OnceCell`. If
/// persistence has not been initialised yet (unit tests, or startup race),
/// the call is a silent no-op — the caller never blocks.
///
/// This function must be called **after** releasing the `sessions` write
/// guard, satisfying the repo-wide `await_holding_lock = "deny"` rule.
fn spawn_save(
    persistence_cell: std::sync::Arc<
        tokio::sync::OnceCell<std::sync::Arc<crate::services::persistence::SessionPersistence>>,
    >,
    session: crate::app_state::SessionMeta,
) {
    if let Some(p) = persistence_cell.get().cloned() {
        tokio::spawn(async move {
            if let Err(e) = p.save_session(&session).await {
                tracing::warn!(
                    target: "helios-studio::persistence",
                    session_id = %session.id,
                    "background save failed: {e}"
                );
            }
        });
    }
}

/// Spawn a background task that deletes a session file from disk.
///
/// Same no-op behaviour as [`spawn_save`] when persistence is uninitialised.
fn spawn_delete(
    persistence_cell: std::sync::Arc<
        tokio::sync::OnceCell<std::sync::Arc<crate::services::persistence::SessionPersistence>>,
    >,
    session_id: String,
) {
    if let Some(p) = persistence_cell.get().cloned() {
        tokio::spawn(async move {
            if let Err(e) = p.delete_session(&session_id).await {
                tracing::warn!(
                    target: "helios-studio::persistence",
                    session_id = %session_id,
                    "background delete failed: {e}"
                );
            }
        });
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Build a system instruction for the given permission mode.
///
/// Returns `Some(instruction)` for `"plan"` and `"accept-edits"` modes,
/// or `None` for `"normal"` (no injection needed).
///
/// This is a pure function extracted for testability (W-4 fix).
pub(crate) fn build_mode_system_instruction(mode: &str) -> Option<String> {
    match mode {
        "plan" => Some(
            "IMPORTANT: You are in Plan mode. Before taking any action, you MUST first \
             create a markdown artifact containing your step-by-step plan. Use the \
             ArtifactCreate tool with kind='markdown' and title='Plan: [task summary]'. \
             Present the plan and wait for the user's approval before executing any steps. \
             Do not execute tools other than ArtifactCreate until the plan is approved."
                .to_string(),
        ),
        "accept-edits" => Some(
            "You are in Accept-edits mode. Proceed with the plan. For each write \
             operation, briefly describe what you are about to do before executing."
                .to_string(),
        ),
        _ => None, // "normal" or any unknown mode: no injection
    }
}

/// Compact conversation history if the approximate token count exceeds 80 000 tokens.
///
/// # Algorithm
///
/// 1. Count approximate tokens: sum of all char lengths across every `ContentBlock` / 4.
/// 2. If total ≤ 80 000 tokens (≤ 320 000 chars) or `messages.len() ≤ 20` → no-op.
/// 3. Otherwise replace `messages[..len-20]` with a single synthetic `Role::User`
///    summary message, keeping the last 20 messages intact.
/// 4. After compaction, if the first kept message (now at index 1) is `Role::User`,
///    drop it to maintain Anthropic's required role-alternation invariant (User → Assistant
///    → User …). This avoids a consecutive-User rejection from the API.
///
/// This is a best-effort safeguard for long sessions — no LLM call, no async.
///
/// # Logging
///
/// Logs at `info!` level (target: `"helios-studio::compact"`) when compaction fires so
/// the operator can see threshold crossings in structured logs.
pub(crate) fn compact_messages_if_needed(messages: &mut Vec<helios_core::model::Message>) {
    use helios_core::model::{ContentBlock, Message, Role};

    const CHAR_THRESHOLD: usize = 320_000; // 80 000 tokens × 4 chars/token
    const KEEP_LAST: usize = 20;

    // Count approximate chars across all content blocks.
    let total_chars: usize = messages
        .iter()
        .flat_map(|m| &m.content)
        .map(|block| {
            match block {
                ContentBlock::Text { text } => text.len(),
                ContentBlock::ToolUse { input, .. } => input.to_string().len(),
                ContentBlock::ToolResult { content, .. } => content.len(),
                // Any future variants: 0 (conservative, won't over-compact).
                _ => 0,
            }
        })
        .sum();

    if total_chars <= CHAR_THRESHOLD || messages.len() <= KEEP_LAST {
        return;
    }

    let original_len = messages.len();
    let compact_count = original_len - KEEP_LAST;

    // Build a human-readable summary from the compacted messages.
    // Each message contributes up to 80 chars of its first text block.
    let mut summary_parts: Vec<String> = Vec::with_capacity(compact_count);
    for msg in messages.iter().take(compact_count) {
        for block in &msg.content {
            if let ContentBlock::Text { text } = block {
                let snippet: String = text.chars().take(80).collect();
                summary_parts.push(snippet);
                break;
            }
        }
    }
    let summary_body = summary_parts.join(" | ");
    let summary_text = format!(
        "Previous conversation summary ({compact_count} messages compacted): {summary_body}"
    );

    // Replace [0..compact_count] with a single User summary message.
    messages.splice(
        ..compact_count,
        std::iter::once(Message {
            role: Role::User,
            content: vec![ContentBlock::Text { text: summary_text }],
        }),
    );

    // Role-alternation guard: after splice, messages[0] = User (summary),
    // messages[1] is the first kept message.  If it is also User we get a
    // consecutive-User pair which Anthropic rejects.  Drop messages[1] to fix.
    if messages.len() > 1 && matches!(messages[1].role, Role::User) {
        messages.remove(1);
    }

    let kept_len = messages.len();
    tracing::info!(
        target: "helios-studio::compact",
        original_len,
        kept_len,
        "context compaction fired: {compact_count} messages replaced with summary"
    );
}

/// Extract meaningful keywords from user input for memory recall queries.
///
/// Strips common English stopwords, punctuation, and short tokens (< 3 chars),
/// returning up to `max` keywords sorted by length descending (longer = more specific).
pub(crate) fn extract_recall_keywords(input: &str, max: usize) -> Vec<String> {
    const STOPWORDS: &[&str] = &[
        "the", "a", "an", "is", "are", "was", "were", "be", "been", "being", "have", "has", "had",
        "do", "does", "did", "will", "would", "shall", "should", "may", "might", "must", "can",
        "could", "i", "me", "my", "we", "our", "you", "your", "he", "she", "it", "they", "them",
        "this", "that", "these", "those", "what", "which", "who", "whom", "how", "when", "where",
        "why", "not", "no", "nor", "but", "and", "or", "if", "then", "else", "for", "from", "with",
        "about", "into", "through", "during", "before", "after", "above", "below", "to", "of",
        "in", "on", "at", "by", "up", "out", "off", "over", "under", "again", "further", "once",
        "here", "there", "all", "each", "every", "both", "few", "more", "most", "other", "some",
        "such", "only", "own", "same", "so", "than", "too", "very", "just", "because", "as",
        "until", "while", "tell", "help", "use", "get", "make", "know", "think", "want", "need",
        "like",
    ];

    let mut words: Vec<String> = input
        .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-')
        .map(|w| w.to_lowercase())
        .filter(|w| w.len() >= 3)
        .filter(|w| !STOPWORDS.contains(&w.as_str()))
        .collect();

    words.dedup();
    words.sort_by_key(|w| std::cmp::Reverse(w.len()));
    words.truncate(max);
    words
}

/// Result of memory auto-recall for injection into the model context.
///
/// Returned by [`recall_memories_for_context`]. The `system_context` string
/// is appended to `ModelRequest.system`; the `citation_hits` are emitted
/// as `StudioEvent::MemoryRecalled` for frontend CitationChip rendering.
#[derive(Debug, Clone)]
pub(crate) struct RecallResult {
    /// Formatted context string to append to the system instruction.
    /// Empty string if no memories matched.
    pub system_context: String,
    /// Citation hits for the frontend (empty vec if no matches).
    pub citation_hits: Vec<crate::events::CitationHitResponse>,
}

/// Query the memory store for entries relevant to the user's message and
/// format them as system context + citation hits.
///
/// # Behaviour
///
/// - If `is_incognito` is `true`, returns empty (no recall in incognito mode).
/// - Uses `project_id` for scoped recall, falling back to `"_global"` when
///   the session has no project.
/// - Limits to 5 recalled entries to avoid bloating the context window.
/// - Computes a heuristic relevance score via rank-decay: `1.0 - (i / n)`.
///
/// This is a pure async function extracted for testability (no Tauri `State`).
pub(crate) async fn recall_memories_for_context(
    port: std::sync::Arc<dyn crate::services::memory::MemoryPort>,
    user_content: &str,
    project_id: Option<&str>,
    is_incognito: bool,
) -> RecallResult {
    const MAX_RECALL: usize = 5;

    if is_incognito || user_content.trim().is_empty() {
        return RecallResult {
            system_context: String::new(),
            citation_hits: Vec::new(),
        };
    }

    let scope = project_id.unwrap_or("_global");
    let keywords = extract_recall_keywords(user_content, 3);

    if keywords.is_empty() {
        return RecallResult {
            system_context: String::new(),
            citation_hits: Vec::new(),
        };
    }

    // Query per keyword and merge unique results by entry ID.
    let mut seen = std::collections::HashSet::new();
    let mut entries: Vec<crate::services::memory::MemoryEntry> = Vec::new();

    for keyword in &keywords {
        match port.recall(scope, Some(keyword), MAX_RECALL).await {
            Ok(hits) => {
                for entry in hits {
                    if seen.insert(entry.id.clone()) {
                        entries.push(entry);
                    }
                }
            },
            Err(e) => {
                tracing::warn!(
                    target: "helios-studio::memory",
                    keyword = %keyword,
                    "memory recall failed: {e}"
                );
            },
        }
    }

    entries.truncate(MAX_RECALL);

    if entries.is_empty() {
        return RecallResult {
            system_context: String::new(),
            citation_hits: Vec::new(),
        };
    }

    let n = entries.len() as f64;
    let mut context_parts: Vec<String> = Vec::with_capacity(entries.len());
    let mut hits: Vec<crate::events::CitationHitResponse> = Vec::with_capacity(entries.len());

    for (i, entry) in entries.iter().enumerate() {
        let score = 1.0 - (i as f64 / n);
        let snippet: String = entry.content.chars().take(200).collect();

        context_parts.push(format!("- {}", entry.summary));
        hits.push(crate::events::CitationHitResponse {
            source_title: entry.summary.clone(),
            snippet,
            hlc_timestamp: entry.valid_time,
            relevance_score: score,
        });
    }

    let system_context = format!(
        "\n\n[Recalled from memory ({} entries)]\n{}",
        entries.len(),
        context_parts.join("\n")
    );

    RecallResult {
        system_context,
        citation_hits: hits,
    }
}

/// Generate a brief session recap from stored messages for context recovery.
///
/// Returns `None` for sessions with fewer than 4 messages (too short to recap).
/// Extracts the first user message topic and last assistant response summary.
fn generate_session_recap(messages: &[StoredMessage]) -> Option<String> {
    if messages.len() < 4 {
        return None;
    }

    let first_user = messages.iter().find(|m| m.role == "user");
    let last_assistant = messages.iter().rev().find(|m| m.role == "assistant");

    let user_count = messages.iter().filter(|m| m.role == "user").count();
    let assistant_count = messages.iter().filter(|m| m.role == "assistant").count();

    let mut parts: Vec<String> = Vec::new();
    parts.push(format!(
        "{user_count} messages sent, {assistant_count} responses"
    ));

    if let Some(first) = first_user {
        let topic: String = first.content.chars().take(80).collect();
        parts.push(format!("Started with: {topic}"));
    }

    if let Some(last) = last_assistant {
        let summary: String = last.content.chars().take(80).collect();
        parts.push(format!("Last response: {summary}"));
    }

    Some(parts.join(". "))
}

/// Generate a mock title from assistant response content (Phase 4 demo).
///
/// Real model-based titling wires in Phase 5 (BYOK).
/// Takes first sentence or first 40 chars, whichever is shorter.
fn generate_mock_title(content: &str) -> String {
    let cleaned = content.trim().replace('\n', " ");
    if cleaned.is_empty() {
        return String::new();
    }
    let first_sentence = cleaned
        .split_terminator(['.', '!', '?'])
        .next()
        .unwrap_or(&cleaned);
    let title: String = first_sentence.chars().take(40).collect();
    if title.len() < first_sentence.len() {
        format!("{title}...")
    } else {
        title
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
        assert!(
            title.len() <= 43,
            "title should be at most 40 chars + '...': {title}"
        );
        assert!(
            title.ends_with("..."),
            "long title should end with ellipsis: {title}"
        );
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

    // =================================================================
    // Plan mode instruction injection tests (AGT-02, W-4 fix)
    // =================================================================

    /// Plan mode injects the correct system instruction containing "You are in Plan mode".
    #[test]
    fn test_plan_mode_injection() {
        let instruction = build_mode_system_instruction("plan");
        assert!(
            instruction.is_some(),
            "plan mode should produce an instruction"
        );
        let text = instruction.expect("instruction should exist");
        assert!(
            text.contains("You are in Plan mode"),
            "instruction should contain 'You are in Plan mode': {text}"
        );
        assert!(
            text.contains("ArtifactCreate"),
            "instruction should mention ArtifactCreate: {text}"
        );
    }

    /// Accept-edits mode injects a lighter instruction.
    #[test]
    fn test_accept_edits_mode_injection() {
        let instruction = build_mode_system_instruction("accept-edits");
        assert!(
            instruction.is_some(),
            "accept-edits mode should produce an instruction"
        );
        let text = instruction.expect("instruction should exist");
        assert!(
            text.contains("Accept-edits mode"),
            "instruction should contain 'Accept-edits mode': {text}"
        );
    }

    /// Normal mode produces no injection.
    #[test]
    fn test_normal_mode_no_injection() {
        let instruction = build_mode_system_instruction("normal");
        assert!(
            instruction.is_none(),
            "normal mode should not inject any instruction"
        );
    }

    /// Unknown mode falls through to no injection (safe default).
    #[test]
    fn test_unknown_mode_no_injection() {
        let instruction = build_mode_system_instruction("unknown-mode");
        assert!(
            instruction.is_none(),
            "unknown mode should not inject any instruction"
        );
    }

    // =================================================================
    // session_export IPC tests (Plan 12-02, SET-07)
    // Tests use export_session_from_manager() to avoid Tauri runtime dependency.
    // The IPC command is a thin async wrapper over that pure function.
    // =================================================================

    fn make_export_session(id: &str, title: &str) -> crate::app_state::SessionMeta {
        let now = chrono::Utc::now().timestamp_millis();
        crate::app_state::SessionMeta {
            id: id.to_string(),
            title: title.to_string(),
            pinned: false,
            created_at: now,
            updated_at: now,
            project_id: None,
            parent_session_id: None,
            titled: false,
            messages: vec![StoredMessage {
                id: "msg-001".to_string(),
                role: "user".to_string(),
                content: "Hello export".to_string(),
                model: None,
                created_at: now,
                parent_id: None,
                sibling_ids: None,
            }],
        }
    }

    /// session_export with Markdown format returns content starting with "---" frontmatter.
    #[test]
    fn session_export_markdown_returns_export_result() {
        let mut manager = crate::app_state::SessionManager::new();
        manager.insert(make_export_session("export-sess-001", "Export Test"));
        let result =
            export_session_from_manager(&manager, "export-sess-001", ExportFormat::Markdown);
        assert!(result.is_ok(), "should succeed: {:?}", result.err());
        let export = result.unwrap();
        assert!(
            export.content.starts_with("---\n"),
            "markdown export must start with YAML frontmatter: {:?}",
            export.content
        );
        assert_eq!(export.mime_type, "text/markdown");
    }

    /// session_export with JSON format returns valid JSON content.
    #[test]
    fn session_export_json_result_is_valid_json() {
        let mut manager = crate::app_state::SessionManager::new();
        manager.insert(make_export_session("export-sess-002", "JSON Test"));
        let result = export_session_from_manager(&manager, "export-sess-002", ExportFormat::Json);
        assert!(result.is_ok(), "should succeed: {:?}", result.err());
        let export = result.unwrap();
        let parsed: Result<serde_json::Value, _> = serde_json::from_str(&export.content);
        assert!(
            parsed.is_ok(),
            "JSON export content must be valid JSON: {:?}",
            export.content
        );
        assert_eq!(export.mime_type, "application/json");
    }

    /// session_export with unknown session_id returns Err containing "Session not found".
    #[test]
    fn session_export_unknown_session_returns_error() {
        let manager = crate::app_state::SessionManager::new();
        let result = export_session_from_manager(
            &manager,
            "nonexistent-session-xyz",
            ExportFormat::Markdown,
        );
        assert!(result.is_err(), "unknown session must return error");
        let err = result.unwrap_err();
        assert!(
            err.contains("Session not found"),
            "error message must contain 'Session not found': {err}"
        );
    }

    // =================================================================
    // compact_messages_if_needed tests (P1-GAP context window compaction)
    // =================================================================

    fn make_text_message(
        role: helios_core::model::Role,
        text: &str,
    ) -> helios_core::model::Message {
        use helios_core::model::ContentBlock;
        helios_core::model::Message {
            role,
            content: vec![ContentBlock::Text {
                text: text.to_string(),
            }],
        }
    }

    /// Under the 320 000-char threshold: messages are not modified.
    #[test]
    fn compact_messages_noop_under_threshold() {
        use helios_core::model::Role;
        let original: Vec<helios_core::model::Message> = (0..30)
            .map(|i| {
                let role = if i % 2 == 0 {
                    Role::User
                } else {
                    Role::Assistant
                };
                make_text_message(role, "short")
            })
            .collect();
        let mut messages = original.clone();
        compact_messages_if_needed(&mut messages);
        assert_eq!(
            messages.len(),
            original.len(),
            "should be a no-op under the threshold"
        );
    }

    /// When len <= 20, even if chars exceed threshold, messages are not modified.
    #[test]
    fn compact_messages_noop_when_few_messages() {
        use helios_core::model::Role;
        // 10 messages each with 40 000 chars — total 400 000 chars > threshold,
        // but len = 10 <= 20, so must remain a no-op.
        let big_text = "x".repeat(40_000);
        let mut messages: Vec<helios_core::model::Message> = (0..10)
            .map(|i| {
                let role = if i % 2 == 0 {
                    Role::User
                } else {
                    Role::Assistant
                };
                make_text_message(role, &big_text)
            })
            .collect();
        let before_len = messages.len();
        compact_messages_if_needed(&mut messages);
        assert_eq!(
            messages.len(),
            before_len,
            "should be a no-op when len <= 20, even over char threshold"
        );
    }

    /// Over threshold with 25 messages: compacts to 21, summary is at [0],
    /// last 20 originals follow in order.
    #[test]
    fn compact_messages_over_threshold_keeps_last_20() {
        use helios_core::model::{ContentBlock, Role};

        // 25 messages alternating User/Assistant; each with ~15 000 chars.
        // Total: 25 × 15 000 = 375 000 chars > 320 000 threshold.
        let big_text = "a".repeat(15_000);
        let original: Vec<helios_core::model::Message> = (0..25)
            .map(|i| {
                let role = if i % 2 == 0 {
                    Role::User
                } else {
                    Role::Assistant
                };
                make_text_message(role, &big_text)
            })
            .collect();
        let mut messages = original.clone();
        compact_messages_if_needed(&mut messages);

        // After compaction: [summary] + last 20 originals = 21 messages.
        assert_eq!(
            messages.len(),
            21,
            "should have 1 summary + 20 kept messages = 21 total"
        );

        // messages[0] must be a User role summary.
        assert!(
            matches!(messages[0].role, Role::User),
            "summary message must have User role"
        );
        if let ContentBlock::Text { text } = &messages[0].content[0] {
            assert!(
                text.contains("Previous conversation summary"),
                "summary text must contain 'Previous conversation summary': {text}"
            );
            assert!(
                text.contains("5 messages compacted"),
                "summary text must report how many were compacted: {text}"
            );
        } else {
            panic!("summary message must have a Text content block");
        }

        // The last 20 original messages must be preserved in order.
        let kept_originals = &original[5..]; // messages[5..25] are the kept 20
        for (i, (kept, orig)) in messages[1..].iter().zip(kept_originals).enumerate() {
            assert!(
                matches!(
                    (&kept.role, &orig.role),
                    (Role::User, Role::User)
                        | (Role::Assistant, Role::Assistant)
                        | (Role::Tool, Role::Tool)
                ),
                "kept message[{i}] role mismatch"
            );
        }
    }

    /// Role-alternation guard: if the first kept message after compaction is User,
    /// it is dropped so we don't emit two consecutive User messages.
    #[test]
    fn compact_messages_drops_consecutive_user_after_summary() {
        use helios_core::model::{ContentBlock, Role};

        // Construct 22 messages where message[2] (the first of the kept 20) is User.
        // Pattern: U A U A U A U A U A U A U A U A U A U A U A
        //          0 1 2 3 4 5 6 7 8 9 ...
        // compact_count = 2, kept = [2..22], messages[1] = original[2] = User.
        let big_text = "b".repeat(15_000);
        let mut messages: Vec<helios_core::model::Message> = (0..22)
            .map(|i| {
                let role = if i % 2 == 0 {
                    Role::User
                } else {
                    Role::Assistant
                };
                make_text_message(role, &big_text)
            })
            .collect();
        compact_messages_if_needed(&mut messages);

        // messages[0] = summary (User); messages[1] must NOT also be User.
        assert!(
            matches!(messages[0].role, Role::User),
            "messages[0] must be the User summary"
        );
        assert!(
            !matches!(messages[1].role, Role::User),
            "messages[1] must not be User (role-alternation guard failed)"
        );
        // Verify the content block of the summary.
        if let ContentBlock::Text { text } = &messages[0].content[0] {
            assert!(
                text.contains("Previous conversation summary"),
                "summary text check: {text}"
            );
        }
    }

    // =================================================================
    // recall_memories_for_context tests (GAP-B2: memory auto-recall)
    // =================================================================

    /// Helper: create a test MemoryPort with pre-loaded entries.
    async fn make_memory_port(
        entries: Vec<crate::services::memory::MemoryEntry>,
    ) -> std::sync::Arc<dyn crate::services::memory::MemoryPort> {
        let store = crate::services::memory::InMemoryMemoryStore::new();
        let port: std::sync::Arc<dyn crate::services::memory::MemoryPort> =
            std::sync::Arc::new(store);
        for entry in entries {
            port.store(entry).await.expect("store test entry");
        }
        port
    }

    fn make_memory_entry(
        id: &str,
        project_id: &str,
        content: &str,
    ) -> crate::services::memory::MemoryEntry {
        let now = chrono::Utc::now().timestamp_millis();
        crate::services::memory::MemoryEntry {
            id: id.to_string(),
            content: content.to_string(),
            summary: format!("Summary: {content}"),
            project_id: project_id.to_string(),
            source: format!("helios:transcript/{project_id}/session-test"),
            valid_time: now,
            transaction_time: now,
            superseded_at: None,
        }
    }

    /// Recall with matching entries returns system_context and citation_hits.
    #[tokio::test]
    async fn test_recall_memories_returns_context_and_hits() {
        let port = make_memory_port(vec![
            make_memory_entry("e1", "proj-a", "Rust async patterns are powerful"),
            make_memory_entry("e2", "proj-a", "Tokio runtime setup guide"),
        ])
        .await;

        // Natural language query — keyword extraction finds "async" and "rust" to match entries.
        let result = super::recall_memories_for_context(
            port,
            "How do I use async in Rust?",
            Some("proj-a"),
            false,
        )
        .await;

        assert!(
            !result.system_context.is_empty(),
            "should produce system context when memories match"
        );
        assert!(
            result.system_context.contains("Recalled from memory"),
            "system context should contain header: {}",
            result.system_context
        );
        assert!(
            !result.citation_hits.is_empty(),
            "should produce citation hits"
        );
        assert!(
            result.citation_hits[0].relevance_score > 0.0,
            "first hit should have positive relevance score"
        );
    }

    /// Recall in incognito mode returns empty — no memory leak.
    #[tokio::test]
    async fn test_recall_memories_incognito_returns_empty() {
        let port =
            make_memory_port(vec![make_memory_entry("e1", "proj-a", "sensitive data")]).await;

        let result = super::recall_memories_for_context(
            port,
            "tell me about sensitive data",
            Some("proj-a"),
            true, // incognito
        )
        .await;

        assert!(
            result.system_context.is_empty(),
            "incognito must produce empty system_context"
        );
        assert!(
            result.citation_hits.is_empty(),
            "incognito must produce no citation hits"
        );
    }

    /// Recall with empty user content returns empty (no point recalling for blank input).
    #[tokio::test]
    async fn test_recall_memories_empty_content_returns_empty() {
        let port = make_memory_port(vec![make_memory_entry("e1", "proj-a", "some data")]).await;

        let result = super::recall_memories_for_context(port, "   ", Some("proj-a"), false).await;

        assert!(result.system_context.is_empty());
        assert!(result.citation_hits.is_empty());
    }

    /// Recall with no project_id falls back to "_global" scope.
    #[tokio::test]
    async fn test_recall_memories_no_project_uses_global() {
        let port = make_memory_port(vec![make_memory_entry(
            "e1",
            "_global",
            "global knowledge about Rust",
        )])
        .await;

        let result = super::recall_memories_for_context(
            port, "Rust", None, // no project_id
            false,
        )
        .await;

        assert!(
            !result.citation_hits.is_empty(),
            "should recall from _global scope when project_id is None"
        );
    }

    /// Recall with no matching entries returns empty.
    #[tokio::test]
    async fn test_recall_memories_no_matches_returns_empty() {
        let port =
            make_memory_port(vec![make_memory_entry("e1", "proj-a", "Python decorators")]).await;

        let result =
            super::recall_memories_for_context(port, "Rust async", Some("proj-a"), false).await;

        assert!(
            result.system_context.is_empty(),
            "no matching entries should yield empty context"
        );
        assert!(result.citation_hits.is_empty());
    }

    /// Citation hits have rank-decaying relevance scores.
    #[tokio::test]
    async fn test_recall_memories_relevance_scores_decay() {
        let port = make_memory_port(vec![
            make_memory_entry("e1", "proj-a", "Rust error handling patterns"),
            make_memory_entry("e2", "proj-a", "Rust type system overview"),
            make_memory_entry("e3", "proj-a", "Rust async runtime internals"),
        ])
        .await;

        let result = super::recall_memories_for_context(port, "Rust", Some("proj-a"), false).await;

        assert!(
            result.citation_hits.len() >= 2,
            "need multiple hits to test decay"
        );
        let scores: Vec<f64> = result
            .citation_hits
            .iter()
            .map(|h| h.relevance_score)
            .collect();
        for window in scores.windows(2) {
            assert!(
                window[0] >= window[1],
                "scores should be non-increasing: {:?}",
                scores
            );
        }
    }

    // =================================================================
    // extract_recall_keywords tests
    // =================================================================

    #[test]
    fn test_extract_keywords_filters_stopwords() {
        let kw = super::extract_recall_keywords("How do I use async in Rust?", 5);
        assert!(!kw.contains(&"how".to_string()), "stopword 'how' filtered");
        assert!(!kw.contains(&"use".to_string()), "stopword 'use' filtered");
        assert!(kw.contains(&"async".to_string()), "'async' kept");
        assert!(kw.contains(&"rust".to_string()), "'rust' kept");
    }

    #[test]
    fn test_extract_keywords_removes_short_tokens() {
        let kw = super::extract_recall_keywords("a an is it do be go no", 10);
        assert!(
            kw.is_empty(),
            "all short/stopword tokens should be filtered"
        );
    }

    #[test]
    fn test_extract_keywords_respects_max() {
        let kw = super::extract_recall_keywords(
            "Rust async patterns tokio runtime executor scheduler",
            3,
        );
        assert_eq!(kw.len(), 3, "should return at most 3 keywords");
    }

    #[test]
    fn test_extract_keywords_sorts_by_length_desc() {
        let kw = super::extract_recall_keywords("Rust async patterns tokio", 4);
        for window in kw.windows(2) {
            assert!(
                window[0].len() >= window[1].len(),
                "keywords should be sorted longest first: {:?}",
                kw
            );
        }
    }

    #[test]
    fn test_extract_keywords_empty_input() {
        let kw = super::extract_recall_keywords("", 5);
        assert!(kw.is_empty());
        let kw2 = super::extract_recall_keywords("   ", 5);
        assert!(kw2.is_empty());
    }
}
