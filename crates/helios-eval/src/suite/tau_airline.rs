//! `TauBenchAirline` suite — skeleton. Dataset loader + scoring land in 07-01.

use super::BenchmarkSuite;

/// τ-Bench Airline suite.
#[derive(Debug, Default)]
pub struct TauBenchAirline;

impl TauBenchAirline {
    /// Construct an empty suite instance.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl BenchmarkSuite for TauBenchAirline {
    fn id(&self) -> &'static str {
        "tau-airline"
    }
}
