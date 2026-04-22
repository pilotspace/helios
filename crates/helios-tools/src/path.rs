//! Path-traversal defense per Phase 4 CONTEXT §D-09.
//!
//! [`resolve_under(cwd, input)`] runs a 5-stage check before returning a
//! canonical absolute path under `cwd`:
//!
//! 1. **Empty + null-byte gate.** `""` → [`PathEscapeReason::EmptyPath`];
//!    any `\0` byte → [`PathEscapeReason::InvalidByte`] (R-02 — distinct
//!    from traversal for accurate audit logs).
//! 2. **Absolute-path gate.** Input starting with `/` →
//!    [`PathEscapeReason::AbsolutePath`].
//! 3. **Lexical normalization.** `path_clean::PathClean::clean` resolves
//!    `.` / `..` lexically — any surviving `..` component after cleaning
//!    means the input tried to escape cwd → [`PathEscapeReason::ParentTraversal`].
//! 4. **Containment.** After joining with cwd and re-cleaning, the result
//!    MUST start with the *canonical* cwd; otherwise
//!    [`PathEscapeReason::OutsideCwd`]. Callers SHOULD canonicalize cwd
//!    before invoking this function (tempfile tests do so explicitly).
//! 5. **Symlink resolution (async).** [`tokio::fs::canonicalize`] on the
//!    joined path MUST yield a path under cwd's canonical form. When the
//!    target does not yet exist (Write creating a new file), canonicalize
//!    the parent instead and require parent under cwd.
//!
//! Defense-in-depth: Phase 6 sandbox isolates the filesystem, but
//! `LocalPtySandbox` (macOS / non-KVM-Linux dev mode) has no FS isolation —
//! this function is the ONLY guard there.

use std::path::{Path, PathBuf};

use helios_core::error::{HeliosError, HeliosResult, PathEscapeReason, ToolError};
use path_clean::PathClean;

fn escape(attempted: &Path, reason: PathEscapeReason) -> HeliosError {
    HeliosError::Tool(ToolError::PathEscape {
        attempted: attempted.to_path_buf(),
        reason,
    })
}

/// Resolve `input` as a cwd-relative path, rejecting every escape vector.
///
/// See module docs for the 5-stage algorithm.
///
/// # Errors
///
/// Returns [`HeliosError::Tool`] wrapping [`ToolError::PathEscape`] for any
/// traversal / absolute-path / symlink escape. Wraps I/O errors from
/// [`tokio::fs::canonicalize`] via [`ToolError::IoError`] when `cwd` itself
/// cannot be canonicalized.
///
/// # Arguments
///
/// * `cwd` — project root. **Caller-canonicalized recommended.** The function
///   re-canonicalizes internally for the symlink containment check.
/// * `input` — untrusted relative path (e.g. from a `Read` tool call).
pub async fn resolve_under(cwd: &Path, input: &str) -> HeliosResult<PathBuf> {
    // Stage 1: empty + null-byte gate.
    if input.is_empty() {
        return Err(escape(Path::new(""), PathEscapeReason::EmptyPath));
    }
    if input.contains('\0') {
        return Err(escape(Path::new(input), PathEscapeReason::InvalidByte));
    }

    let input_path = Path::new(input);

    // Stage 2: absolute rejection.
    if input_path.is_absolute() {
        return Err(escape(input_path, PathEscapeReason::AbsolutePath));
    }

    // Stage 3: lexical normalization via path-clean.
    let cleaned = input_path.clean();
    if cleaned
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(escape(&cleaned, PathEscapeReason::ParentTraversal));
    }

    // Stage 4: join + lexical containment check. We compare against the
    // CANONICAL cwd (not the raw one) because platforms like macOS alias
    // `/tmp` → `/private/tmp`; a naive `joined.starts_with(cwd)` would
    // false-negative on every tempfile test.
    let canonical_cwd = tokio::fs::canonicalize(cwd)
        .await
        .map_err(ToolError::IoError)?;
    let joined = canonical_cwd.join(&cleaned);
    let joined_clean = joined.clean();
    if !joined_clean.starts_with(&canonical_cwd) {
        return Err(escape(&joined_clean, PathEscapeReason::OutsideCwd));
    }

    // Stage 5: symlink canonicalization. If the target exists, its canonical
    // path MUST live under canonical cwd. If it does not exist (Write
    // creating a new file), fall back to canonicalizing the parent.
    if let Ok(canonical) = tokio::fs::canonicalize(&joined_clean).await {
        if !canonical.starts_with(&canonical_cwd) {
            return Err(escape(&canonical, PathEscapeReason::SymlinkEscape));
        }
        return Ok(canonical);
    }
    // Target missing — validate the parent directory's canonical path is
    // still under cwd so we don't allow `cwd/symlink-to-elsewhere/new_file.rs`.
    if let Some(parent) = joined_clean.parent() {
        let canonical_parent = tokio::fs::canonicalize(parent)
            .await
            .map_err(ToolError::IoError)?;
        if !canonical_parent.starts_with(&canonical_cwd) {
            return Err(escape(&canonical_parent, PathEscapeReason::SymlinkEscape));
        }
    }
    Ok(joined_clean)
}

