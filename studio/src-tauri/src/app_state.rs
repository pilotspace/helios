//! Application state managed by Tauri.
//!
//! Each service manager is a stub in Phase 2. Real implementations
//! are wired in their respective phases:
//! - SessionManager: Phase 4 (Session Management)
//! - ArtifactManager: Phase 6 (Artifact Tools)
//! - SkillManager: Phase 12 (Skills)
//! - ApprovalRouter: Phase 10 (Human-in-the-loop)
//! - McpService: Phase 11 (MCP Integration)
//! - ModelService: Phase 5 (BYOK)

use std::collections::HashSet;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tokio::sync::{OnceCell, RwLock};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::services::agent::{CheckpointService, CostTracker, PermissionCascade, SpendCapEnforcer};
use crate::services::keychain::KeychainService;
use crate::services::mcp::McpManager;
use crate::services::memory::MemoryService;
use crate::services::model_config::ProviderConfigStore;
use crate::services::persistence::SessionPersistence;
use crate::services::project::ProjectService;
use crate::services::recurring_scheduler::RecurringSchedulerService;
use crate::services::repo_intel::RepoIntelService;
use crate::services::scheduler::Scheduler;
use crate::services::workspace::WorkspaceService;

/// Message stored in a session for resume/fork (in-memory, Lunaris-shaped contract).
/// Fields map 1:1 to Lunaris Episode attributes for drop-in Phase 9 replacement.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct StoredMessage {
    /// Message identifier.
    pub id: String,
    /// Role: `"user"`, `"assistant"`, or `"system"`.
    pub role: String,
    /// Text content.
    pub content: String,
    /// Model that generated this message (assistant only).
    pub model: Option<String>,
    /// Unix timestamp (ms).
    pub created_at: i64,
    /// Parent message ID for branch context.
    #[serde(default)]
    pub parent_id: Option<String>,
    /// Sibling message IDs at this branch point.
    #[serde(default)]
    pub sibling_ids: Option<Vec<String>>,
}

/// Session metadata for sidebar display and lifecycle operations.
/// In-memory in Phase 4; Lunaris-backed in Phase 9.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct SessionMeta {
    /// Session identifier (UUID).
    pub id: String,
    /// Display title (CHAT-14: AI-generated after 50 tokens of user input).
    pub title: String,
    /// Whether pinned to top of sidebar.
    pub pinned: bool,
    /// Unix timestamp (ms) when created.
    pub created_at: i64,
    /// Unix timestamp (ms) when last updated.
    pub updated_at: i64,
    /// Project this session belongs to.
    pub project_id: Option<String>,
    /// Parent session ID if forked (SESS-03).
    pub parent_session_id: Option<String>,
    /// Whether auto-title has been generated (fire once).
    #[serde(default)]
    pub titled: bool,
    /// Stored messages for resume (in-memory; Lunaris replaces in Phase 9).
    #[serde(default)]
    #[specta(skip)]
    pub messages: Vec<StoredMessage>,
}

/// Session lifecycle manager with in-memory storage.
///
/// Holds `Vec<SessionMeta>` with CRUD operations. In Phase 4 this is
/// pure in-memory; Phase 9 wires `LunarisPort::recall()` for persistence.
#[derive(Debug, Default)]
pub struct SessionManager {
    sessions: Vec<SessionMeta>,
}

impl SessionManager {
    /// Create a new empty session manager.
    pub fn new() -> Self {
        Self {
            sessions: Vec::new(),
        }
    }

    /// Return a slice of all sessions.
    pub fn list(&self) -> &[SessionMeta] {
        &self.sessions
    }

    /// Find a session by id (immutable).
    pub fn get(&self, id: &str) -> Option<&SessionMeta> {
        self.sessions.iter().find(|s| s.id == id)
    }

    /// Find a session by id (mutable).
    pub fn get_mut(&mut self, id: &str) -> Option<&mut SessionMeta> {
        self.sessions.iter_mut().find(|s| s.id == id)
    }

