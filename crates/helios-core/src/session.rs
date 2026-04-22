//! `Session<S>` typestate — compile-time state machine for the four-phase
//! Plan → Act → Verify → Reflect loop.
//!
//! Populated by **Plan 01-03** with:
//! - a sealed `SessionState` trait (via a private `sealed` module)
//! - nine state markers: `Idle`, `Planning`, `Streaming`, `AwaitingTool`,
//!   `Verifying`, `Reflecting`, `Compacting`, `Cancelled`, `Finished`
//! - `Session<S>` struct with `PhantomData<S>` and self-consuming transition
//!   methods (no `std::mem::transmute`, no `unsafe`)
//! - ≥ 7 `trybuild` compile-fail fixtures in `tests/compile_fail/` pinning
//!   forbidden transitions
//!
//! This stub exists so `cargo build` stays green while Plan 01-03 executes;
//! `lib.rs` pre-registers the module.
