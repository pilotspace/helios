//! Named agent loader — parses `.md` files with YAML frontmatter.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::{ExtensibilityError, Result};

/// A named agent loaded from a `.md` file.
///
/// Named agents provide a reusable persona (system prompt + model choice)
/// that can be referenced from slash commands via `agent: <name>`.
#[derive(Debug, Clone)]
pub struct NamedAgent {
    /// The agent identifier (from frontmatter `name:`).
    pub name: String,
    /// Short description shown in the command palette.
    pub description: String,
    /// Optional model override for this agent.
    pub model: Option<String>,
    /// The system prompt injected at session start.
    pub system_prompt: String,
    /// Default recipe names to activate with this agent.
    pub default_recipes: Vec<String>,
    /// Source file path.
    pub source_path: PathBuf,
}

/// Raw YAML frontmatter for a named-agent `.md` file.
#[derive(Debug, Deserialize)]
struct AgentFrontmatter {
    name: String,
    description: String,
    model: Option<String>,
    system_prompt: Option<String>,
    #[serde(default)]
    default_recipes: Vec<String>,
}

/// Loads all named agent `.md` files from a single directory.
///
/// # Example
/// ```no_run
/// use helios_extensibility::agent_loader::AgentLoader;
/// let loader = AgentLoader::new(".helios/agents");
/// let agents = loader.load_all().unwrap();
/// ```
pub struct AgentLoader {
    dir: PathBuf,
}

impl AgentLoader {
    /// Create a loader that scans `dir` for `*.md` files.
    pub fn new(dir: impl AsRef<Path>) -> Self {
        Self {
            dir: dir.as_ref().to_path_buf(),
        }
    }

    /// Scan the directory and parse every `*.md` file into a [`NamedAgent`].
    pub fn load_all(&self) -> Result<Vec<NamedAgent>> {
        let mut agents = Vec::new();
        if !self.dir.exists() {
            return Ok(agents);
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
            match parse_agent(path) {
                Ok(agent) => agents.push(agent),
                Err(e) => tracing::warn!("skipping agent {:?}: {e}", path),
            }
        }
        Ok(agents)
    }

    /// Find a named agent by exact name match.
    pub fn find(&self, name: &str) -> Result<Option<NamedAgent>> {
        Ok(self.load_all()?.into_iter().find(|a| a.name == name))
    }
}

fn parse_agent(path: &Path) -> Result<NamedAgent> {
    let raw = std::fs::read_to_string(path).map_err(|source| ExtensibilityError::Io {
        path: path.to_path_buf(),
        source,
    })?;

    let matter = gray_matter::Matter::<gray_matter::engine::YAML>::new();
    let parsed = matter.parse::<AgentFrontmatter>(&raw).map_err(|e| {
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

    // system_prompt can come from frontmatter OR from the markdown body.
    let system_prompt = fm
        .system_prompt
        .or_else(|| {
            let body = parsed.content.trim().to_string();
            if body.is_empty() { None } else { Some(body) }
        })
        .unwrap_or_default();

    Ok(NamedAgent {
        name: fm.name,
        description: fm.description,
        model: fm.model,
        system_prompt,
        default_recipes: fm.default_recipes,
        source_path: path.to_path_buf(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_agent_loader_empty_dir_returns_empty() {
        let dir = TempDir::new().unwrap();
        let loader = AgentLoader::new(dir.path());
        assert!(loader.load_all().unwrap().is_empty());
    }

    #[test]
    fn test_agent_system_prompt_from_body() {
        let dir = TempDir::new().unwrap();
        std::fs::write(
            dir.path().join("coder.md"),
            "---\nname: coder\ndescription: Code expert\n---\nYou write excellent Rust.",
        )
        .unwrap();
        let loader = AgentLoader::new(dir.path());
        let agents = loader.load_all().unwrap();
        assert_eq!(agents[0].system_prompt, "You write excellent Rust.");
    }

    #[test]
    fn test_agent_find_by_name() {
        let dir = TempDir::new().unwrap();
        std::fs::write(
            dir.path().join("alpha.md"),
            "---\nname: alpha\ndescription: Alpha agent\n---\n",
        )
        .unwrap();
        let loader = AgentLoader::new(dir.path());
        assert!(loader.find("alpha").unwrap().is_some());
        assert!(loader.find("nonexistent").unwrap().is_none());
    }
}
