//! VCS error types.
//!
//! [`VcsError`] covers all failure modes of the [`crate::ArtifactStore`] trait.
//! Variants are kept narrow so callers can pattern-match without string
//! inspection. Converts into [`helios_core::error::HeliosError`] at the
//! application boundary.

use thiserror::Error;

/// Errors produced by artifact versioning operations.
#[derive(Debug, Error)]
pub enum VcsError {
    /// The underlying git operation failed (gitoxide or other backend).
    #[error("git error: {0}")]
    GitError(String),

    /// Filesystem I/O failure.
    #[error("I/O error: {0}")]
    IoError(#[from] std::io::Error),

    /// The requested artifact or version was not found.
    #[error("not found: {0}")]
    NotFound(String),

    /// Artifact content exceeds the configured size limit.
    #[error("content too large: {size} bytes exceeds {limit} byte limit")]
    ContentTooLarge {
        /// Actual content size in bytes.
        size: usize,
        /// Configured maximum in bytes.
        limit: usize,
    },

    /// The supplied ref (oid hex string) could not be parsed or resolved.
    #[error("invalid ref: {0}")]
    InvalidRef(String),
}

/// Result alias for VCS operations.
pub type VcsResult<T> = Result<T, VcsError>;

impl From<VcsError> for helios_core::error::HeliosError {
    fn from(e: VcsError) -> Self {
        Self::Vcs {
            reason: e.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::VcsError;

    #[test]
    fn test_vcs_error_display() {
        let cases: Vec<(VcsError, &str)> = vec![
            (
                VcsError::GitError("repo corrupt".into()),
                "git error: repo corrupt",
            ),
            (
                VcsError::IoError(std::io::Error::new(std::io::ErrorKind::NotFound, "gone")),
                "I/O error: gone",
            ),
            (
                VcsError::NotFound("artifact_42".into()),
                "not found: artifact_42",
            ),
            (
                VcsError::ContentTooLarge {
                    size: 20_000_000,
                    limit: 10_000_000,
                },
                "content too large: 20000000 bytes exceeds 10000000 byte limit",
            ),
            (
                VcsError::InvalidRef("not-hex".into()),
                "invalid ref: not-hex",
            ),
        ];
        for (err, expected) in cases {
            assert_eq!(err.to_string(), expected, "VcsError Display mismatch");
        }
    }
}
