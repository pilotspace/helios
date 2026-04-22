//! Map [`lunaris::LunarisError`] into [`helios_core::error::HeliosError::Memory`].
//!
//! No new error taxonomy is introduced — helios-memory adopts the existing
//! [`helios_core::error::MemoryError`] `(pub String)` sub-error. Every fallible
//! call path does `.map_err(crate::error::map_lunaris)?`.

use helios_core::error::{HeliosError, MemoryError};
use lunaris::LunarisError;

/// Map a [`lunaris::LunarisError`] to the Helios memory-layer error surface.
///
/// Crate-private — adapters in the (forthcoming) `lunaris_port` module call
/// this inside `.map_err(...)` chains. `LunarisError`'s `Display` already
/// emits a `kind: message` shape (thiserror-derived); the result preserves
/// that payload verbatim inside [`MemoryError`].
///
/// Marked `#[allow(dead_code)]` in Plan 02-01 — consumed by Plan 02-02's
/// `LunarisPort` (unconditional) and Plan 02-03's `InMemoryPort` on any
/// path that surfaces `LunarisError` (currently none; both stubs are
/// empty). Allow drops when the first call site lands.
#[must_use]
#[allow(dead_code)]
// By-value argument is the idiomatic `.map_err(map_lunaris)?` shape — taking
// `&LunarisError` would force every call site to `.map_err(|e| map_lunaris(&e))`.
#[allow(clippy::needless_pass_by_value)]
pub(crate) fn map_lunaris(e: LunarisError) -> HeliosError {
    HeliosError::Memory(MemoryError(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::map_lunaris;
    use helios_core::error::HeliosError;
    use lunaris::{LunarisError, StorageError};

    /// Build a deterministic, non-flaky `LunarisError` via the `Storage(Backend)`
    /// variant. `thiserror`'s `#[from]` chains for `LunarisError::Storage(StorageError)`
    /// and `StorageError::Io(io::Error)` do NOT compose into a single
    /// `From<io::Error> for LunarisError`, so we construct the Backend variant
    /// directly — simple, infallible, and independent of `std::io` quirks.
    fn sample_lunaris_error() -> LunarisError {
        LunarisError::Storage(StorageError::Backend("synthetic-for-test".into()))
    }

    #[test]
    fn map_lunaris_produces_memory_error_variant() {
        let err = map_lunaris(sample_lunaris_error());
        assert!(
            matches!(err, HeliosError::Memory(_)),
            "map_lunaris must produce HeliosError::Memory, got: {err:?}"
        );
    }

    #[test]
    fn map_lunaris_stringifies_inner_display() {
        let err = map_lunaris(sample_lunaris_error());
        let msg = err.to_string();
        // HeliosError::Memory(MemoryError) renders as "memory layer error: {0}"
        // and the inner Display is LunarisError::Storage → "storage: backend: …"
        assert!(
            msg.contains("memory layer error:"),
            "HeliosError::Memory Display must carry 'memory layer error:' prefix; got: {msg}"
        );
        assert!(
            msg.contains("synthetic-for-test"),
            "inner LunarisError Display payload must be preserved verbatim; got: {msg}"
        );
    }

    #[test]
    fn map_lunaris_is_infallible_wrap_no_panic() {
        // Repeatedly map — no panic on any input; no hidden allocation failure
        // path in the shim (only String clone via .to_string()).
        for _ in 0..8 {
            let _ = map_lunaris(sample_lunaris_error());
        }
    }

    #[test]
    fn map_lunaris_round_trip_is_memory_variant_for_distinct_inputs() {
        // Two different LunarisError payloads both land in HeliosError::Memory
        // with distinct inner strings — proves the mapper isn't accidentally
        // coalescing via a static / cached path.
        let a = map_lunaris(LunarisError::Storage(StorageError::Backend("aaa".into())));
        let b = map_lunaris(LunarisError::Storage(StorageError::Backend("bbb".into())));
        assert!(matches!(a, HeliosError::Memory(_)));
        assert!(matches!(b, HeliosError::Memory(_)));
        assert_ne!(a.to_string(), b.to_string());
    }
}
