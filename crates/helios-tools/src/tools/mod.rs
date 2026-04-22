//! Phase 4 memory-first tool builtins.
//!
//! Plan 04-03 ships `Read` / `Write` / `Edit`; Plan 04-04 adds `Grep` / `Bash`.

pub mod read;

pub use read::Read;
