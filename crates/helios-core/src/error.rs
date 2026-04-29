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

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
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

    /// Tool execution failure (Phase 4 — PATTERNS §N6 layering).
    #[error(transparent)]
    Tool(#[from] ToolError),

    /// Parse error for ID newtypes and similar.
    #[error(transparent)]
    ParseId(#[from] ParseIdError),

    /// Subagent attempted a tool not in its allowlist (ENG-06 / D-20).
    #[error("tool {tool} not allowed for this subagent")]
    ToolNotAllowed {
        /// Tool name the subagent tried to invoke.
        tool: String,
    },

    /// A blocking hook returned a veto (ENG-07 / D-12 / D-13).
    #[error("hook vetoed: {reason}")]
    HookVetoed {
        /// Human-readable veto reason surfaced by the hook handler.
        reason: String,
    },

    /// Policy cascade resolved to `Deny` (ENG-07 / D-15).
    #[error("policy denied: {reason}")]
    PolicyDenied {
        /// Human-readable denial reason (rule-level explanation).
        reason: String,
    },

    /// Artifact versioning (VCS) failure.
    #[error("vcs error: {reason}")]
    Vcs {
        /// Human-readable reason (already formatted from `VcsError::Display`).
        reason: String,
    },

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

/// Reason a resolved path escaped its cwd. Serialized in
/// [`ToolError::PathEscape`] payloads so the model / TUI can surface the
/// specific escape kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PathEscapeReason {
    /// Input was absolute (e.g., `/etc/passwd`).
    AbsolutePath,
    /// Lexical `..` / `.` components escaped cwd after normalization.
    ParentTraversal,
    /// Joined path does not start with cwd (after lexical clean).
    OutsideCwd,
    /// Symlink resolution escaped cwd (the `tokio::fs::canonicalize` check
    /// disagreed with the lexical-normalization result).
    SymlinkEscape,
    /// Input was empty.
    EmptyPath,
    /// Input contained a byte disallowed in OS paths (e.g., null `\0` on
    /// Unix). Per R-02 (CONTEXT Revisions) — semantically distinct from
    /// parent-traversal; operators triaging alerts need the precise kind.
    InvalidByte,
}

/// Phase-4 tool-execution errors. Every variant maps to
/// [`HeliosError::Tool`] via the `#[from]` conversion.
///
/// Defined in `helios-core::error` (not `helios-tools::error`) per
/// PATTERNS §N6 — `helios-core` cannot depend on `helios-tools` (layered
/// architecture), so the error enum lives here alongside `ModelError` /
/// `MemoryError` / `VerifyFailed` and `helios-tools` re-exports.
#[derive(Debug, Error)]
pub enum ToolError {
    /// Input path escaped the session cwd (see [`PathEscapeReason`]).
    #[error("path escape: {reason:?} for {attempted:?}")]
    PathEscape {
        /// Input path the resolver rejected.
        attempted: PathBuf,
        /// Escape kind (mapped from the defense layer that tripped).
        reason: PathEscapeReason,
    },
    /// `jsonschema` rejected the tool input before dispatch.
    #[error("schema invalid: {detail}")]
    SchemaInvalid {
        /// Formatted validation detail (path + message).
        detail: String,
    },
    /// Filesystem `Grep` fallback required `rg` but the binary was absent.
    #[error("ripgrep not found; install via `brew install ripgrep` or `apt install ripgrep`")]
    RipgrepNotFound,
    /// Tool requires a sandbox handle but `ctx.sandbox` was `None`.
    #[error("sandbox required but not attached to ToolCtx")]
    SandboxRequired,
    /// Feature deferred to a later milestone (e.g., `Bash { run_in_background: true }`).
    #[error("not yet implemented: {feature}")]
    NotYetImplemented {
        /// Feature identifier (short stable string for metrics / dashboards).
        feature: &'static str,
    },
    /// `Edit` could not find `old_string` in the current content.
    #[error("edit old_string not found")]
    EditOldStringNotFound,
    /// Filesystem / subprocess I/O error.
    #[error("I/O error: {0}")]
    IoError(#[from] std::io::Error),
    /// Verifier exceeded its wall-clock budget.
    #[error("verify timeout after {elapsed_ms}ms")]
    VerifyTimeout {
        /// Elapsed time in milliseconds before the timeout trip.
        elapsed_ms: u64,
    },
    /// Verifier output could not be parsed into a structured report.
    #[error("verify parse error: {0}")]
    VerifyParseError(String),
    /// Memory-layer error surfaced through the tool boundary (e.g.,
    /// scratchpad write failed).
    #[error("memory error: {0}")]
    MemoryError(String),
    /// Tool observed `CancellationToken::cancel()` cooperatively.
    #[error("cancelled")]
    Cancelled,
    /// Dispatcher could not resolve the requested tool name.
    #[error("unknown tool: {name}")]
    UnknownTool {
        /// Tool name the dispatcher failed to resolve.
        name: String,
    },

    /// Input file exceeds the per-format size limit.
    ///
    /// Returned by [`FileSizeGuard`] before any parse begins.
    /// The Studio UI renders this as a banner with an "open externally" action.
    ///
    /// [`FileSizeGuard`]: helios_tools::tools::office::FileSizeGuard
    #[error("file too large: {bytes} bytes exceeds limit of {limit} bytes")]
    FileTooLarge {
        /// Actual file size in bytes.
        bytes: u64,
        /// Per-format size limit in bytes.
        limit: u64,
    },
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

    // --- 04-00 Task 3: ToolError + PathEscapeReason --------------------

    use super::{PathEscapeReason, ToolError};

    #[test]
    fn tool_error_variants_exhaustive_match() {
        // Exhaustive match over every ToolError variant. Compile-fail if
        // anyone adds a variant without updating this test.
        let samples: Vec<ToolError> = vec![
            ToolError::PathEscape {
                attempted: std::path::PathBuf::from("/x"),
                reason: PathEscapeReason::AbsolutePath,
            },
            ToolError::SchemaInvalid {
                detail: "bad".into(),
            },
            ToolError::RipgrepNotFound,
            ToolError::SandboxRequired,
            ToolError::NotYetImplemented { feature: "bg" },
            ToolError::EditOldStringNotFound,
            ToolError::IoError(std::io::Error::from(std::io::ErrorKind::NotFound)),
            ToolError::VerifyTimeout { elapsed_ms: 1 },
            ToolError::VerifyParseError("nope".into()),
            ToolError::MemoryError("m".into()),
            ToolError::Cancelled,
            ToolError::UnknownTool { name: "Foo".into() },
            ToolError::FileTooLarge {
                bytes: 1024,
                limit: 512,
            },
        ];
        // Exhaustive discriminant tag per variant — the `match` must cover
        // every arm; adding a variant forces a compile error here.
        let tags: Vec<&'static str> = samples
            .iter()
            .map(|e| match e {
                ToolError::PathEscape { .. } => "path_escape",
                ToolError::SchemaInvalid { .. } => "schema_invalid",
                ToolError::RipgrepNotFound => "ripgrep_not_found",
                ToolError::SandboxRequired => "sandbox_required",
                ToolError::NotYetImplemented { .. } => "not_yet_implemented",
                ToolError::EditOldStringNotFound => "edit_old_string_not_found",
                ToolError::IoError(_) => "io_error",
                ToolError::VerifyTimeout { .. } => "verify_timeout",
                ToolError::VerifyParseError(_) => "verify_parse_error",
                ToolError::MemoryError(_) => "memory_error",
                ToolError::Cancelled => "cancelled",
                ToolError::UnknownTool { .. } => "unknown_tool",
                ToolError::FileTooLarge { .. } => "file_too_large",
            })
            .collect();
        // Every tag is unique.
        let mut uniq = tags.clone();
        uniq.sort_unstable();
        uniq.dedup();
        assert_eq!(tags.len(), uniq.len(), "tags not unique: {tags:?}");
        assert_eq!(tags.len(), 13);
    }

    #[test]
    fn path_escape_reason_serde_roundtrip() {
        let all = [
            PathEscapeReason::AbsolutePath,
            PathEscapeReason::ParentTraversal,
            PathEscapeReason::OutsideCwd,
            PathEscapeReason::SymlinkEscape,
            PathEscapeReason::EmptyPath,
            PathEscapeReason::InvalidByte,
        ];
        for r in all {
            let j = serde_json::to_string(&r).expect("serialize PathEscapeReason");
            let back: PathEscapeReason =
                serde_json::from_str(&j).expect("deserialize PathEscapeReason");
            assert_eq!(r, back);
        }
        // Verify snake_case naming honored (spot-check).
        assert_eq!(
            serde_json::to_string(&PathEscapeReason::InvalidByte).expect("serialize"),
            "\"invalid_byte\""
        );
    }

    #[test]
    fn helios_error_tool_from() {
        let he: HeliosError = ToolError::RipgrepNotFound.into();
        assert!(matches!(he, HeliosError::Tool(ToolError::RipgrepNotFound)));
    }

    #[test]
    fn helios_error_tool_display() {
        let he: HeliosError = ToolError::EditOldStringNotFound.into();
        let s = he.to_string();
        assert!(
            s.contains("edit old_string not found"),
            "unexpected Display: {s}"
        );
    }

    #[test]
    fn tool_error_io_from_std_io() {
        let te: ToolError = std::io::Error::from(std::io::ErrorKind::NotFound).into();
        assert!(matches!(te, ToolError::IoError(_)));
    }
}
