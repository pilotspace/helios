//! Unified error type for the `helios-extensibility` crate.

use std::path::PathBuf;

use thiserror::Error;

/// All failure modes produced by extensibility loaders.
#[derive(Debug, Error)]
pub enum ExtensibilityError {
    /// A required frontmatter field is missing or has the wrong type.
    #[error("frontmatter field '{field}' missing or invalid in {path}")]
    FrontmatterInvalid {
        /// The name of the missing or malformed field.
        field: &'static str,
        /// The file that contained the bad frontmatter.
        path: PathBuf,
    },

    /// The YAML/TOML/JSON inside a frontmatter block failed to parse.
    #[error("failed to parse frontmatter in {path}: {reason}")]
    FrontmatterParse {
        /// The file that failed to parse.
        path: PathBuf,
        /// The underlying parse error message.
        reason: String,
    },

    /// A `hooks.json` or equivalent config file failed to deserialise.
    #[error("failed to parse hook config at {path}: {reason}")]
    HookConfigParse {
        /// The hook config file path.
        path: PathBuf,
        /// The underlying parse error message.
        reason: String,
    },

    /// A settings file (TOML) failed to deserialise.
    #[error("failed to parse settings file at {path}: {reason}")]
    SettingsParse {
        /// The settings file path.
        path: PathBuf,
        /// The underlying parse error message.
        reason: String,
    },

    /// An underlying filesystem I/O error.
    #[error("I/O error reading {path}: {source}")]
    Io {
        /// The path that caused the I/O failure.
        path: PathBuf,
        /// The underlying I/O error.
        #[source]
        source: std::io::Error,
    },
}
