//! Session persistence service — JSON-file-backed durable storage.
//!
//! Each session is stored as an individual JSON file at:
//! `{app_data_dir}/sessions/{session_id}.json`
//!
//! Writes are atomic: content is written to a `.tmp` sibling then renamed,
//! preventing partial writes from corrupting existing session files on crash.
//!
//! Corrupt or unreadable session files are skipped with a `tracing::warn!`
//! log rather than propagating an error, so a single bad file never blocks
//! the rest from loading.

use std::path::{Path, PathBuf};

use tokio::io::AsyncWriteExt as _;

use crate::app_state::SessionMeta;

/// File-backed persistence for [`SessionMeta`] objects.
///
/// Constructed once during Tauri `setup()` with the resolved `app_data_dir`,
/// then stored in [`crate::app_state::AppState`] behind a `OnceCell` so IPC
/// command handlers can access it without needing an `AppHandle`.
#[derive(Debug, Clone)]
pub struct SessionPersistence {
    /// Base directory for session JSON files: `{app_data_dir}/sessions/`.
    sessions_dir: PathBuf,
}

impl SessionPersistence {
    /// Create a new [`SessionPersistence`] rooted at `sessions_dir`.
    ///
    /// The caller is responsible for ensuring `sessions_dir` exists before
    /// calling any other method. See [`Self::init`] for a convenient wrapper.
    pub fn new(sessions_dir: PathBuf) -> Self {
        Self { sessions_dir }
    }

    /// Create the sessions directory and return a [`SessionPersistence`] instance.
    ///
    /// Equivalent to `create_dir_all(dir) + new(dir)` in one call.
    ///
    /// # Errors
    ///
    /// Returns `Err` if the directory cannot be created (e.g., permissions).
    pub async fn init(sessions_dir: PathBuf) -> Result<Self, std::io::Error> {
        tokio::fs::create_dir_all(&sessions_dir).await?;
        Ok(Self::new(sessions_dir))
    }

    /// Path for a session file: `sessions/{id}.json`.
    fn session_path(&self, id: &str) -> PathBuf {
        self.sessions_dir.join(format!("{id}.json"))
    }

    /// Temporary path used during atomic write: `sessions/{id}.{nonce}.json.tmp`.
    ///
    /// A per-call UUID nonce is appended so concurrent saves of the **same**
    /// session id never share a temp file — each write races only on the final
    /// `rename` syscall, which is atomic on POSIX. The loser rename simply
    /// overwrites the winner's file (last-writer-wins), leaving a valid JSON
    /// document. Orphaned `.json.tmp` files from a crash are skipped by
    /// [`Self::is_session_json`] on the next startup load.
    fn session_tmp_path(&self, id: &str) -> PathBuf {
        let nonce = uuid::Uuid::new_v4();
        self.sessions_dir.join(format!("{id}.{nonce}.json.tmp"))
    }

    /// Persist a [`SessionMeta`] (including messages) to disk atomically.
    ///
    /// Write sequence:
    /// 1. Serialize to JSON.
    /// 2. Write to `{id}.json.tmp`.
    /// 3. `fsync` the temp file.
    /// 4. Rename temp file over the target path.
    ///
    /// A crash between steps 2–4 leaves a `.tmp` file that is cleaned up on
    /// the next [`load_all`](Self::load_all) call (`.tmp` files are skipped).
    ///
    /// # Errors
    ///
    /// Returns `Err` on serialisation failure or any I/O error.
    pub async fn save_session(&self, session: &SessionMeta) -> Result<(), String> {
        let json = serde_json::to_string_pretty(session)
            .map_err(|e| format!("Failed to serialise session {}: {e}", session.id))?;

        let tmp_path = self.session_tmp_path(&session.id);
        let final_path = self.session_path(&session.id);

        // Write to temp file
        let mut file = tokio::fs::File::create(&tmp_path)
            .await
            .map_err(|e| format!("Failed to create tmp file {:?}: {e}", tmp_path))?;

        file.write_all(json.as_bytes())
            .await
            .map_err(|e| format!("Failed to write session {}: {e}", session.id))?;

        // fsync before rename to guarantee durability
        file.sync_all()
            .await
            .map_err(|e| format!("Failed to fsync session {}: {e}", session.id))?;

        drop(file);

        // Atomic rename: old file is replaced in one syscall
        tokio::fs::rename(&tmp_path, &final_path)
            .await
            .map_err(|e| format!("Failed to rename session {}: {e}", session.id))?;

        tracing::debug!(
            target: "helios-studio::persistence",
            session_id = %session.id,
            "session saved to disk"
        );

        Ok(())
    }

    /// Remove a session file from disk.
    ///
    /// Succeeds silently if the file does not exist (idempotent).
    ///
    /// # Errors
    ///
    /// Returns `Err` on I/O errors other than `NotFound`.
    pub async fn delete_session(&self, id: &str) -> Result<(), String> {
        let path = self.session_path(id);
        match tokio::fs::remove_file(&path).await {
            Ok(()) => {
                tracing::debug!(
                    target: "helios-studio::persistence",
                    session_id = %id,
                    "session deleted from disk"
                );
                Ok(())
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                // Already gone — treat as success
                Ok(())
            },
            Err(e) => Err(format!("Failed to delete session {id}: {e}")),
        }
    }

