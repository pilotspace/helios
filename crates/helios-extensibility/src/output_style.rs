//! Output style loader — parses `.md` files into formatting profiles.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::{ExtensibilityError, Result};

/// An output style loaded from a `.md` file.
///
/// Output styles are formatting profiles applied to assistant responses.
/// The `prompt` field is prepended to the system prompt when the style is active.
#[derive(Debug, Clone)]
pub struct OutputStyle {
    /// The style name (from frontmatter `name:`, or filename without `.md`).
    pub name: String,
    /// Short description for the command palette.
    pub description: String,
    /// The style prompt injected into the session.
    pub prompt: String,
    /// Whether to preserve existing coding instructions.
    pub keep_coding_instructions: bool,
    /// Source file path.
    pub source_path: PathBuf,
}

/// Raw YAML frontmatter for an output-style `.md` file.
#[derive(Debug, Deserialize)]
struct OutputStyleFrontmatter {
    name: Option<String>,
    #[serde(default)]
    description: String,
    #[serde(default)]
    keep_coding_instructions: bool,
}

/// Loads all output-style `.md` files from a single directory.
///
/// # Example
/// ```no_run
/// use helios_extensibility::output_style::OutputStyleLoader;
/// let loader = OutputStyleLoader::new(".helios/output-styles");
/// let styles = loader.load_all().unwrap();
/// ```
pub struct OutputStyleLoader {
    dir: PathBuf,
}

impl OutputStyleLoader {
    /// Create a loader that scans `dir` for `*.md` files.
    pub fn new(dir: impl AsRef<Path>) -> Self {
        Self {
            dir: dir.as_ref().to_path_buf(),
        }
    }

    /// Scan the directory and parse every `*.md` file.
    pub fn load_all(&self) -> Result<Vec<OutputStyle>> {
        let mut styles = Vec::new();
        if !self.dir.exists() {
            return Ok(styles);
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
            match parse_style(path) {
                Ok(style) => styles.push(style),
                Err(e) => tracing::warn!("skipping output style {:?}: {e}", path),
            }
        }
        Ok(styles)
    }
}

fn parse_style(path: &Path) -> Result<OutputStyle> {
    let raw = std::fs::read_to_string(path).map_err(|source| ExtensibilityError::Io {
        path: path.to_path_buf(),
        source,
    })?;

    let matter = gray_matter::Matter::<gray_matter::engine::YAML>::new();

    // Filename stem as fallback name.
    let file_stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("unknown")
        .to_string();

    // Try to parse with frontmatter type; if data is None, treat entire file as prompt.
    let parsed = matter.parse::<OutputStyleFrontmatter>(&raw).map_err(|e| {
        ExtensibilityError::FrontmatterParse {
            path: path.to_path_buf(),
            reason: e.to_string(),
        }
    })?;

    let (fm, prompt) = if let Some(fm) = parsed.data {
        (fm, parsed.content.trim().to_string())
    } else {
        // No frontmatter — entire file is the prompt; use filename as name.
        let fm = OutputStyleFrontmatter {
            name: None,
            description: String::new(),
            keep_coding_instructions: false,
        };
        (fm, raw.trim().to_string())
    };

    Ok(OutputStyle {
        name: fm.name.unwrap_or(file_stem),
        description: fm.description,
        keep_coding_instructions: fm.keep_coding_instructions,
        prompt,
        source_path: path.to_path_buf(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_style_loader_empty_dir() {
        let dir = TempDir::new().unwrap();
        let loader = OutputStyleLoader::new(dir.path());
        assert!(loader.load_all().unwrap().is_empty());
    }

    #[test]
    fn test_style_fallback_name_from_filename() {
        let dir = TempDir::new().unwrap();
        std::fs::write(dir.path().join("verbose.md"), "Be very verbose.").unwrap();
        let loader = OutputStyleLoader::new(dir.path());
        let styles = loader.load_all().unwrap();
        assert_eq!(styles[0].name, "verbose");
        assert_eq!(styles[0].prompt, "Be very verbose.");
    }

    #[test]
    fn test_style_keep_coding_instructions_default_false() {
        let dir = TempDir::new().unwrap();
        std::fs::write(
            dir.path().join("concise.md"),
            "---\nname: concise\ndescription: Terse\n---\nBe brief.",
        )
        .unwrap();
        let loader = OutputStyleLoader::new(dir.path());
        let styles = loader.load_all().unwrap();
        assert!(!styles[0].keep_coding_instructions);
    }
}
