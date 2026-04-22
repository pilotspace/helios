//! Helios error hierarchy.
//!
//! [`HeliosError`] is the top-level error every public library function returns
//! (wrapped in [`HeliosResult`]). Leaf variants are distinct newtype structs so
//! downstream phases can pattern-match on (e.g.) `HeliosError::Model(_)` without
//! inspecting string payloads, and so sub-error types can evolve independently.
//!
//! Conversion conventions:
//! - Every sub-error implements `From<SubError> for HeliosError` via `#[from]`.
//! - Callers use `?` freely; no manual `.map_err()` chains required.
//! - `helios-core` does NOT pull in `anyhow` — it surfaces through binary crates
//!   only.
//! - There is no `impl From<String> for HeliosError` — forcing callers to name
//!   a sub-error keeps the error taxonomy clean.

use thiserror::Error;

/// Result alias used throughout Helios.
pub type HeliosResult<T> = Result<T, HeliosError>;

/// Top-level Helios error. Downstream phases surface only this type.
#[derive(Debug, Error)]
pub enum HeliosError {
    /// A session was requested but does not exist in the active registry.
    #[error("session {id} not found")]
    SessionNotFound {
        /// Session identifier that could not be located.
        id: crate::id::SessionId,
    },

    /// A tool name was requested but not registered in the dispatcher.
    #[error("tool {name} not registered")]
    ToolNotFound {
        /// Unregistered tool name.
        name: String,
    },

