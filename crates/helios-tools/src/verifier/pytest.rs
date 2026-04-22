//! `pytest` 8.x plain-text output parser (Phase 4 CONTEXT §D-08).
//!
//! Summary shapes recognised (pytest 8.x stable):
//!
//! ```text
//! ======================= 12 passed in 3.45s =======================
//! ================= 2 failed, 10 passed, 1 error in 5.0s =================
//! ============ 3 passed, 2 skipped in 0.5s ============
//! ```
//!
//! Per-test failure lines (`FAILED tests/test_x.py::test_foo - ...`) feed
//! `failure_excerpts`. `error[s]?` counts fold into `failed_count` (error ≈
//! fatal collection / fixture failure — the planner needs them in the fail
//! tally).

use std::sync::OnceLock;

use regex::Regex;

use super::ParsedCounts;

/// Matches per-keyword counts within the pytest summary line:
/// `(\d+) passed`, `(\d+) failed`, `(\d+) errors?`, `(\d+) skipped`.
fn summary_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(\d+)\s+(passed|failed|errors?|skipped)")
            .expect("pytest summary regex compiles")
    })
}

/// `FAILED tests/...::test_name - reason` line — one per test failure in
/// pytest's "short test summary info" epilogue.
fn failed_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?m)^FAILED\s+(\S+.*)$").expect("pytest FAILED regex compiles"))
}

/// Parse pytest stdout + stderr into a [`ParsedCounts`].
#[must_use]
pub fn parse(
    stdout: &str,
    _stderr: &str,
    excerpt_cap: usize,
    excerpt_bytes: usize,
) -> ParsedCounts {
    let mut passed_count: u32 = 0;
    let mut failed_count: u32 = 0;
    let mut skipped_count: u32 = 0;

    for caps in summary_re().captures_iter(stdout) {
        let n: u32 = caps[1].parse().unwrap_or(0);
        let kw = &caps[2];
        match kw {
            "passed" => passed_count = passed_count.saturating_add(n),
            // "error" and "errors" roll into failed — fixture / collection
            // failures are fatal for the planner's purposes.
            "failed" | "error" | "errors" => {
                failed_count = failed_count.saturating_add(n);
            },
            "skipped" => skipped_count = skipped_count.saturating_add(n),
            _ => {},
        }
    }

    let mut failure_excerpts: Vec<String> = Vec::new();
    for caps in failed_re().captures_iter(stdout).take(excerpt_cap) {
        let line = caps.get(1).map_or("", |m| m.as_str());
        let truncated: String = line.chars().take(excerpt_bytes).collect();
        failure_excerpts.push(format!("FAILED {truncated}"));
    }

    ParsedCounts {
        passed_count,
        failed_count,
        skipped_count,
        failure_excerpts,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pytest_parse_pass() {
        let stdout = "collected 12 items\n\
                      tests/test_x.py ............                                 [100%]\n\
                      ======================= 12 passed in 3.45s =======================\n";
        let p = parse(stdout, "", 20, 4096);
        assert_eq!(p.passed_count, 12);
        assert_eq!(p.failed_count, 0);
        assert_eq!(p.skipped_count, 0);
        assert!(p.failure_excerpts.is_empty());
    }

    #[test]
    fn test_pytest_parse_mixed_summary_folds_errors_into_failed() {
        let stdout = "================= 2 failed, 10 passed, 1 error in 5.0s =================\n";
        let p = parse(stdout, "", 20, 4096);
        assert_eq!(p.passed_count, 10);
        // 2 failed + 1 error → 3 in the fail tally.
        assert_eq!(p.failed_count, 3, "errors fold into failed_count");
        assert_eq!(p.skipped_count, 0);
    }

    #[test]
    fn test_pytest_parse_failure_excerpts() {
        let stdout = "tests/test_x.py::test_bar FAILED                               [ 50%]\n\
                      tests/test_x.py::test_baz FAILED                               [100%]\n\
                      =================================== FAILURES ===================================\n\
                      ___________________________________ test_bar ___________________________________\n\
                      assert 1 == 2\n\
                      =========================== short test summary info ============================\n\
                      FAILED tests/test_x.py::test_bar - AssertionError: assert 1 == 2\n\
                      FAILED tests/test_x.py::test_baz - AssertionError: assert False\n\
                      ================= 2 failed, 3 passed in 0.8s =================\n";
        let p = parse(stdout, "", 20, 4096);
        assert_eq!(p.passed_count, 3);
        assert_eq!(p.failed_count, 2);
        assert_eq!(
            p.failure_excerpts.len(),
            2,
            "two FAILED lines -> 2 excerpts"
        );
        assert!(
            p.failure_excerpts[0].contains("test_bar"),
            "first excerpt must reference test_bar, got {:?}",
            p.failure_excerpts[0]
        );
    }

    #[test]
    fn test_pytest_parse_excerpt_cap_enforced() {
        use std::fmt::Write as _;
        let mut stdout = String::from("================= 30 failed in 10.0s =================\n");
        for i in 0..30 {
            let _ = writeln!(stdout, "FAILED tests/test_x.py::test_{i} - reason");
        }
        let p = parse(&stdout, "", 20, 4096);
        assert_eq!(p.failed_count, 30);
        assert_eq!(p.failure_excerpts.len(), 20, "cap MUST stop at 20");
    }

    #[test]
    fn test_pytest_parse_skipped_counts() {
        let stdout = "============ 3 passed, 2 skipped in 0.5s ============\n";
        let p = parse(stdout, "", 20, 4096);
        assert_eq!(p.passed_count, 3);
        assert_eq!(p.skipped_count, 2);
        assert_eq!(p.failed_count, 0);
    }
}
