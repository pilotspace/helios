//! Error types for the `helios-skill` crate.

use std::path::PathBuf;

use thiserror::Error;

/// Result alias for all `helios-skill` public APIs.
pub type SkillResult<T> = Result<T, SkillError>;

/// Errors produced by skill loading and manifest parsing.
#[derive(Debug, Error)]
pub enum SkillError {
    /// Could not read a SKILL.md file or the skills directory.
    #[error("I/O error reading {path}: {source}")]
    Io {
        /// Path that triggered the I/O failure.
        path: PathBuf,
        /// Underlying OS error.
        #[source]
        source: std::io::Error,
    },

    /// SKILL.md file is missing the required `---` frontmatter delimiters.
    #[error("SKILL.md at {path} is missing frontmatter delimiters '---'")]
    MissingFrontmatter {
        /// Path of the malformed file.
        path: PathBuf,
    },

    /// YAML inside the frontmatter could not be parsed.
    #[error("SKILL.md at {path} has invalid YAML frontmatter: {reason}")]
    InvalidYaml {
        /// Path of the malformed file.
        path: PathBuf,
        /// Formatted parser error.
        reason: String,
    },

    /// A required frontmatter field (`name`, `description`) was absent or empty.
    #[error("SKILL.md at {path} is missing required field '{field}'")]
    MissingField {
        /// Path of the malformed file.
        path: PathBuf,
        /// Name of the missing/empty field.
        field: &'static str,
    },
}
