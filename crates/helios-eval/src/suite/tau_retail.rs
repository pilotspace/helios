//! `TauBenchRetail` suite — skeleton. Dataset loader + scoring land in 07-01.

use super::BenchmarkSuite;

/// τ-Bench Retail suite.
#[derive(Debug, Default)]
pub struct TauBenchRetail;

impl TauBenchRetail {
    /// Construct an empty suite instance.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl BenchmarkSuite for TauBenchRetail {
    fn id(&self) -> &'static str {
        "tau-retail"
    }
}
