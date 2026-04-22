//! Custom-strategy parser — coarse exit-code-based verdict (CONTEXT §D-08).
//!
//! When a SWE-Bench task or user hands `TestRunnerVerifier` a
//! [`super::VerifyStrategy::Custom`], we don't know the output shape, so we
//! fall back to the exit-code signal:
//!
//! - `exit_code == 0` -> `passed_count=1`, no excerpts.
//! - `exit_code != 0` -> `failed_count=1`, single excerpt drawn from `stderr`
//!   (truncated to `excerpt_bytes`).
//!
//! Custom-strategy callers opt in to coarse verification.

use super::ParsedCounts;

/// Parse a Custom-strategy result into a [`ParsedCounts`].
#[must_use]
pub fn parse(exit_code: i32, stderr: &str, excerpt_bytes: usize) -> ParsedCounts {
    if exit_code == 0 {
        ParsedCounts {
            passed_count: 1,
            failed_count: 0,
            skipped_count: 0,
            failure_excerpts: vec![],
        }
    } else {
        let excerpt: String = stderr.chars().take(excerpt_bytes).collect();
        let excerpts = if excerpt.is_empty() {
            vec![format!("custom verifier exited {exit_code} with no stderr")]
        } else {
            vec![excerpt]
        };
        ParsedCounts {
            passed_count: 0,
            failed_count: 1,
            skipped_count: 0,
            failure_excerpts: excerpts,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_custom_exit_zero_is_pass() {
        let p = parse(0, "anything", 4096);
        assert_eq!(p.passed_count, 1);
        assert_eq!(p.failed_count, 0);
        assert!(p.failure_excerpts.is_empty(), "no excerpts on pass");
    }

    #[test]
    fn test_custom_exit_nonzero_is_fail_with_stderr_excerpt() {
        let p = parse(1, "compile error: missing trait bound `Eq`", 4096);
        assert_eq!(p.passed_count, 0);
        assert_eq!(p.failed_count, 1);
        assert_eq!(p.failure_excerpts.len(), 1);
        assert!(
            p.failure_excerpts[0].contains("compile error"),
            "excerpt MUST contain stderr body, got {:?}",
            p.failure_excerpts[0]
        );
    }

    #[test]
    fn test_custom_exit_nonzero_with_empty_stderr_synthesises_reason() {
        // When a custom cmd segfaults without stderr, we still need SOME
        // signal in the excerpt — parse synthesises a reason.
        let p = parse(139, "", 4096);
        assert_eq!(p.failed_count, 1);
        assert_eq!(p.failure_excerpts.len(), 1);
        assert!(
            p.failure_excerpts[0].contains("139"),
            "synthesised reason must surface exit code, got {:?}",
            p.failure_excerpts[0]
        );
    }

    #[test]
    fn test_custom_stderr_truncation_honored() {
        let big = "x".repeat(10_000);
        let p = parse(2, &big, 100);
        assert_eq!(p.failed_count, 1);
        assert!(p.failure_excerpts[0].len() <= 100, "stderr MUST be capped");
    }
}
