//! `GaiaLevel1` suite — skeleton. Dataset loader + scoring land in 07-01.

use super::BenchmarkSuite;

/// GAIA Level 1 suite. Levels 2/3 are v0.2.0+.
#[derive(Debug, Default)]
pub struct GaiaLevel1;

impl GaiaLevel1 {
    /// Construct an empty suite instance.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl BenchmarkSuite for GaiaLevel1 {
    fn id(&self) -> &'static str {
        "gaia-l1"
    }
}
