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

    #[test]
    fn test_session_manager_create_returns_new_chat_title() {
        let mut mgr = SessionManager::new();
        let session = mgr.create(None);
        assert_eq!(session.title, "New chat");
        assert!(!session.pinned);
        assert!(!session.titled);
        assert!(session.messages.is_empty());
        assert!(session.project_id.is_none());
        assert!(session.parent_session_id.is_none());
        // Timestamps should be recent (within last 5 seconds)
        let now = chrono::Utc::now().timestamp_millis();
        assert!((now - session.created_at).abs() < 5000);
        assert!((now - session.updated_at).abs() < 5000);
    }

    #[test]
    fn test_session_manager_list_empty_initially() {
        let mgr = SessionManager::new();
        assert!(mgr.list().is_empty());
    }

    #[test]
    fn test_session_manager_remove_returns_session() {
        let mut mgr = SessionManager::new();
        let session = mgr.create(Some("proj-1".to_string()));
        let id = session.id.clone();
        let removed = mgr.remove(&id);
        assert!(removed.is_some());
        assert_eq!(removed.unwrap().id, id);
        assert!(mgr.list().is_empty());
    }

    #[test]
    fn test_session_manager_remove_nonexistent_returns_none() {
        let mut mgr = SessionManager::new();
        assert!(mgr.remove("nonexistent").is_none());
    }

    #[test]
    fn test_session_manager_get_by_id() {
        let mut mgr = SessionManager::new();
        let session = mgr.create(None);
        let id = session.id.clone();
        assert!(mgr.get(&id).is_some());
        assert_eq!(mgr.get(&id).unwrap().title, "New chat");
        assert!(mgr.get("nonexistent").is_none());
    }

    #[test]
    fn test_session_manager_fork_copies_messages_up_to_turn() {
        let mut mgr = SessionManager::new();
        let session = mgr.create(None);
        let parent_id = session.id.clone();

        // Add messages to parent via get_mut
        if let Some(parent) = mgr.get_mut(&parent_id) {
            for i in 0..5 {
                parent.messages.push(StoredMessage {
                    id: format!("msg-{i}"),
                    role: if i % 2 == 0 { "user".to_string() } else { "assistant".to_string() },
                    content: format!("Message {i}"),
                    model: None,
                    created_at: chrono::Utc::now().timestamp_millis(),
                });
            }
        }

        let forked = mgr.fork(&parent_id, 3).expect("fork should succeed");
        assert_eq!(forked.messages.len(), 3);
        assert_eq!(forked.parent_session_id.as_deref(), Some(parent_id.as_str()));
        assert!(forked.title.contains("fork"));
        assert!(!forked.titled);
    }

    #[test]
    fn test_session_manager_fork_nonexistent_returns_none() {
        let mut mgr = SessionManager::new();
        assert!(mgr.fork("nonexistent", 0).is_none());
    }

    #[test]
    fn test_session_manager_insert_adds_pre_built_session() {
        let mut mgr = SessionManager::new();
        let now = chrono::Utc::now().timestamp_millis();
        let meta = SessionMeta {
            id: "custom-id-123".to_string(),
            title: "Custom session".to_string(),
            pinned: true,
            created_at: now,
            updated_at: now,
            project_id: Some("proj-x".to_string()),
            parent_session_id: None,
            titled: false,
            messages: Vec::new(),
        };
        mgr.insert(meta);
        assert_eq!(mgr.list().len(), 1);
        assert_eq!(mgr.get("custom-id-123").unwrap().title, "Custom session");
    }
}