    /// Create a new session with default title and timestamps.
    pub fn create(&mut self, project_id: Option<String>) -> SessionMeta {
        let now = chrono::Utc::now().timestamp_millis();
        let meta = SessionMeta {
            id: Uuid::new_v4().to_string(),
            title: "New chat".to_string(),
            pinned: false,
            created_at: now,
            updated_at: now,
            project_id,
            parent_session_id: None,
            titled: false,
            messages: Vec::new(),
        };
        self.sessions.push(meta.clone());
        meta
    }

    /// Remove a session by id, returning it if found.
    pub fn remove(&mut self, id: &str) -> Option<SessionMeta> {
        let idx = self.sessions.iter().position(|s| s.id == id)?;
        Some(self.sessions.remove(idx))
    }

    /// Fork a session from a parent, copying messages up to `from_turn`.
    ///
    /// Returns `None` if the parent session does not exist.
    pub fn fork(&mut self, parent_id: &str, from_turn: usize) -> Option<SessionMeta> {
        let parent = self.get(parent_id)?.clone();
        let now = chrono::Utc::now().timestamp_millis();
        let messages: Vec<StoredMessage> =
            parent.messages.iter().take(from_turn).cloned().collect();
        let meta = SessionMeta {
            id: Uuid::new_v4().to_string(),
            title: format!("{} (fork)", parent.title),
            pinned: false,
            created_at: now,
            updated_at: now,
            project_id: parent.project_id.clone(),
            parent_session_id: Some(parent_id.to_string()),
            titled: false,
            messages,
        };
        self.sessions.push(meta.clone());
        Some(meta)
    }

    /// Insert a pre-built [`SessionMeta`].
    ///
    /// Used when `send_message` promotes a locally-generated session_id
    /// into SessionManager. Callers build the meta externally because
    /// the id is already known.
    pub fn insert(&mut self, meta: SessionMeta) {
        self.sessions.push(meta);
    }
}

/// Artifact manager wrapping a shared [`ArtifactPort`] implementation.
///
/// Default construction uses [`InMemoryArtifactStore`]. Phase 9 swaps
/// to `LunarisArtifactStore` without changing any consumer code.
pub struct ArtifactManager {
    port: Arc<dyn helios_tools_artifact::ArtifactPort>,
}

impl ArtifactManager {
    /// Create a new artifact manager backed by [`InMemoryArtifactStore`].
    pub fn new() -> Self {
        Self {
            port: Arc::new(helios_tools_artifact::InMemoryArtifactStore::new()),
        }
    }

    /// Return a shared reference to the underlying port.
    pub fn port(&self) -> &dyn helios_tools_artifact::ArtifactPort {
        &*self.port
    }

    /// Clone the `Arc<dyn ArtifactPort>` for use outside a lock guard.
    ///
    /// This is the preferred pattern to avoid holding an `RwLock` guard
    /// across `.await` points (clippy `await_holding_lock = "deny"`).
    pub fn arc_port(&self) -> Arc<dyn helios_tools_artifact::ArtifactPort> {
        Arc::clone(&self.port)
    }
}

