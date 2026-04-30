//! SKILL.md frontmatter parsing and [`SkillManifest`] definition.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::error::{SkillError, SkillResult};

// ── Raw YAML shape (internal) ────────────────────────────────────────────────

/// Deserialization target for the YAML frontmatter block.
#[derive(Debug, Deserialize)]
struct RawFrontmatter {
    name: Option<String>,
    description: Option<String>,
    #[serde(default)]
    triggers: Vec<String>,
    model: Option<String>,
}

// ── Public type ──────────────────────────────────────────────────────────────

/// Parsed representation of a single `SKILL.md` file.
///
/// The `system_prompt` field contains the markdown body of the file with
/// `{{skill.dir}}` tokens already interpolated to the absolute skill directory.
#[derive(Debug, Clone)]
pub struct SkillManifest {
    /// Canonical skill name (from the `name:` frontmatter field).
    pub name: String,
    /// One-liner description shown in the command palette.
    pub description: String,
    /// Trigger keywords that activate this skill.
    pub triggers: Vec<String>,
    /// Optional model override (e.g., `claude-opus-4-7`).
    pub model: Option<String>,
    /// System-prompt prefix injected at the start of the Plan phase.
    /// `{{skill.dir}}` has already been replaced with the absolute path.
    pub system_prompt: String,
    /// Absolute path to the skill's directory (parent of `SKILL.md`).
    pub dir: PathBuf,
}

// ── Parsing ──────────────────────────────────────────────────────────────────

/// Splits a `SKILL.md` file into the raw YAML frontmatter and markdown body.
///
/// Expects:
/// ```text
/// ---
/// <yaml>
/// ---
/// <body>
/// ```
fn split_frontmatter<'a>(content: &'a str, path: &Path) -> SkillResult<(&'a str, &'a str)> {
    // The file must start with "---\n" (or "---\r\n").
    let after_open = content
        .strip_prefix("---\n")
        .or_else(|| content.strip_prefix("---\r\n"))
        .ok_or_else(|| SkillError::MissingFrontmatter {
            path: path.to_owned(),
        })?;

    // Find the closing "---" delimiter on its own line.
    let close_marker = "\n---";
    let close_pos =
        after_open
            .find(close_marker)
            .ok_or_else(|| SkillError::MissingFrontmatter {
                path: path.to_owned(),
            })?;

    let yaml_block = &after_open[..close_pos];
    // Skip past "\n---" and any trailing newline.
    let rest = &after_open[close_pos + close_marker.len()..];
    let body = rest.strip_prefix('\n').unwrap_or(rest);

    Ok((yaml_block, body))
}

/// Parse a `SKILL.md` file at `skill_dir/SKILL.md`.
///
/// `skill_dir` must be an absolute path to the directory that contains the
/// `SKILL.md` file. It is used both to locate the file and to perform
/// `{{skill.dir}}` interpolation in the body.
pub fn parse_skill_md(skill_dir: &Path) -> SkillResult<SkillManifest> {
    let file_path = skill_dir.join("SKILL.md");

    let content = std::fs::read_to_string(&file_path).map_err(|e| SkillError::Io {
        path: file_path.clone(),
        source: e,
    })?;

    let (yaml_block, body) = split_frontmatter(&content, &file_path)?;

    let raw: RawFrontmatter =
        serde_yaml_neo::from_str(yaml_block).map_err(|e| SkillError::InvalidYaml {
            path: file_path.clone(),
            reason: e.to_string(),
        })?;

    let name =
        raw.name
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| SkillError::MissingField {
                path: file_path.clone(),
                field: "name",
            })?;

    let description = raw
        .description
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| SkillError::MissingField {
            path: file_path.clone(),
            field: "description",
        })?;

    // Interpolate {{skill.dir}} with the absolute directory path.
    let dir_str = skill_dir.to_string_lossy();
    let system_prompt = body.replace("{{skill.dir}}", &dir_str);

    Ok(SkillManifest {
        name,
        description,
        triggers: raw.triggers,
        model: raw.model,
        system_prompt,
        dir: skill_dir.to_owned(),
    })
}

// ── Tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::TempDir;

    use super::*;

    fn write_skill(dir: &Path, content: &str) {
        fs::write(dir.join("SKILL.md"), content).unwrap();
    }

    #[test]
    fn test_skill_manifest_parses_frontmatter() {
        let tmp = TempDir::new().unwrap();
        write_skill(
            tmp.path(),
            "---\nname: my-skill\ndescription: A test skill\ntriggers: [foo, bar]\n---\nBody here.\n",
        );
        let m = parse_skill_md(tmp.path()).expect("parse failed");
        assert_eq!(m.name, "my-skill");
        assert_eq!(m.description, "A test skill");
        assert_eq!(m.triggers, vec!["foo", "bar"]);
        assert!(m.model.is_none());
    }

    #[test]
    fn test_skill_manifest_body_is_system_prompt() {
        let tmp = TempDir::new().unwrap();
        write_skill(
            tmp.path(),
            "---\nname: n\ndescription: d\n---\nThis is the system prompt.\n",
        );
        let m = parse_skill_md(tmp.path()).expect("parse failed");
        assert_eq!(m.system_prompt, "This is the system prompt.\n");
    }

    #[test]
    fn test_skill_manifest_skill_dir_interpolation() {
        let tmp = TempDir::new().unwrap();
        write_skill(
            tmp.path(),
            "---\nname: n\ndescription: d\n---\nFiles at {{skill.dir}}/src.\n",
        );
        let m = parse_skill_md(tmp.path()).expect("parse failed");
        let expected = format!("Files at {}/src.\n", tmp.path().display());
        assert_eq!(m.system_prompt, expected);
    }

    #[test]
    fn test_skill_manifest_triggers_list() {
        let tmp = TempDir::new().unwrap();
        write_skill(
            tmp.path(),
            "---\nname: n\ndescription: d\ntriggers: [alpha, beta, gamma]\n---\n",
        );
        let m = parse_skill_md(tmp.path()).expect("parse failed");
        assert_eq!(m.triggers, vec!["alpha", "beta", "gamma"]);
    }

    #[test]
    fn test_parse_skill_md_missing_frontmatter_errors() {
        let tmp = TempDir::new().unwrap();
        write_skill(tmp.path(), "No frontmatter here.\n");
        let err = parse_skill_md(tmp.path()).unwrap_err();
        assert!(
            matches!(err, SkillError::MissingFrontmatter { .. }),
            "expected MissingFrontmatter, got {err:?}"
        );
    }

    #[test]
    fn test_parse_skill_md_invalid_yaml_errors() {
        let tmp = TempDir::new().unwrap();
        write_skill(tmp.path(), "---\n: bad: yaml: [\n---\nbody\n");
        let err = parse_skill_md(tmp.path()).unwrap_err();
        assert!(
            matches!(err, SkillError::InvalidYaml { .. }),
            "expected InvalidYaml, got {err:?}"
        );
    }

    #[test]
    fn test_parse_skill_md_missing_name_field_errors() {
        let tmp = TempDir::new().unwrap();
        write_skill(tmp.path(), "---\ndescription: d\n---\nbody\n");
        let err = parse_skill_md(tmp.path()).unwrap_err();
        assert!(
            matches!(err, SkillError::MissingField { field: "name", .. }),
            "expected MissingField(name), got {err:?}"
        );
    }

    #[test]
    fn test_manifest_optional_model_field() {
        let tmp = TempDir::new().unwrap();
        write_skill(
            tmp.path(),
            "---\nname: n\ndescription: d\nmodel: claude-opus-4-7\n---\nbody\n",
        );
        let m = parse_skill_md(tmp.path()).expect("parse failed");
        assert_eq!(m.model.as_deref(), Some("claude-opus-4-7"));
    }
}
