//! `InMemoryPort` placeholder — the real body ships in Plan 02-03 (MEM-05).
//!
//! Gated behind the `dev-no-lunaris` feature flag; `lib.rs` fires a
//! `compile_error!` if the feature is active in a release build. This stub
//! provides the minimum type surface required for the gated
//! `pub use in_memory::InMemoryPort;` re-export to compile.

#![cfg(feature = "dev-no-lunaris")]

/// Placeholder — the real `#[async_trait] impl MemoryPort for InMemoryPort`
/// lands in Plan 02-03 alongside the `BTreeMap`-backed storage, WARN-log
/// constructor, and the MEM-05 test suite.
#[derive(Debug)]
pub struct InMemoryPort {
    _private: (),
}