#[cfg(test)]
mod tests {
    use super::*;
    use helios_core::error::HeliosError;
    use tempfile::TempDir;

    fn assert_escape(err: HeliosError, expected: PathEscapeReason) {
        match err {
            HeliosError::Tool(ToolError::PathEscape { reason, .. }) => {
                assert_eq!(
                    std::mem::discriminant(&reason),
                    std::mem::discriminant(&expected),
                    "expected {expected:?}, got {reason:?}"
                );
            },
            other => panic!("expected PathEscape, got {other:?}"),
        }
    }

    async fn temp_cwd() -> (TempDir, PathBuf) {
        let tmp = TempDir::new().expect("tempdir");
        // Canonicalize so macOS /private/tmp aliasing does not bite.
        let canonical = tokio::fs::canonicalize(tmp.path())
            .await
            .expect("canonicalize tempdir");
        (tmp, canonical)
    }

    #[tokio::test]
    async fn test_rejects_empty_path() {
        let (_tmp, cwd) = temp_cwd().await;
        let err = resolve_under(&cwd, "")
            .await
            .expect_err("empty must escape");
        assert_escape(err, PathEscapeReason::EmptyPath);
    }

    #[tokio::test]
    async fn test_rejects_absolute_path() {
        let (_tmp, cwd) = temp_cwd().await;
        let err = resolve_under(&cwd, "/etc/passwd")
            .await
            .expect_err("absolute must escape");
        assert_escape(err, PathEscapeReason::AbsolutePath);
    }

    #[tokio::test]
    async fn test_rejects_parent_traversal() {
        let (_tmp, cwd) = temp_cwd().await;
        let err = resolve_under(&cwd, "../etc/passwd")
            .await
            .expect_err("parent must escape");
        assert_escape(err, PathEscapeReason::ParentTraversal);
    }

    #[tokio::test]
    async fn test_rejects_deep_parent_traversal() {
        let (_tmp, cwd) = temp_cwd().await;
        let err = resolve_under(&cwd, "../../etc/passwd")
            .await
            .expect_err("deep parent must escape");
        assert_escape(err, PathEscapeReason::ParentTraversal);
    }

    #[tokio::test]
    async fn test_rejects_mixed_traversal() {
        let (_tmp, cwd) = temp_cwd().await;
        let err = resolve_under(&cwd, "workspace/../../etc/passwd")
            .await
            .expect_err("mixed must escape");
        // path-clean collapses `workspace/../..` → `..` → ParentTraversal.
        assert_escape(err, PathEscapeReason::ParentTraversal);
    }