    /// Load all persisted sessions from the sessions directory.
    ///
    /// Files that cannot be read or parsed are **skipped with a warning** so
    /// a single corrupt file never blocks startup. `.tmp` leftover files from
    /// a previous crash are silently ignored.
    ///
    /// Returns sessions in ascending `created_at` order (oldest first) so the
    /// in-memory `Vec` is deterministic; the sidebar re-sorts by `updated_at`.
    ///
    /// # Errors
    ///
    /// Returns `Err` only if the sessions directory itself cannot be read.
    pub async fn load_all(&self) -> Result<Vec<SessionMeta>, String> {
        let mut entries = tokio::fs::read_dir(&self.sessions_dir)
            .await
            .map_err(|e| format!("Failed to read sessions dir: {e}"))?;

        let mut sessions: Vec<SessionMeta> = Vec::new();

        loop {
            let entry = entries
                .next_entry()
                .await
                .map_err(|e| format!("Failed to iterate sessions dir: {e}"))?;

            let Some(entry) = entry else {
                break;
            };

            let path = entry.path();
            if !Self::is_session_json(&path) {
                // Skip .tmp leftovers, index.json, or any non-session file
                continue;
            }

            match Self::load_one(&path).await {
                Ok(meta) => sessions.push(meta),
                Err(e) => {
                    tracing::warn!(
                        target: "helios-studio::persistence",
                        path = ?path,
                        "skipping corrupt session file: {e}"
                    );
                },
            }
        }

        // Stable, deterministic order: oldest first
        sessions.sort_by_key(|s| s.created_at);

        tracing::info!(
            target: "helios-studio::persistence",
            count = sessions.len(),
            "loaded sessions from disk"
        );

        Ok(sessions)
    }

    /// Returns the sessions directory path (for testing / diagnostics).
    pub fn sessions_dir(&self) -> &Path {
        &self.sessions_dir
    }

    // ── Private helpers ──────────────────────────────────────────────────────

    /// Returns `true` if `path` ends in `.json` and does not end in `.json.tmp`.
    fn is_session_json(path: &Path) -> bool {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            return false;
        };
        name.ends_with(".json") && !name.ends_with(".json.tmp")
    }

    /// Deserialise a single session JSON file.
    async fn load_one(path: &Path) -> Result<SessionMeta, String> {
        let bytes = tokio::fs::read(path)
            .await
            .map_err(|e| format!("read error: {e}"))?;
        serde_json::from_slice::<SessionMeta>(&bytes).map_err(|e| format!("parse error: {e}"))
    }
}

// ── Tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn make_session(id: &str) -> SessionMeta {
        use crate::app_state::StoredMessage;
        SessionMeta {
            id: id.to_string(),
            title: "Test session".to_string(),
            pinned: false,
            created_at: 1_000_000,
            updated_at: 1_000_001,
            project_id: None,
            parent_session_id: None,
            titled: false,
            messages: vec![StoredMessage {
                id: "msg-1".to_string(),
                role: "user".to_string(),
                content: "Hello".to_string(),
                model: None,
                created_at: 1_000_000,
                parent_id: None,
                sibling_ids: None,
            }],
        }
    }

    #[tokio::test]
    async fn test_save_and_load_round_trips_session() {
        let dir = tempfile::tempdir().expect("tempdir");
        let p = SessionPersistence::init(dir.path().to_path_buf())
            .await
            .unwrap();
        let original = make_session("test-id-1");

        p.save_session(&original).await.unwrap();

        let loaded = p.load_all().await.unwrap();
        assert_eq!(loaded.len(), 1);
        let s = &loaded[0];
        assert_eq!(s.id, "test-id-1");
        assert_eq!(s.title, "Test session");
        assert_eq!(s.messages.len(), 1);
        assert_eq!(s.messages[0].content, "Hello");
    }

    #[tokio::test]
    async fn test_load_all_empty_dir_returns_empty_vec() {
        let dir = tempfile::tempdir().expect("tempdir");
        let p = SessionPersistence::init(dir.path().to_path_buf())
            .await
            .unwrap();
        let result = p.load_all().await.unwrap();
        assert!(result.is_empty());
    }

    #[tokio::test]
    async fn test_delete_session_removes_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let p = SessionPersistence::init(dir.path().to_path_buf())
            .await
            .unwrap();
        let session = make_session("del-id");

        p.save_session(&session).await.unwrap();
        assert_eq!(p.load_all().await.unwrap().len(), 1);

        p.delete_session("del-id").await.unwrap();
        assert!(p.load_all().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn test_delete_nonexistent_session_is_idempotent() {
        let dir = tempfile::tempdir().expect("tempdir");
        let p = SessionPersistence::init(dir.path().to_path_buf())
            .await
            .unwrap();
        // Should not error
        p.delete_session("ghost-id").await.unwrap();
    }

    #[tokio::test]
    async fn test_load_all_skips_corrupt_json() {
        let dir = tempfile::tempdir().expect("tempdir");
        let p = SessionPersistence::init(dir.path().to_path_buf())
            .await
            .unwrap();

        // Write a valid session
        let good = make_session("good-id");
        p.save_session(&good).await.unwrap();

        // Write a corrupt file manually
        let corrupt_path = dir.path().join("corrupt-id.json");
        tokio::fs::write(&corrupt_path, b"not valid json{{{{")
            .await
            .unwrap();

        // Load should return only the valid session, not panic
        let loaded = p.load_all().await.unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].id, "good-id");
    }

    #[tokio::test]
    async fn test_load_all_skips_tmp_files() {
        let dir = tempfile::tempdir().expect("tempdir");
        let p = SessionPersistence::init(dir.path().to_path_buf())
            .await
            .unwrap();

        // Write a lingering .tmp file (simulates interrupted write)
        let tmp_path = dir.path().join("some-id.json.tmp");
        let session = make_session("some-id");
        let json = serde_json::to_string(&session).unwrap();
        tokio::fs::write(&tmp_path, json.as_bytes()).await.unwrap();

        // load_all should not return the .tmp file
        let loaded = p.load_all().await.unwrap();
        assert!(loaded.is_empty());
    }

    #[tokio::test]
    async fn test_save_is_atomic_no_partial_reads() {
        let dir = tempfile::tempdir().expect("tempdir");
        let p = SessionPersistence::init(dir.path().to_path_buf())
            .await
            .unwrap();

        let mut session = make_session("atomic-id");
        // Overwrite the file multiple times, simulating quick successive saves
        for i in 0_u32..5 {
            session.updated_at = 1_000_000 + i64::from(i);
            p.save_session(&session).await.unwrap();
        }

        // Final load should yield one session with the last timestamp
        let loaded = p.load_all().await.unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].updated_at, 1_000_004);
    }

    #[tokio::test]
    async fn test_concurrent_saves_do_not_corrupt() {
        use std::sync::Arc;
        let dir = tempfile::tempdir().expect("tempdir");
        let p = Arc::new(
            SessionPersistence::init(dir.path().to_path_buf())
                .await
                .unwrap(),
        );

        let mut handles = Vec::new();
        for i in 0_u32..10 {
            let p_clone = Arc::clone(&p);
            let handle = tokio::spawn(async move {
                let mut s = SessionMeta {
                    id: format!("conc-{i}"),
                    title: format!("session {i}"),
                    pinned: false,
                    created_at: i64::from(i),
                    updated_at: i64::from(i),
                    project_id: None,
                    parent_session_id: None,
                    titled: false,
                    messages: vec![],
                };
                // Multiple rapid saves to the same id
                for _ in 0..3 {
                    s.updated_at += 1;
                    p_clone
                        .save_session(&s)
                        .await
                        .expect("save should not fail");
                }
            });
            handles.push(handle);
        }
        for h in handles {
            h.await.expect("task panicked");
        }

        // All 10 sessions should be saved
        let loaded = p.load_all().await.unwrap();
        assert_eq!(loaded.len(), 10);
    }

    #[tokio::test]
    async fn test_concurrent_saves_same_id_do_not_corrupt() {
        use std::sync::Arc;
        let dir = tempfile::tempdir().expect("tempdir");
        let p = Arc::new(
            SessionPersistence::init(dir.path().to_path_buf())
                .await
                .unwrap(),
        );

        let mut handles = Vec::new();
        for i in 0_u32..50 {
            let p_clone = Arc::clone(&p);
            handles.push(tokio::spawn(async move {
                let s = SessionMeta {
                    id: "same-id".to_string(),
                    title: format!("version {i}"),
                    pinned: false,
                    created_at: 1_000,
                    updated_at: i64::from(i),
                    project_id: None,
                    parent_session_id: None,
                    titled: false,
                    messages: vec![],
                };
                p_clone.save_session(&s).await.expect("save must not fail");
            }));
        }
        for h in handles {
            h.await.expect("task panicked");
        }

        // Must parse cleanly — exactly one session, no mixed bytes
        let loaded = p.load_all().await.unwrap();
        assert_eq!(loaded.len(), 1, "exactly one session with id 'same-id'");
        assert_eq!(loaded[0].id, "same-id");
    }

    #[tokio::test]
    async fn test_load_all_returns_stable_created_at_order() {
        let dir = tempfile::tempdir().expect("tempdir");
        let p = SessionPersistence::init(dir.path().to_path_buf())
            .await
            .unwrap();

        for (i, id) in ["c", "a", "b"].iter().enumerate() {
            let s = SessionMeta {
                id: id.to_string(),
                title: id.to_string(),
                pinned: false,
                created_at: i as i64 * 1000,
                updated_at: 0,
                project_id: None,
                parent_session_id: None,
                titled: false,
                messages: vec![],
            };
            p.save_session(&s).await.unwrap();
        }

        let loaded = p.load_all().await.unwrap();
        // Should be ordered by created_at ascending: c(0) < a(1000) < b(2000)
        let ids: Vec<&str> = loaded.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, vec!["c", "a", "b"]);
    }
}
