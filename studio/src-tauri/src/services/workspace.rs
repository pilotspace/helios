//! Workspace service — manages the on-disk `.helios/` directory tree.
//!
//! [`WorkspaceService`] is the filesystem-tier service that scaffolds the
//! `.helios/` directory structure, manages recent project entries, reads
//! `settings.toml` and `.local.toml`, and loads/writes `HELIOS.md`.
//!
//! This service is intentionally synchronous (`std::fs`) because Tauri IPC
//! command handlers already run on a blocking thread pool; adding async I/O
//! would only add complexity without throughput benefit for these small files.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Subdirectories created inside `.helios/` during scaffold.
const SCAFFOLD_DIRS: &[&str] = &[
    "sessions",
    "scratchpads",
    "memory",
    "skills",
    "commands",
    "agents",
    "hooks",
    "plugins",
    "output-styles",
    "artifacts",
    "mcp",
    ".cache",
];

/// Content of `.helios/.gitignore` shipped with every scaffold.
const GITIGNORE_CONTENT: &str = "\
.local.toml
sessions/*.events.jsonl
memory/recall.cache.bin
artifacts/.git/
.cache/
";

/// Default content for `settings.toml` — empty `[general]` table.
const DEFAULT_SETTINGS_TOML: &str = "[general]\n";

/// Default content for `HELIOS.md`.
const DEFAULT_HELIOS_MD: &str = "\
# HELIOS.md
# Project-scoped instructions for the Helios agent.
# Edit this file to customise agent behaviour for this workspace.
";

/// Name of the recents file relative to the home `.helios/` directory.
const RECENTS_FILE: &str = "recents.json";

// ---------------------------------------------------------------------------
// Domain types
// ---------------------------------------------------------------------------

/// A recently-opened project entry persisted to `~/.helios/recents.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RecentProject {
    /// Absolute path to the project root directory.
    pub path: String,
    /// Display name (typically the last path component).
    pub name: String,
    /// Whether the user has pinned this project to the top of the list.
    pub pinned: bool,
    /// Unix timestamp (ms) when this project was last opened.
    pub last_opened: i64,
}

// ---------------------------------------------------------------------------
// Service
// ---------------------------------------------------------------------------

/// Manages the on-disk `.helios/` workspace primitive.
///
/// Constructed with root directories for the user home and documents folder.
/// In production, these resolve via `dirs::home_dir()` / `dirs::document_dir()`.
/// Tests inject temp directories for isolation.
#[derive(Debug)]
pub struct WorkspaceService {
    /// User home directory (hosts `~/.helios/recents.json`).
    home_dir: PathBuf,
    /// User documents directory (hosts scratch workspaces).
    documents_dir: PathBuf,
}

impl WorkspaceService {
    /// Create a [`WorkspaceService`] using the real system directories.
    ///
    /// # Errors
    ///
    /// Returns `Err` if the home or documents directory cannot be resolved.
    pub fn new() -> Result<Self, String> {
        let home_dir =
            dirs::home_dir().ok_or_else(|| "Cannot resolve home directory".to_string())?;
        let documents_dir =
            dirs::document_dir().ok_or_else(|| "Cannot resolve documents directory".to_string())?;
        Ok(Self {
            home_dir,
            documents_dir,
        })
    }

    /// Create a [`WorkspaceService`] with explicit root directories (for testing).
    pub fn with_roots(home: PathBuf, documents: PathBuf) -> Self {
        Self {
            home_dir: home,
            documents_dir: documents,
        }
    }

    // ── Scaffold ────────────────────────────────────────────────────────

    /// Scaffold the full `.helios/` directory tree inside `project_path`.
    ///
    /// This operation is idempotent: directories are created with
    /// `create_dir_all` and files use `create_new` semantics so that
    /// pre-existing content is never overwritten.
    ///
    /// # Errors
    ///
    /// Returns `Err` if any filesystem operation fails for a reason other
    /// than the target already existing.
    pub fn scaffold(&self, project_path: &Path) -> Result<(), String> {
        let helios_dir = project_path.join(".helios");

        // Create all subdirectories (idempotent).
        for dir in SCAFFOLD_DIRS {
            fs::create_dir_all(helios_dir.join(dir))
                .map_err(|e| format!("Failed to create .helios/{dir}: {e}"))?;
        }

        // Create files only if they don't already exist.
        Self::write_file_if_missing(&helios_dir.join("settings.toml"), DEFAULT_SETTINGS_TOML)?;
        Self::write_file_if_missing(&helios_dir.join(".local.toml"), "")?;
        Self::write_file_if_missing(&helios_dir.join("HELIOS.md"), DEFAULT_HELIOS_MD)?;
        Self::write_file_if_missing(&helios_dir.join(".gitignore"), GITIGNORE_CONTENT)?;

        Ok(())
    }

    // ── Scratch workspace ───────────────────────────────────────────────

    /// Create a scratch workspace at `~/Documents/Helios/scratch/<timestamp>/`.
    ///
    /// The timestamp uses local time formatted as `YYYY-MM-DD-HHMM` to match
    /// user expectations. The created directory contains a full `.helios/`
    /// scaffold.
    ///
    /// # Errors
    ///
    /// Returns `Err` if directory creation or scaffold fails.
    pub fn create_scratch(&self) -> Result<PathBuf, String> {
        let timestamp = chrono::Local::now().format("%Y-%m-%d-%H%M").to_string();
        let scratch_dir = self
            .documents_dir
            .join("Helios")
            .join("scratch")
            .join(&timestamp);

        fs::create_dir_all(&scratch_dir)
            .map_err(|e| format!("Failed to create scratch directory: {e}"))?;

        self.scaffold(&scratch_dir)?;
        Ok(scratch_dir)
    }

    // ── HELIOS.md ───────────────────────────────────────────────────────

    /// Read the content of `<project>/.helios/HELIOS.md`.
    ///
    /// # Errors
    ///
    /// Returns `Err` if the file does not exist or cannot be read.
    pub fn load_helios_md(&self, project_path: &Path) -> Result<String, String> {
        let path = project_path.join(".helios").join("HELIOS.md");
        fs::read_to_string(&path).map_err(|e| format!("Failed to read HELIOS.md: {e}"))
    }

    /// Write updated content to `<project>/.helios/HELIOS.md`.
    ///
    /// # Errors
    ///
    /// Returns `Err` if the file cannot be written.
    pub fn write_helios_md(&self, project_path: &Path, content: &str) -> Result<(), String> {
        let path = project_path.join(".helios").join("HELIOS.md");
        fs::write(&path, content).map_err(|e| format!("Failed to write HELIOS.md: {e}"))
    }

    // ── Settings ────────────────────────────────────────────────────────

    /// Parse `<project>/.helios/settings.toml` and return the parsed value.
    ///
    /// # Errors
    ///
    /// Returns `Err` if the file cannot be read or contains invalid TOML.
    pub fn read_settings(&self, project_path: &Path) -> Result<toml::Table, String> {
        let path = project_path.join(".helios").join("settings.toml");
        let content =
            fs::read_to_string(&path).map_err(|e| format!("Failed to read settings.toml: {e}"))?;
        toml::from_str::<toml::Table>(&content)
            .map_err(|e| format!("Failed to parse settings.toml: {e}"))
    }

    /// Read a single key from `<project>/.helios/.local.toml`.
    ///
    /// Returns `Ok(None)` if the file does not exist or the key is absent.
    ///
    /// # Errors
    ///
    /// Returns `Err` if the file exists but contains invalid TOML.
    pub fn read_local_setting(
        &self,
        project_path: &Path,
        key: &str,
    ) -> Result<Option<String>, String> {
        let path = project_path.join(".helios").join(".local.toml");
        let content = match fs::read_to_string(&path) {
            Ok(c) => c,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("Failed to read .local.toml: {e}")),
        };
        let table: toml::Table = content
            .parse()
            .map_err(|e| format!("Failed to parse .local.toml: {e}"))?;
        Ok(table.get(key).and_then(|v| v.as_str()).map(String::from))
    }

    /// Write a key-value pair to `<project>/.helios/.local.toml`.
    ///
    /// Creates the file if it does not exist. Preserves other keys.
    ///
    /// # Errors
    ///
    /// Returns `Err` on I/O or parse failure.
    pub fn write_local_setting(
        &self,
        project_path: &Path,
        key: &str,
        value: &str,
    ) -> Result<(), String> {
        let path = project_path.join(".helios").join(".local.toml");
        let mut table: toml::Table = match fs::read_to_string(&path) {
            Ok(c) => c
                .parse()
                .map_err(|e| format!("Failed to parse .local.toml: {e}"))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => toml::Table::new(),
            Err(e) => return Err(format!("Failed to read .local.toml: {e}")),
        };
        table.insert(key.to_string(), toml::Value::String(value.to_string()));
        let serialized =
            toml::to_string(&table).map_err(|e| format!("Failed to serialize .local.toml: {e}"))?;
        fs::write(&path, serialized).map_err(|e| format!("Failed to write .local.toml: {e}"))
    }

    // ── Recents ─────────────────────────────────────────────────────────

    /// Add a project path to the recents list.
    ///
    /// If the path already exists in recents, its `last_opened` is updated.
    ///
    /// # Errors
    ///
    /// Returns `Err` on I/O failure.
    pub fn add_recent(&self, path: &Path) -> Result<(), String> {
        let mut recents = self.load_recents()?;
        let path_str = path.to_string_lossy().to_string();
        let now = chrono::Utc::now().timestamp_millis();

        if let Some(entry) = recents.iter_mut().find(|r| r.path == path_str) {
            entry.last_opened = now;
        } else {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| path_str.clone());
            recents.push(RecentProject {
                path: path_str,
                name,
                pinned: false,
                last_opened: now,
            });
        }

        self.save_recents(&recents)
    }

    /// List all recent projects, sorted: pinned first, then by `last_opened` descending.
    ///
    /// # Errors
    ///
    /// Returns `Err` on I/O failure.
    pub fn list_recents(&self) -> Result<Vec<RecentProject>, String> {
        let mut recents = self.load_recents()?;
        recents.sort_by(|a, b| {
            b.pinned
                .cmp(&a.pinned)
                .then(b.last_opened.cmp(&a.last_opened))
        });
        Ok(recents)
    }

    /// Remove a project from the recents list.
    ///
    /// No-op if the path is not present.
    ///
    /// # Errors
    ///
    /// Returns `Err` on I/O failure.
    pub fn remove_recent(&self, path: &Path) -> Result<(), String> {
        let mut recents = self.load_recents()?;
        let path_str = path.to_string_lossy().to_string();
        recents.retain(|r| r.path != path_str);
        self.save_recents(&recents)
    }

    /// Pin a recent project so it sorts to the top of the list.
    ///
    /// # Errors
    ///
    /// Returns `Err` if the path is not in recents or on I/O failure.
    pub fn pin_recent(&self, path: &Path) -> Result<(), String> {
        self.set_pinned(path, true)
    }

    /// Unpin a previously pinned recent project.
    ///
    /// # Errors
    ///
    /// Returns `Err` if the path is not in recents or on I/O failure.
    pub fn unpin_recent(&self, path: &Path) -> Result<(), String> {
        self.set_pinned(path, false)
    }

    // ── Private helpers ─────────────────────────────────────────────────

    /// Write `content` to `path` only if the file does not already exist.
    ///
    /// Uses `create_new` to avoid TOCTOU races. `AlreadyExists` is treated
    /// as success (idempotent).
    fn write_file_if_missing(path: &Path, content: &str) -> Result<(), String> {
        match OpenOptions::new().write(true).create_new(true).open(path) {
            Ok(mut file) => {
                file.write_all(content.as_bytes())
                    .map_err(|e| format!("Failed to write {}: {e}", path.display()))?;
            },
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                // File already exists — idempotent, nothing to do.
            },
            Err(e) => {
                return Err(format!("Failed to create {}: {e}", path.display()));
            },
        }
        Ok(())
    }

    /// Path to the recents JSON file: `~/.helios/recents.json`.
    fn recents_path(&self) -> PathBuf {
        self.home_dir.join(".helios").join(RECENTS_FILE)
    }

    /// Load the recents list from disk. Returns an empty vec if the file
    /// does not exist.
    fn load_recents(&self) -> Result<Vec<RecentProject>, String> {
        let path = self.recents_path();
        match fs::read_to_string(&path) {
            Ok(content) => serde_json::from_str(&content)
                .map_err(|e| format!("Failed to parse recents.json: {e}")),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(format!("Failed to read recents.json: {e}")),
        }
    }

    /// Persist the recents list atomically (write tmp → rename).
    fn save_recents(&self, recents: &[RecentProject]) -> Result<(), String> {
        let path = self.recents_path();

        // Ensure parent directory exists.
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Failed to create ~/.helios/: {e}"))?;
        }

        let json = serde_json::to_string_pretty(recents)
            .map_err(|e| format!("Failed to serialize recents: {e}"))?;

        let tmp_path = path.with_extension("json.tmp");
        fs::write(&tmp_path, &json).map_err(|e| format!("Failed to write recents tmp: {e}"))?;
        fs::rename(&tmp_path, &path).map_err(|e| format!("Failed to rename recents tmp: {e}"))?;

        Ok(())
    }

    /// Set the `pinned` flag on a recent entry.
    fn set_pinned(&self, path: &Path, pinned: bool) -> Result<(), String> {
        let mut recents = self.load_recents()?;
        let path_str = path.to_string_lossy().to_string();
        let entry = recents
            .iter_mut()
            .find(|r| r.path == path_str)
            .ok_or_else(|| format!("Path not in recents: {}", path.display()))?;
        entry.pinned = pinned;
        self.save_recents(&recents)
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// Create a test service rooted in a temp directory.
    fn test_service(tmp: &Path) -> WorkspaceService {
        let home = tmp.join("home");
        let docs = tmp.join("documents");
        fs::create_dir_all(&home).expect("create home");
        fs::create_dir_all(&docs).expect("create docs");
        WorkspaceService::with_roots(home, docs)
    }

    #[test]
    fn test_scaffold_creates_full_subtree() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let svc = test_service(tmp.path());
        let project = tmp.path().join("my-project");
        fs::create_dir_all(&project).expect("create project");

        svc.scaffold(&project).expect("scaffold should succeed");

        let helios = project.join(".helios");
        // 12 directories
        for dir in SCAFFOLD_DIRS {
            assert!(
                helios.join(dir).is_dir(),
                ".helios/{dir} should be a directory"
            );
        }
        // 4 files: settings.toml, .local.toml, HELIOS.md, .gitignore
        assert!(helios.join("settings.toml").is_file());
        assert!(helios.join(".local.toml").is_file());
        assert!(helios.join("HELIOS.md").is_file());
        assert!(helios.join(".gitignore").is_file());
    }

    #[test]
    fn test_scaffold_idempotent() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let svc = test_service(tmp.path());
        let project = tmp.path().join("idem-project");
        fs::create_dir_all(&project).expect("create project");

        svc.scaffold(&project).expect("first scaffold");

        // Write custom content to HELIOS.md before second scaffold.
        let helios_md = project.join(".helios").join("HELIOS.md");
        fs::write(&helios_md, "custom content").expect("write custom");

        svc.scaffold(&project)
            .expect("second scaffold should not error");

        // Custom content must survive.
        let content = fs::read_to_string(&helios_md).expect("read HELIOS.md");
        assert_eq!(content, "custom content");
    }

    #[test]
    fn test_scaffold_preserves_existing_helios_md() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let svc = test_service(tmp.path());
        let project = tmp.path().join("preserve-project");
        let helios_dir = project.join(".helios");
        fs::create_dir_all(&helios_dir).expect("create .helios");

        // Pre-create HELIOS.md with custom content.
        fs::write(helios_dir.join("HELIOS.md"), "pre-existing").expect("write");

        svc.scaffold(&project).expect("scaffold");

        let content = fs::read_to_string(helios_dir.join("HELIOS.md")).expect("read");
        assert_eq!(
            content, "pre-existing",
            "scaffold must not overwrite existing HELIOS.md"
        );
    }

    #[test]
    fn test_scaffold_writes_gitignore() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let svc = test_service(tmp.path());
        let project = tmp.path().join("gi-project");
        fs::create_dir_all(&project).expect("create project");

        svc.scaffold(&project).expect("scaffold");

        let content = fs::read_to_string(project.join(".helios").join(".gitignore"))
            .expect("read .gitignore");
        assert_eq!(content, GITIGNORE_CONTENT);
    }

    #[test]
    fn test_scaffold_creates_default_settings_toml() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let svc = test_service(tmp.path());
        let project = tmp.path().join("settings-project");
        fs::create_dir_all(&project).expect("create project");

        svc.scaffold(&project).expect("scaffold");

        let table = svc.read_settings(&project).expect("read settings");
        assert!(
            table.get("general").and_then(|v| v.as_table()).is_some(),
            "settings.toml should have a [general] table"
        );
    }

    #[test]
    fn test_create_scratch_dir() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let svc = test_service(tmp.path());

        let scratch_path = svc.create_scratch().expect("create_scratch");

        // Should be under documents/Helios/scratch/
        assert!(
            scratch_path.starts_with(tmp.path().join("documents").join("Helios").join("scratch"))
        );
        // Should contain a .helios/ scaffold
        assert!(scratch_path.join(".helios").join("settings.toml").is_file());
        assert!(scratch_path.join(".helios").join("sessions").is_dir());
    }

    #[test]
    fn test_recents_add_and_list() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let svc = test_service(tmp.path());

        svc.add_recent(Path::new("/projects/alpha"))
            .expect("add alpha");
        // Small delay to ensure distinct timestamps.
        std::thread::sleep(std::time::Duration::from_millis(5));
        svc.add_recent(Path::new("/projects/beta"))
            .expect("add beta");
        std::thread::sleep(std::time::Duration::from_millis(5));
        svc.add_recent(Path::new("/projects/gamma"))
            .expect("add gamma");

        let recents = svc.list_recents().expect("list");
        assert_eq!(recents.len(), 3);
        // Most recent first (gamma was added last).
        assert_eq!(recents[0].path, "/projects/gamma");
        assert_eq!(recents[1].path, "/projects/beta");
        assert_eq!(recents[2].path, "/projects/alpha");
    }

    #[test]
    fn test_recents_remove() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let svc = test_service(tmp.path());

        svc.add_recent(Path::new("/projects/alpha")).expect("add");
        svc.add_recent(Path::new("/projects/beta")).expect("add");
        svc.remove_recent(Path::new("/projects/alpha"))
            .expect("remove");

        let recents = svc.list_recents().expect("list");
        assert_eq!(recents.len(), 1);
        assert_eq!(recents[0].path, "/projects/beta");
    }

    #[test]
    fn test_recents_pin_unpin() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let svc = test_service(tmp.path());

        svc.add_recent(Path::new("/projects/alpha")).expect("add");
        std::thread::sleep(std::time::Duration::from_millis(5));
        svc.add_recent(Path::new("/projects/beta")).expect("add");
        std::thread::sleep(std::time::Duration::from_millis(5));
        svc.add_recent(Path::new("/projects/gamma")).expect("add");

        // Without pinning: gamma (newest) is first.
        let recents = svc.list_recents().expect("list");
        assert_eq!(recents[0].path, "/projects/gamma");

        // Pin alpha — it should jump to the top.
        svc.pin_recent(Path::new("/projects/alpha")).expect("pin");
        let recents = svc.list_recents().expect("list after pin");
        assert_eq!(recents[0].path, "/projects/alpha");
        assert!(recents[0].pinned);

        // Unpin alpha — gamma should be first again.
        svc.unpin_recent(Path::new("/projects/alpha"))
            .expect("unpin");
        let recents = svc.list_recents().expect("list after unpin");
        assert_eq!(recents[0].path, "/projects/gamma");
        assert!(!recents[0].pinned);
    }

    #[test]
    fn test_recents_persists_to_disk() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let home = tmp.path().join("home");
        let docs = tmp.path().join("documents");
        fs::create_dir_all(&home).expect("create home");
        fs::create_dir_all(&docs).expect("create docs");

        // First service instance writes recents.
        let svc1 = WorkspaceService::with_roots(home.clone(), docs.clone());
        svc1.add_recent(Path::new("/projects/persisted"))
            .expect("add");

        // Second service instance reads from same home dir.
        let svc2 = WorkspaceService::with_roots(home, docs);
        let recents = svc2.list_recents().expect("list from new instance");
        assert_eq!(recents.len(), 1);
        assert_eq!(recents[0].path, "/projects/persisted");
    }

    #[test]
    fn test_read_settings_toml() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let svc = test_service(tmp.path());
        let project = tmp.path().join("read-settings-project");
        fs::create_dir_all(&project).expect("create project");

        svc.scaffold(&project).expect("scaffold");

        let value = svc.read_settings(&project).expect("read settings");
        assert!(
            value.get("general").and_then(|v| v.as_table()).is_some(),
            "parsed settings should have [general] table"
        );
    }

    #[test]
    fn test_load_helios_md_returns_content() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let svc = test_service(tmp.path());
        let project = tmp.path().join("helios-md-project");
        fs::create_dir_all(&project).expect("create project");

        svc.scaffold(&project).expect("scaffold");

        // Write custom content.
        let custom = "# My Project\nCustom instructions here.\n";
        svc.write_helios_md(&project, custom).expect("write");

        // Read it back.
        let content = svc.load_helios_md(&project).expect("load");
        assert_eq!(content, custom);
    }
}
