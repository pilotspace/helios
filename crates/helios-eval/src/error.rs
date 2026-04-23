//! `EvalError` + `EvalResult` — crate-level error taxonomy.
//!
//! Placeholder body lands in Task 2. Task 1 only needs the module file to
//! exist so `cargo build -p helios-eval` resolves every `pub mod` in
//! `lib.rs`.

/// Placeholder — real enum lands in Task 2.
#[doc(hidden)]
pub struct _EvalErrorStub;

/// Crate-level result alias. Real variants land in Task 2.
#[doc(hidden)]
pub type EvalResult<T> = std::result::Result<T, EvalError>;

/// Crate-level error enum. Real variants land in Task 2.
#[doc(hidden)]
#[derive(Debug)]
pub struct EvalError;

impl std::fmt::Display for EvalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("eval error (stub — body lands in Task 2)")
    }
}

impl std::error::Error for EvalError {}
