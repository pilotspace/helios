//! `cargo test` plain-text output parser (Phase 4 CONTEXT §D-08).
//!
//! Targets stable-rustc `cargo test` 1.94 summary shape:
//!
//! ```text
//! test result: ok. 42 passed; 0 failed; 3 ignored; 0 measured; 0 filtered out; finished in 2.34s
//! ```
//!
//! Failure excerpts come from `---- <test_name> stdout ----` blocks emitted
//! when a test fails. We cap at `excerpt_cap` blocks, each truncated to
//! `excerpt_bytes`.
//!
//! Rationale (CONTEXT §D-08): plain-text parsing survives cargo version bumps
//! that break nightly `--format=json` field names, and avoids the ~5 MB
//! `cargo nextest` dep in eval containers. Regex-miss yields zero counts — a
//! "no tests ran" signal the planner interprets rather than a spurious Pass.

use std::sync::OnceLock;

use regex::Regex;

use super::ParsedCounts;

/// `test result: ok. N passed; M failed; K ignored;` line (per-binary summary).
fn summary_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"test result:\s*(?:ok|FAILED)\.\s*(\d+)\s+passed;\s*(\d+)\s+failed;\s*(\d+)\s+ignored",
        )
        .expect("cargo summary regex compiles")
    })
}

/// `---- <test_path> stdout ----` .. block terminated by the next block or
/// the `failures:` epilogue.
fn fail_block_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?s)----\s+(\S+)\s+stdout\s+----\n(.*?)(?:\n----\s|\nfailures:|\z)")
            .expect("cargo fail-block regex compiles")
    })
}

/// Parse `cargo test` stdout + stderr into a [`ParsedCounts`].
///
/// The parser sums counts across every per-binary summary line (so a
/// workspace run with N binaries contributes N summary lines to the totals).
/// When no summary line matches, counts are zero — the planner interprets
/// that as "no tests ran" via a `Pass { passed=0 }`.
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
        passed_count = passed_count.saturating_add(caps[1].parse::<u32>().unwrap_or(0));
        failed_count = failed_count.saturating_add(caps[2].parse::<u32>().unwrap_or(0));
        skipped_count = skipped_count.saturating_add(caps[3].parse::<u32>().unwrap_or(0));
    }

    let mut failure_excerpts: Vec<String> = Vec::new();
    for caps in fail_block_re().captures_iter(stdout).take(excerpt_cap) {
        let name = caps.get(1).map_or("", |m| m.as_str());
        let body = caps.get(2).map_or("", |m| m.as_str());
        let truncated: String = body.chars().take(excerpt_bytes).collect();
        failure_excerpts.push(format!("---- {name} stdout ----\n{truncated}"));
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
    fn test_cargo_parse_pass_summary() {
        let stdout = "running 45 tests\n\
                      test foo ... ok\n\
                      test bar ... ok\n\
                      test result: ok. 42 passed; 0 failed; 3 ignored; 0 measured; 0 filtered out; finished in 2.34s\n";
        let p = parse(stdout, "", 20, 4096);
        assert_eq!(p.passed_count, 42);
        assert_eq!(p.failed_count, 0);
        assert_eq!(p.skipped_count, 3);
        assert!(p.failure_excerpts.is_empty());
    }

    #[test]
    fn test_cargo_parse_fail_with_excerpts() {
        let stdout = "running 42 tests\n\
                      test tests::test_foo ... FAILED\n\
                      \n\
                      failures:\n\
                      \n\
                      ---- tests::test_foo stdout ----\n\
                      thread 'tests::test_foo' panicked at 'assertion failed'\n\
                      note: run with `RUST_BACKTRACE=1` for a backtrace\n\
                      \n\
                      failures:\n\
                          tests::test_foo\n\
                      \n\
                      test result: FAILED. 41 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.1s\n";
        let p = parse(stdout, "", 20, 4096);
        assert_eq!(p.passed_count, 41);
        assert_eq!(p.failed_count, 1);
        assert_eq!(p.skipped_count, 0);
        assert_eq!(p.failure_excerpts.len(), 1, "one excerpt for one failure");
        assert!(
            p.failure_excerpts[0].contains("assertion failed"),
            "excerpt must carry panic body, got: {:?}",
            p.failure_excerpts[0]
        );
        assert!(
            p.failure_excerpts[0].starts_with("---- tests::test_foo stdout ----"),
            "excerpt must carry test name header"
        );
    }

    #[test]
    fn test_cargo_parse_excerpt_cap_enforced() {
        // 30 fail-blocks; cap=20 — parser MUST stop at 20.
        use std::fmt::Write as _;
        let mut stdout = String::from("test result: FAILED. 0 passed; 30 failed; 0 ignored;\n");
        for i in 0..30 {
            let _ = writeln!(stdout, "---- tests::test_{i} stdout ----\nbody {i}\n----");
        }
        let p = parse(&stdout, "", 20, 4096);
        assert_eq!(p.failed_count, 30);
        assert_eq!(p.failure_excerpts.len(), 20, "cap MUST stop at 20 excerpts");
    }

    #[test]
    fn test_cargo_parse_excerpt_bytes_truncation() {
        // A single ~10 KB body; excerpt_bytes=100 should truncate.
        let body = "x".repeat(10_000);
        let stdout = format!(
            "test result: FAILED. 0 passed; 1 failed; 0 ignored;\n\
             ---- tests::huge stdout ----\n{body}\n"
        );
        let p = parse(&stdout, "", 20, 100);
        assert_eq!(p.failure_excerpts.len(), 1);
        // Excerpt format: "---- tests::huge stdout ----\n" + up to 100 body chars.
        assert!(
            p.failure_excerpts[0].len() < 200,
            "excerpt must be truncated to ~100 bytes of body, got {} bytes",
            p.failure_excerpts[0].len()
        );
    }

    #[test]
    fn test_cargo_parse_missing_summary_yields_zeroes() {
        // No summary line present — parser returns zero counts, NOT an error.
        // The Verifier treats this as Pass(passed=0) ("no tests ran" signal).
        let p = parse("random unrelated build output\n", "", 20, 4096);
        assert_eq!(p.passed_count, 0);
        assert_eq!(p.failed_count, 0);
        assert_eq!(p.skipped_count, 0);
        assert!(p.failure_excerpts.is_empty());
    }
}
