//! Benchmark-suite trait + per-suite module stubs.
//!
//! Task 1 lands only an identifier-returning trait so downstream plans
//! (07-01) can add async `load_tasks` / `run_task` methods without a
//! parallel-write conflict on `lib.rs`. The four concrete suite types
//! (`SweBenchPro`, `TauBenchRetail`, `TauBenchAirline`, `GaiaLevel1`) each
//! live in their own module — filenames match `src/suite/<suite>.rs` per
//! plan `files_modified`.

/// `GaiaLevel1` impl module — body in 07-01.
pub mod gaia_l1;
/// `SweBenchPro` impl module — body in 07-01.
pub mod swe_pro;
/// `TauBenchAirline` impl module — body in 07-01.
pub mod tau_airline;
/// `TauBenchRetail` impl module — body in 07-01.
pub mod tau_retail;

/// Common surface every benchmark suite implements. Plan 07-01 extends this
/// trait (via `#[async_trait]`) with `load_tasks` + `run_task` methods.
///
/// Task 1 locks only `id()` so downstream plans can lean on the trait
/// without breaking the crate-root `pub use` re-export.
pub trait BenchmarkSuite: Send + Sync + 'static {
    /// Stable identifier for the suite — `"swe-pro"`, `"tau-retail"`,
    /// `"tau-airline"`, or `"gaia-l1"`. Written into every scorecard.
    fn id(&self) -> &'static str;
}