impl Default for ArtifactManager {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for ArtifactManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ArtifactManager").finish_non_exhaustive()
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

// McpService stub replaced by McpManager in Phase 11 (Plan 11-03).
// ModelService stub replaced by ProviderConfigStore in Phase 5 (Plan 05-02).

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

/// Agent backend services bundle for Phase 10 agent control surface.
///
/// Holds checkpoint management, permission classification, cost tracking,
/// spend cap enforcement, and the current permission mode.
///
/// All inner services use `std::sync::RwLock` (not tokio) so callers
/// must read-and-clone rather than holding a guard across `.await`.
pub struct AgentServices {
    /// Per-turn checkpoint storage for conversation and artifact snapshots.
    pub checkpoint: CheckpointService,
    /// Tool permission classification with session-level overrides.
    pub permissions: PermissionCascade,
    /// Token usage accumulator with cost estimation.
    pub cost_tracker: CostTracker,
    /// Downgrade-only spend cap enforcement.
    pub spend_cap: SpendCapEnforcer,
    /// Active permission mode: `"normal"` | `"plan"` | `"accept-edits"`.
    ///
    /// Uses `std::sync::RwLock` to avoid `.await` while holding locks.
    /// Readers clone the `String` immediately and drop the guard.
    pub permission_mode: std::sync::RwLock<String>,
}

impl AgentServices {
    /// Create a new [`AgentServices`] with default configuration.
    ///
    /// - Permission mode defaults to `"normal"`.
    /// - Spend cap defaults to `0.0` (disabled).
    pub fn new() -> Self {
        Self {
            checkpoint: CheckpointService::new(),
            permissions: PermissionCascade::new(),
            cost_tracker: CostTracker::new(),
            spend_cap: SpendCapEnforcer::new(0.0),
            permission_mode: std::sync::RwLock::new("normal".to_string()),
        }
    }
}

impl Default for AgentServices {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for AgentServices {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AgentServices").finish_non_exhaustive()
    }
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
    /// MCP server management (Phase 11).
    pub mcp: Arc<RwLock<McpManager>>,
    /// Model provider management (BYOK). Replaced ModelService stub in Phase 5.
    pub models: Arc<RwLock<ProviderConfigStore>>,
    /// OS keychain service for secure API key storage.
    pub keychain: Arc<KeychainService>,
    /// Currently active session (if any). `None` when no chat is running.
    pub active_session: Arc<RwLock<Option<ActiveSession>>>,
    /// Memory service for project-scoped memory CRUD + settings.
    pub memory_service: Arc<RwLock<MemoryService>>,
    /// Concrete memory store handle for setup() persistence wiring.
    pub memory_store: Arc<crate::services::memory::InMemoryMemoryStore>,
    /// Per-session incognito state tracking.
    pub incognito_sessions: Arc<RwLock<HashSet<String>>>,
    /// Agent backend services (Phase 10): checkpoints, permissions, cost, spend cap.
    pub agent_services: Arc<AgentServices>,
    /// Project CRUD service (Phase 12): in-memory store for project management.
    pub project_service: Arc<RwLock<ProjectService>>,
    /// File-backed session persistence (JSON files in app data dir).
    ///
    /// Set during Tauri `setup()` after `app_data_dir()` is resolved.
    /// Commands that mutate sessions check `get()` and spawn a background
    /// save task if the cell is populated. `None` during unit tests where
    /// no Tauri app handle is available.
    pub persistence: Arc<OnceCell<Arc<SessionPersistence>>>,
    /// Backend task scheduler — fires scheduled tasks via tokio timer
    /// even when the webview is minimized (GAP-B2).
    pub scheduler: Arc<Scheduler>,
    /// Recurring cron schedule service — reads/writes `~/.helios/schedules.toml`.
    /// Shared with the helios-daemon which reads the same file on its check cycle.
    pub recurring_scheduler: Arc<RecurringSchedulerService>,
    /// Workspace service for `.helios/` scaffold, recents, settings, HELIOS.md.
    ///
    /// Uses `Arc` (not `Arc<RwLock>`) because all methods are `&self` —
    /// filesystem writes use tmp-write-then-rename for crash safety.
    ///
    /// **Known risk (v0.1.0-alpha accepted):** `recents.json` mutations
    /// (`add_recent`, `pin_recent`, `unpin_recent`, `remove_recent`) are
    /// load→mutate→save sequences that are not serialized. Concurrent IPC
    /// calls could cause last-writer-wins data loss on the recents list.
    /// In practice the UI never fires concurrent recents mutations, so
    /// this is accepted for alpha. v0.1.0-beta should wrap mutating ops
    /// under a `tokio::sync::Mutex<()>` serialization key or move recents
    /// into an append-only store.
    pub workspace: Arc<WorkspaceService>,
    /// Cached project-repo intelligence (branch, HEAD SHA, dirty, languages).
    ///
    /// TTL=60s cache over [`IntelScanner`] — read-only inspection of the
    /// user's `<workspace>/.git/`. Never writes to the project repo.
    pub repo_intel: Arc<RwLock<RepoIntelService>>,
}

impl AppState {
    /// Create a new [`AppState`] with all services initialised.
    pub fn new() -> Self {
        // status_rx will be wired to the real Tauri app handle event emitter
        // in lib.rs during Plan 07. For now, the receiver is dropped — messages
        // are silently discarded until Plan 07 wires the Tauri emitter.
        let (status_tx, _status_rx) = tokio::sync::mpsc::channel(32);
        let (mem_svc, mem_store) = MemoryService::new_in_memory();
        Self {
            sessions: Arc::new(RwLock::new(SessionManager::new())),
            artifacts: Arc::new(RwLock::new(ArtifactManager::new())),
            skills: Arc::new(RwLock::new(SkillManager::new())),
            approval: Arc::new(RwLock::new(ApprovalRouter::new())),
            mcp: Arc::new(RwLock::new(McpManager::new(status_tx))),
            models: Arc::new(RwLock::new(ProviderConfigStore::new())),
            keychain: Arc::new(KeychainService::new()),
            active_session: Arc::new(RwLock::new(None)),
            memory_service: Arc::new(RwLock::new(mem_svc)),
            memory_store: mem_store,
            incognito_sessions: Arc::new(RwLock::new(HashSet::new())),
            agent_services: Arc::new(AgentServices::new()),
            project_service: Arc::new(RwLock::new(ProjectService::new())),
            // Populated during Tauri setup() once app_data_dir() is resolved.
            // Empty in unit tests — persistence is optional, never blocking.
            persistence: Arc::new(OnceCell::new()),
            // Scheduler persist path set during setup() — None in unit tests.
            scheduler: Arc::new(Scheduler::new(None)),
            // Recurring scheduler: load path from $HOME/.helios/schedules.toml.
            // Falls back to a /dev/null path if HOME is not set (test environments).
            recurring_scheduler: Arc::new({
                let path = RecurringSchedulerService::default_path()
                    .unwrap_or_else(|_| std::path::PathBuf::from("/dev/null/schedules.toml"));
                RecurringSchedulerService::new(path)
            }),
            // WorkspaceService uses real system dirs in production. Falls back
            // to a degraded state if home/documents dirs cannot be resolved —
            // recents and scratch creation will return errors, but open/scaffold
            // still work when called with explicit paths.
            workspace: Arc::new(WorkspaceService::new().unwrap_or_else(|_| {
                tracing::warn!(
                    target: "helios-studio::workspace",
                    "failed to resolve system dirs, workspace service degraded"
                );
                // Fallback: use /tmp as both home and docs — only happens if
                // the OS cannot resolve home_dir/document_dir (extremely rare).
                WorkspaceService::with_roots(
                    std::path::PathBuf::from("/tmp/helios-fallback-home"),
                    std::path::PathBuf::from("/tmp/helios-fallback-docs"),
                )
            })),
            repo_intel: Arc::new(RwLock::new(RepoIntelService::new())),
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
        assert!(Arc::strong_count(&state.keychain) >= 1);
        assert!(Arc::strong_count(&state.active_session) >= 1);
        assert!(Arc::strong_count(&state.memory_service) >= 1);
        assert!(Arc::strong_count(&state.incognito_sessions) >= 1);
        assert!(Arc::strong_count(&state.agent_services) >= 1);
        assert!(Arc::strong_count(&state.project_service) >= 1);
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
                    role: if i % 2 == 0 {
                        "user".to_string()
                    } else {
                        "assistant".to_string()
                    },
                    content: format!("Message {i}"),
                    model: None,
                    created_at: chrono::Utc::now().timestamp_millis(),
                    parent_id: None,
                    sibling_ids: None,
                });
            }
        }

        let forked = mgr.fork(&parent_id, 3).expect("fork should succeed");
        assert_eq!(forked.messages.len(), 3);
        assert_eq!(
            forked.parent_session_id.as_deref(),
            Some(parent_id.as_str())
        );
        assert!(forked.title.contains("fork"));
        assert!(!forked.titled);
    }

    #[test]
    fn test_session_manager_fork_nonexistent_returns_none() {
        let mut mgr = SessionManager::new();
        assert!(mgr.fork("nonexistent", 0).is_none());
    }

    #[test]
    fn test_agent_services_default_permission_mode_is_normal() {
        let services = AgentServices::new();
        let mode = services.permission_mode.read().expect("lock not poisoned");
        assert_eq!(*mode, "normal");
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
