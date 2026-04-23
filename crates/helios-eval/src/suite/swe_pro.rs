//! `SweBenchPro` suite — skeleton. Dataset loader + scoring land in 07-01.

use super::BenchmarkSuite;

/// SWE-Bench Pro suite — Scale SEAL standardized scoring target.
#[derive(Debug, Default)]
pub struct SweBenchPro;

impl SweBenchPro {
    /// Construct an empty suite instance. Runtime state (dataset path,
    /// subset filter, ...) lives on `EvalRunner` — not on the suite.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl BenchmarkSuite for SweBenchPro {
    fn id(&self) -> &'static str {
        "swe-pro"
    }
}
