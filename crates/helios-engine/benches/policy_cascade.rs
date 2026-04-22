//! Criterion micro-bench for the five-layer policy cascade (plan 05-03).
//!
//! Target: p99 < 10 μs for a single `cascade::resolve` call over ~1000 rules
//! (800 deny + 150 allow + 50 ask). Glob patterns compiled once at
//! `Policy::from_config` time and cached as `Arc<glob::Pattern>` so the hot
//! path is allocation-free.
//!
//! RED stub — body lands in Task 3 GREEN.

fn main() {
    // Placeholder; real bench lands in Task 3.
}
