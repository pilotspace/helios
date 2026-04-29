//! [`SkillLoader`] — discovers and loads skills from one or two search paths.
//!
//! Search order: user skills first, then project skills. When two skills share
//! the same `name`, the project skill wins (project overrides user).

use std::path::{Path, PathBuf};

use tracing::warn;

use crate::{
    error::SkillResult,
    manifest::{SkillManifest, parse_skill_md},
};

// ── SkillLoader ──────────────────────────────────────────────────────────────

/// Loads [`SkillManifest`]s from a user-level path and an optional
/// project-level path.
///
/// # Override semantics
///
/// Skills are keyed by `name`. If both the user and project directories
/// contain a skill with the same name, the project's version silently
/// supersedes the user's version. Malformed `SKILL.md` files are skipped
/// with a `WARN` log entry rather than failing the entire load.
///
/// # Directory layout
///
/// Each skill lives in its own subdirectory:
/// ```text
/// <base>/
///   my-skill/
///     SKILL.md
///   another-skill/
///     SKILL.md
/// ```
#[derive(Debug)]
pub struct SkillLoader {
    user_path: PathBuf,
    project_path: Option<PathBuf>,
}

impl SkillLoader {
    /// Create a new loader.
    ///
    /// `user_path` is typically `~/.helios/skills/`.
    /// `project_path`, when `Some`, is typically `<project>/.helios/skills/`.
    pub fn new(user_path: PathBuf, project_path: Option<PathBuf>) -> Self {
        Self {
            user_path,
            project_path,
        }
    }

    /// Load all valid skills from the configured paths.
    ///
    /// Returns an empty `Vec` if neither path exists or contains any valid
    /// skill. Malformed `SKILL.md` files emit a `WARN` trace and are skipped.
    /// Project skills override user skills on name collision.
    pub fn load_all(&self) -> SkillResult<Vec<SkillManifest>> {
        // Load user skills first, then project skills on top.
        let mut map: std::collections::HashMap<String, SkillManifest> =
            std::collections::HashMap::new();

        load_from_dir(&self.user_path, &mut map);

        if let Some(proj) = &self.project_path {
            load_from_dir(proj, &mut map);
        }

        let mut skills: Vec<SkillManifest> = map.into_values().collect();
        // Stable alphabetical order so callers can rely on it.
        skills.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(skills)
    }

    /// Find a skill by exact name, applying the same override semantics as
    /// [`load_all`](Self::load_all).
    ///
    /// Returns `None` if no skill with that name exists in any configured path.
    pub fn find(&self, name: &str) -> Option<SkillManifest> {
        self.load_all()
            .ok()?
            .into_iter()
            .find(|m| m.name == name)
    }
}

// ── Internal helpers ─────────────────────────────────────────────────────────

/// Scan `base_dir` for immediate subdirectories that contain a `SKILL.md`,
/// parse each, and insert into `map`. Overwrites existing entries (caller
/// controls load order to set override priority).
///
/// Non-existent `base_dir` is silently ignored (skills dir may not exist yet).
fn load_from_dir(
    base_dir: &Path,
    map: &mut std::collections::HashMap<String, SkillManifest>,
) {
    let entries = match std::fs::read_dir(base_dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
        Err(e) => {
            warn!(
                path = %base_dir.display(),
                error = %e,
                "helios-skill: failed to read skills directory"
            );
            return;
        }
    };

    for entry in entries.flatten() {
        let skill_dir = entry.path();
        if !skill_dir.is_dir() {
            continue;
        }

        let skill_md = skill_dir.join("SKILL.md");
        if !skill_md.exists() {
            continue;
        }

        match parse_skill_md(&skill_dir) {
            Ok(manifest) => {
                map.insert(manifest.name.clone(), manifest);
            }
            Err(e) => {
                warn!(
                    path = %skill_md.display(),
                    error = %e,
                    "helios-skill: skipping malformed SKILL.md"
                );
            }
        }
    }
}

// ── Tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::TempDir;

    use super::*;

    fn make_skill(base: &Path, name: &str, description: &str) {
        let dir = base.join(name);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("SKILL.md"),
            format!(
                "---\nname: {name}\ndescription: {description}\ntriggers: []\n---\nBody of {name}.\n"
            ),
        )
        .unwrap();
    }

    #[test]
    fn test_skill_loader_empty_dir_returns_empty() {
        let tmp = TempDir::new().unwrap();
        let loader = SkillLoader::new(tmp.path().to_owned(), None);
        let skills = loader.load_all().expect("load_all failed");
        assert!(skills.is_empty());
    }

    #[test]
    fn test_skill_loader_loads_valid_skill_md() {
        let tmp = TempDir::new().unwrap();
        make_skill(tmp.path(), "hello", "A greeting skill");
        let loader = SkillLoader::new(tmp.path().to_owned(), None);
        let skills = loader.load_all().expect("load_all failed");
        assert_eq!(skills.len(), 1);
        assert_eq!(skills[0].name, "hello");
        assert_eq!(skills[0].description, "A greeting skill");
    }

    #[test]
    fn test_skill_loader_project_overrides_user_on_name_collision() {
        let user_tmp = TempDir::new().unwrap();
        let proj_tmp = TempDir::new().unwrap();

        make_skill(user_tmp.path(), "shared-skill", "user version");
        make_skill(proj_tmp.path(), "shared-skill", "project version");

        let loader = SkillLoader::new(
            user_tmp.path().to_owned(),
            Some(proj_tmp.path().to_owned()),
        );
        let skills = loader.load_all().expect("load_all failed");

        // Exactly one skill — the project version wins.
        assert_eq!(skills.len(), 1);
        assert_eq!(skills[0].description, "project version");
    }

    #[test]
    fn test_skill_loader_find_by_name() {
        let tmp = TempDir::new().unwrap();
        make_skill(tmp.path(), "target-skill", "Target description");
        make_skill(tmp.path(), "other-skill", "Other description");

        let loader = SkillLoader::new(tmp.path().to_owned(), None);
        let found = loader.find("target-skill");
        assert!(found.is_some());
        assert_eq!(found.unwrap().name, "target-skill");
    }

    #[test]
    fn test_skill_loader_find_returns_none_for_unknown() {
        let tmp = TempDir::new().unwrap();
        make_skill(tmp.path(), "real-skill", "Exists");

        let loader = SkillLoader::new(tmp.path().to_owned(), None);
        assert!(loader.find("nonexistent-skill").is_none());
    }

    #[test]
    fn test_skill_loader_skips_malformed_frontmatter() {
        let tmp = TempDir::new().unwrap();

        // A malformed skill — no frontmatter delimiters.
        let bad_dir = tmp.path().join("bad-skill");
        fs::create_dir_all(&bad_dir).unwrap();
        fs::write(bad_dir.join("SKILL.md"), "This has no frontmatter at all.\n").unwrap();

        // A valid skill alongside the bad one.
        make_skill(tmp.path(), "good-skill", "Good skill");

        let loader = SkillLoader::new(tmp.path().to_owned(), None);
        let skills = loader.load_all().expect("load_all should not fail");

        // Bad skill skipped, good skill loaded.
        assert_eq!(skills.len(), 1);
        assert_eq!(skills[0].name, "good-skill");
    }

    #[test]
    fn test_skill_loader_nonexistent_user_dir_returns_empty() {
        let loader = SkillLoader::new(
            PathBuf::from("/tmp/helios-skill-test-nonexistent-path-xyz"),
            None,
        );
        let skills = loader.load_all().expect("should not error on missing dir");
        assert!(skills.is_empty());
    }
}
