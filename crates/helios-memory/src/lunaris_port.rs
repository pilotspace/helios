//! `LunarisPort` placeholder — the real body ships in Plan 02-02.
//!
//! Plan 02-01 pre-declares `pub mod lunaris_port;` in `lib.rs` so Plan 02-02
//! and Plan 02-03 (which author `in_memory.rs`) can run in parallel without
//! touching `lib.rs` again. This stub provides the minimum type surface
//! required for `pub use lunaris_port::LunarisPort;` to compile.

/// Placeholder — the real `#[async_trait] impl MemoryPort for LunarisPort`
/// lands in Plan 02-02 alongside the `Arc<lunaris::Lunaris>` +
/// `DashMap<SessionId, HeliosScratchpad>` struct fields.
#[derive(Debug)]
pub struct LunarisPort {
    _private: (),
}
