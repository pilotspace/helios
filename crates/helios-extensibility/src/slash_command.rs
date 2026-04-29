//! Slash command loader — parses `.md` files with YAML frontmatter.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::{ExtensibilityError, Result};

/// A parsed slash command loaded from a `.md` file.
#[derive(Debug, Clone)]
pub struct SlashCommand {
    /// The command name (from frontmatter `name:`).
    pub name: String,
    /// Short description shown in the command palette.
    pub description: String,
    /// Argument names declared in frontmatter `args:`.
    pub args: Vec<String>,
    /// Optional model override.
    pub model: Option<String>,
    /// The prompt body template (everything after the `---` block).
    pub body: String,
    /// The file path this command was loaded from.
    pub source_path: PathBuf,
}

/// Raw YAML frontmatter shape for a slash command `.md` file.
#[derive(Debug, Deserialize)]
struct SlashCommandFrontmatter {
    name: String,
    description: String,
    #[serde(default)]
    args: Vec<String>,
    model: Option<String>,
}

/// Loads all slash command `.md` files from a single directory.
///
/// # Example
/// ```no_run
/// use helios_extensibility::slash_command::SlashCommandLoader;
/// let loader = SlashCommandLoader::new(".helios/commands");
/// let commands = loader.load_all().unwrap();
/// ```
pub struct SlashCommandLoader {
    dir: PathBuf,
}

impl SlashCommandLoader {
    /// Create a loader that scans `dir` for `*.md` files.
    pub fn new(dir: impl AsRef<Path>) -> Self {
        Self {
            dir: dir.as_ref().to_path_buf(),
        }
    }

    /// Scan the directory and parse every `*.md` file.
    ///
    /// Files with malformed frontmatter are skipped with a `tracing::warn`.
    pub fn load_all(&self) -> Result<Vec<SlashCommand>> {
        let mut commands = Vec::new();
        if !self.dir.exists() {
            return Ok(commands);
        }
        for entry in walkdir::WalkDir::new(&self.dir)
            .max_depth(1)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("md") {
                continue;
            }
            match parse_slash_command(path) {
                Ok(cmd) => commands.push(cmd),
                Err(e) => tracing::warn!("skipping {:?}: {e}", path),
            }
        }
        Ok(commands)
    }
}

fn parse_slash_command(path: &Path) -> Result<SlashCommand> {
    let raw = std::fs::read_to_string(path).map_err(|source| ExtensibilityError::Io {
        path: path.to_path_buf(),
        source,
    })?;

    let matter = gray_matter::Matter::<gray_matter::engine::YAML>::new();
    let parsed = matter.parse::<SlashCommandFrontmatter>(&raw).map_err(|e| {
        ExtensibilityError::FrontmatterParse {
            path: path.to_path_buf(),
            reason: e.to_string(),
        }
    })?;

    let fm = parsed
        .data
        .ok_or_else(|| ExtensibilityError::FrontmatterInvalid {
            field: "frontmatter",
            path: path.to_path_buf(),
        })?;

    Ok(SlashCommand {
        name: fm.name,
        description: fm.description,
        args: fm.args,
        model: fm.model,
        body: parsed.content.trim().to_string(),
        source_path: path.to_path_buf(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_loader_empty_dir_returns_empty() {
        let dir = TempDir::new().unwrap();
        let loader = SlashCommandLoader::new(dir.path());
        let result = loader.load_all().unwrap();
        assert!(result.is_empty());
    }

    #[test]
    fn test_loader_skips_non_md_files() {
        let dir = TempDir::new().unwrap();
        std::fs::write(dir.path().join("ignore.txt"), "not markdown").unwrap();
        let loader = SlashCommandLoader::new(dir.path());
        let result = loader.load_all().unwrap();
        assert!(result.is_empty());
    }

    #[test]
    fn test_loader_nonexistent_dir_returns_empty() {
        let loader = SlashCommandLoader::new("/nonexistent/path/that/does/not/exist");
        let result = loader.load_all().unwrap();
        assert!(result.is_empty());
    }
}