    #[tokio::test]
    async fn test_rejects_sub_traversal() {
        let (_tmp, cwd) = temp_cwd().await;
        let err = resolve_under(&cwd, "workspace/sub/../../../etc/passwd")
            .await
            .expect_err("sub-traversal must escape");
        assert_escape(err, PathEscapeReason::ParentTraversal);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn test_rejects_symlink_escape() {
        let (_tmp, cwd) = temp_cwd().await;
        // Create a symlink `cwd/link` pointing at `/etc/passwd`.
        std::os::unix::fs::symlink("/etc/passwd", cwd.join("link")).expect("symlink create");
        let err = resolve_under(&cwd, "link")
            .await
            .expect_err("symlink must escape");
        assert_escape(err, PathEscapeReason::SymlinkEscape);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn test_rejects_symlink_chain_escape() {
        let (_tmp, cwd) = temp_cwd().await;
        // b → /etc/passwd; a → b; reading a must follow the chain.
        std::os::unix::fs::symlink("/etc/passwd", cwd.join("b")).expect("b symlink");
        std::os::unix::fs::symlink(cwd.join("b"), cwd.join("a")).expect("a symlink");
        let err = resolve_under(&cwd, "a")
            .await
            .expect_err("symlink chain must escape");
        assert_escape(err, PathEscapeReason::SymlinkEscape);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn test_rejects_relative_symlink() {
        let (_tmp, cwd) = temp_cwd().await;
        // Relative symlink targeting an EXISTING path outside cwd (`/etc`)
        // via enough `..` hops that the resolved target lives above cwd.
        // Counting `..` segments to actually escape: cwd lives at something
        // like `/private/var/folders/<...>/T/.tmpXXX`, so 8 levels of `..`
        // guarantees escape up to `/` regardless of depth. Even 3 suffices
        // for most macOS tempdir layouts, but we use a safe upper bound.
        let target = "../../../../../../../../etc";
        std::os::unix::fs::symlink(target, cwd.join("link")).expect("rel symlink create");
        let err = resolve_under(&cwd, "link")
            .await
            .expect_err("rel symlink must escape");
        assert_escape(err, PathEscapeReason::SymlinkEscape);
    }

    #[tokio::test]
    async fn test_resolve_rejects_null_byte() {
        let (_tmp, cwd) = temp_cwd().await;
        let err = resolve_under(&cwd, "workspace/foo\0bar")
            .await
            .expect_err("null byte must escape");
        assert_escape(err, PathEscapeReason::InvalidByte);
    }

    #[tokio::test]
    async fn test_rejects_windows_style() {
        // On Unix, `..\..\etc` is one filename, not path components.
        // Stage 3 (lexical) sees it as a valid single segment; Stage 5
        // (canonicalize) finds it doesn't exist and falls back to the parent
        // exists-under-cwd branch, which succeeds. Assert this documented
        // outcome so the test does not flap if a future refactor starts
        // splitting backslashes.
        let (_tmp, cwd) = temp_cwd().await;
        let result = resolve_under(&cwd, "..\\..\\etc").await;
        assert!(
            result.is_ok(),
            "Unix treats `..\\..\\etc` as a literal filename under cwd; got {result:?}"
        );
        let resolved = result.expect("unix-backslash literal");
        assert!(
            resolved.starts_with(&cwd),
            "resolved path must live under cwd; got {resolved:?}"
        );
    }

    #[tokio::test]
    async fn test_accepts_valid_relative() {
        let (_tmp, cwd) = temp_cwd().await;
        // Create `cwd/workspace/src/main.rs` so canonicalize resolves.
        tokio::fs::create_dir_all(cwd.join("workspace/src"))
            .await
            .expect("mkdir");
        tokio::fs::write(cwd.join("workspace/src/main.rs"), b"fn main() {}")
            .await
            .expect("write file");

        let out = resolve_under(&cwd, "workspace/src/main.rs")
            .await
            .expect("valid path");
        assert!(out.starts_with(&cwd), "must be under cwd: {out:?}");
        assert!(out.ends_with("main.rs"));
    }

    #[tokio::test]
    async fn test_accepts_new_file_under_cwd() {
        let (_tmp, cwd) = temp_cwd().await;
        // Parent dir exists; target file does NOT — Write semantics.
        tokio::fs::create_dir_all(cwd.join("workspace"))
            .await
            .expect("mkdir");
        let out = resolve_under(&cwd, "workspace/new_file.rs")
            .await
            .expect("new file under cwd");
        assert!(out.starts_with(&cwd), "must be under cwd: {out:?}");
        assert!(out.ends_with("new_file.rs"));
    }
}
