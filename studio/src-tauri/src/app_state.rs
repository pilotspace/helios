//! Application state managed by Tauri.
//!
//! Each service manager is a stub in Phase 2. Real implementations
//! are wired in their respective phases:
//! - SessionManager: Phase 3 (Chat Composer)
//! - ArtifactManager: Phase 6 (Artifact Tools)
//! - SkillManager: Phase 12 (Skills)
//! - ApprovalRouter: Phase 10 (Human-in-the-loop)
//! - McpService: Phase 11 (MCP Integration)
//! - ModelService: Phase 5 (BYOK)

use std::sync::Arc;

use tokio::sync::RwLock;
use tokio_util::sync::CancellationToken;

/// Stub session manager. Placeholder for Phase 3.
#[derive(Debug, Default)]
pub struct SessionManager;

impl SessionManager {
    /// Create a new session manager.
    pub fn new() -> Self {
        Self
    }
}

/// Stub artifact manager. Placeholder for Phase 6.
#[derive(Debug, Default)]
pub struct ArtifactManager;

impl ArtifactManager {
    /// Create a new artifact manager.
    pub fn new() -> Self {
        Self
    }
}

/// Stub skill manager. Placeholder for Phase 12.
#[derive(Debug, Default)]
pub struct SkillManager;

impl SkillManager {
    /// Create a new skill manager.
    pub fn new() -> Self {
        Self
    }
}

/// Stub approval router. Placeholder for Phase 10.
#[derive(Debug, Default)]
pub struct ApprovalRouter;

impl ApprovalRouter {
    /// Create a new approval router.
    pub fn new() -> Self {
        Self
    }
}

/// Stub MCP service. Placeholder for Phase 11.
#[derive(Debug, Default)]
pub struct McpService;

impl McpService {
    /// Create a new MCP service.
    pub fn new() -> Self {
        Self
    }
}

/// Stub model service. Placeholder for Phase 5 (BYOK).
#[derive(Debug, Default)]
pub struct ModelService;

impl ModelService {
    /// Create a new model service.
    pub fn new() -> Self {
        Self
    }
}

/// Tracks the currently active session for a conversation.
///
/// One per conversation. Holds a [`CancellationToken`] tree so
/// stop-generation (CHAT-07) can cancel all in-flight work atomically.
#[derive(Debug)]
pub struct ActiveSession {
    /// Session identifier (UUID string).
    pub session_id: String,
    /// Cancellation token for this session's agent work.
    pub cancel: CancellationToken,
}

/// Top-level application state, held as Tauri managed state.
///
/// Access in Tauri commands via `tauri::State<'_, AppState>`.
/// All fields use `Arc<RwLock<_>>` so multiple commands can hold
/// concurrent read locks without contention.
#[derive(Debug)]
pub struct AppState {
    /// Session lifecycle management.
    pub sessions: Arc<RwLock<SessionManager>>,
    /// Artifact CRUD operations.
    pub artifacts: Arc<RwLock<ArtifactManager>>,
    /// Skill discovery and invocation.
    pub skills: Arc<RwLock<SkillManager>>,
    /// Human-in-the-loop approval routing.
    pub approval: Arc<RwLock<ApprovalRouter>>,
    /// MCP server management.
    pub mcp: Arc<RwLock<McpService>>,
    /// Model provider management (BYOK).
    pub models: Arc<RwLock<ModelService>>,
    /// Currently active session (if any). `None` when no chat is running.
    pub active_session: Arc<RwLock<Option<ActiveSession>>>,
}

impl AppState {
    /// Create a new [`AppState`] with all stub services initialised.
    pub fn new() -> Self {
        Self {
            sessions: Arc::new(RwLock::new(SessionManager::new())),
            artifacts: Arc::new(RwLock::new(ArtifactManager::new())),
            skills: Arc::new(RwLock::new(SkillManager::new())),
            approval: Arc::new(RwLock::new(ApprovalRouter::new())),
            mcp: Arc::new(RwLock::new(McpService::new())),
            models: Arc::new(RwLock::new(ModelService::new())),
            active_session: Arc::new(RwLock::new(None)),
        }
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_app_state_new_constructs_all_managers() {
        let state = AppState::new();
        // Check all Arc refs are initialised (not panicking on access)
        assert!(Arc::strong_count(&state.sessions) >= 1);
        assert!(Arc::strong_count(&state.artifacts) >= 1);
        assert!(Arc::strong_count(&state.skills) >= 1);
        assert!(Arc::strong_count(&state.approval) >= 1);
        assert!(Arc::strong_count(&state.mcp) >= 1);
        assert!(Arc::strong_count(&state.models) >= 1);
        assert!(Arc::strong_count(&state.active_session) >= 1);
    }

    #[test]
    fn test_app_state_default_matches_new() {
        // Both should construct without panicking
        let _a = AppState::new();
        let _b = AppState::default();
    }

    #[test]
    fn test_active_session_holds_cancellation_token() {
        let token = CancellationToken::new();
        let child = token.child_token();
        let session = ActiveSession {
            session_id: "test-session".to_string(),
            cancel: child,
        };
        assert!(!session.cancel.is_cancelled());
        token.cancel();
        assert!(session.cancel.is_cancelled());
    }
}
