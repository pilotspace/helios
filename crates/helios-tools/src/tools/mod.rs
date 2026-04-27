//! Phase 4 memory-first tool builtins.
//!
//! Plan 04-03 ships `Read` / `Write` / `Edit`; Plan 04-04 adds `Grep` / `Bash`.

pub mod bash;
pub mod edit;
pub mod grep;
pub mod read;
pub mod web_fetch;
pub mod web_search;
pub mod write;

pub use bash::Bash;
pub use edit::Edit;
pub use grep::Grep;
pub use read::Read;
pub use web_fetch::WebFetch;
pub use web_search::WebSearch;
pub use write::Write;