    /// Permission denied by the 5-layer cascade (deny > hook > allow > mode > ask).
    #[error(transparent)]
    PermissionDenied(#[from] PermissionDenied),

    /// Stream watchdog fired — no event (not even `:ping`) for the idle budget.
    #[error(transparent)]
    StreamTimeout(#[from] StreamTimeout),

    /// Subagent depth cap exceeded (default cap = 3).
    #[error(transparent)]
    DepthCap(#[from] DepthCap),

    /// Loop exceeded `max_turns` without reaching `Finished` (default 50).
    #[error(transparent)]
    MaxTurns(#[from] MaxTurns),

    /// Cancellation was requested (`CancellationToken::cancel()`).
    #[error(transparent)]
    Cancelled(#[from] Cancelled),

    /// Model provider error (network, decode, rate limit, API-surfaced).
    #[error(transparent)]
    Model(#[from] ModelError),

    /// Memory layer error (Lunaris wrap).
    #[error(transparent)]
    Memory(#[from] MemoryError),

    /// Sandbox error (`CubeSandbox` or `LocalPty`).
    #[error(transparent)]
    Sandbox(#[from] SandboxError),

    /// Verifier reported failure (structured, not a runtime error — surfaced so
    /// the Reflect phase can branch).
    #[error(transparent)]
    VerifyFailed(#[from] VerifyFailed),

    /// Parse error for ID newtypes and similar.
    #[error(transparent)]
    ParseId(#[from] ParseIdError),

    /// Underlying I/O error.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// Permission cascade denied the call.
#[derive(Debug, Error)]
#[error("permission denied: {reason}")]
pub struct PermissionDenied {
    /// Human-readable denial reason (already formatted for UI display).
    pub reason: String,
}

/// Stream watchdog tripped — no event for the idle budget.
#[derive(Debug, Error)]
#[error("stream watchdog timeout after {elapsed_ms}ms")]
pub struct StreamTimeout {
    /// Elapsed time in milliseconds between the last event and the trip.
    pub elapsed_ms: u64,
}

/// Subagent recursion depth exceeded the configured cap.
#[derive(Debug, Error)]
#[error("subagent depth cap reached ({max})")]
pub struct DepthCap {
    /// Configured maximum subagent depth (inclusive).
    pub max: u8,
}

/// Agent loop exceeded its turn budget without finishing.
#[derive(Debug, Error)]
#[error("loop exceeded {limit} turns without finishing")]
pub struct MaxTurns {
    /// Configured maximum number of agent turns.
    pub limit: u32,
}

/// Operation was cancelled via the cancellation token.
#[derive(Debug, Error)]
#[error("operation cancelled")]
pub struct Cancelled;

/// Model-provider error (network, decode, rate limit, API-surfaced).
#[derive(Debug, Error)]
#[error("model provider error: {0}")]
pub struct ModelError(pub String);

/// Memory-layer error (Lunaris wrap).
#[derive(Debug, Error)]
#[error("memory layer error: {0}")]
pub struct MemoryError(pub String);

/// Sandbox error (`CubeSandbox` or `LocalPty`).
#[derive(Debug, Error)]
#[error("sandbox error: {0}")]
pub struct SandboxError(pub String);

/// Verifier reported a structured failure.
#[derive(Debug, Error)]
pub enum VerifyFailed {
    /// Test runner ran but one or more tests failed.
    #[error("verify reported failure: {passed} passed, {failed} failed")]
    TestFailure {
        /// Number of tests that passed.
        passed: u32,
        /// Number of tests that failed.
        failed: u32,
    },
    /// Verify step timed out inside the sandbox.
    #[error("verify timed out after {elapsed_ms}ms")]
    Timeout {
        /// Elapsed time in milliseconds before the timeout trip.
        elapsed_ms: u64,
    },
    /// Verify step could not complete because the sandbox itself errored.
    #[error("verify sandbox error: {0}")]
    Sandbox(String),
}

/// Parse error for ID newtypes generated by the `id_type!` macro.
#[derive(Debug, Error)]
pub enum ParseIdError {
    /// Input string did not begin with the expected `{prefix}_` marker.
    #[error("ID missing expected prefix '{expected}', got '{found}'")]
    MissingPrefix {
        /// Prefix the parser expected (including the `_` separator).
        expected: String,
        /// The actual input that failed to parse.
        found: String,
    },
    /// Prefix stripped cleanly, but the backing type (`Uuid` / `Ulid`) rejected
    /// the body.
    #[error("invalid ID body: {inner}")]
    InvalidBody {
        /// Inner parser error (already `Display`-formatted).
        inner: String,
    },
}

#[cfg(test)]
mod tests {
    use super::{HeliosError, ModelError, ParseIdError, PermissionDenied, VerifyFailed};

    #[test]
    fn test_helios_error_from_model_error() {
        let e: HeliosError = ModelError("oops".into()).into();
        assert!(matches!(e, HeliosError::Model(_)));
    }

    #[test]
    fn test_permission_denied_display() {
        let pd = PermissionDenied {
            reason: "deny-by-policy".into(),
        };
        let msg = pd.to_string();
        assert!(msg.contains("deny-by-policy"), "Display lost reason: {msg}");
    }

    #[test]
    fn test_verify_failed_variants_distinct() {
        let f = VerifyFailed::TestFailure {
            passed: 7,
            failed: 2,
        };
        let t = VerifyFailed::Timeout { elapsed_ms: 5_000 };
        assert!(matches!(f, VerifyFailed::TestFailure { .. }));
        assert!(matches!(t, VerifyFailed::Timeout { .. }));
        assert_ne!(format!("{f:?}"), format!("{t:?}"));
    }

    #[test]
    fn test_parse_id_error_missing_prefix_display() {
        let e = ParseIdError::MissingPrefix {
            expected: "sess_".into(),
            found: "deadbeef".into(),
        };
        let s = e.to_string();
        assert!(s.contains("sess_"));
        assert!(s.contains("deadbeef"));
    }

    #[test]
    fn test_helios_error_io_from_std_io() {
        let io = std::io::Error::new(std::io::ErrorKind::NotFound, "nope");
        let e: HeliosError = io.into();
        assert!(matches!(e, HeliosError::Io(_)));
        assert!(e.to_string().starts_with("I/O error:"));
    }
}
