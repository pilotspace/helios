//! Error types for the `helios-treesitter` crate.
//!
//! [`TsError`] covers all failure modes surfaced by the code-intelligence
//! facade. Consumers should match on these variants rather than on the
//! underlying `tree-sitter` types.

use std::path::PathBuf;

use thiserror::Error;

/// All errors that can be produced by `helios-treesitter`.
#[derive(Debug, Error)]
pub enum TsError {
    /// The parser failed to produce a complete AST (tree-sitter returns `None`
    /// from `Parser::parse` when cancelled or when the source is too large).
    #[error("parse failed for {path:?}: {reason}")]
    ParseFailed {
        /// The file path being parsed, if available.
        path: Option<PathBuf>,
        /// Human-readable reason for the failure.
        reason: String,
    },

    /// No language plugin is registered for the requested language ID or file
    /// extension. The plaintext fallback is returned instead.
    #[error("no plugin registered for language '{0}'")]
    UnknownLanguage(String),

    /// Cache I/O error (read or write failed).
    #[error("cache I/O error at {path:?}: {source}")]
    CacheIo {
        /// Path of the cache file or directory involved.
        path: PathBuf,
        /// The underlying I/O error.
        #[source]
        source: std::io::Error,
    },

    /// Cache deserialization error (the cached JSON is corrupt or schema
    /// changed; caller should evict the entry and re-parse).
    #[error("cache deserialization failed: {0}")]
    CacheDeser(#[from] serde_json::Error),

    /// A `tokio::task::spawn_blocking` join error (the blocking task panicked).
    #[error("blocking parse task panicked: {0}")]
    BlockingTaskPanicked(String),
}

/// Convenience alias for `Result<T, TsError>`.
pub type TsResult<T> = Result<T, TsError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_failed_display() {
        let e = TsError::ParseFailed {
            path: Some(PathBuf::from("/foo/bar.rs")),
            reason: "cancelled".into(),
        };
        let msg = e.to_string();
        assert!(msg.contains("bar.rs"), "display must include path: {msg}");
        assert!(
            msg.contains("cancelled"),
            "display must include reason: {msg}"
        );
    }

    #[test]
    fn test_unknown_language_display() {
        let e = TsError::UnknownLanguage("brainf**k".into());
        let msg = e.to_string();
        assert!(
            msg.contains("brainf"),
            "display must include language id: {msg}"
        );
    }

    #[test]
    fn test_cache_io_source_chain() {
        let io_err = std::io::Error::new(std::io::ErrorKind::NotFound, "file not found");
        let e = TsError::CacheIo {
            path: PathBuf::from("/cache/entry.json"),
            source: io_err,
        };
        // Verify the `source` chain is intact — `std::error::Error::source()` must be `Some`.
        use std::error::Error as StdError;
        assert!(
            e.source().is_some(),
            "CacheIo must expose inner io::Error via source()"
        );
    }
}
