//! Shared retry configuration consumed by `AnthropicConfig` (Plan 03-02) and
//! `OpenAIConfig` (Plan 03-03) per CONTEXT.md D-04.
//!
//! Only the **config** lives here; the retry loop itself is implemented at
//! adapter request-dispatch time using [`exponential_backoff::Backoff`]
//! threaded through the config values. Retrying is bounded to:
//!
//! - HTTP 429 (respect `Retry-After` header when present)
//! - HTTP 502/503/504
//! - `reqwest::Error::is_timeout()`
//! - `reqwest::Error::is_connect()`
//!
//! 4xx ≠ 429 and all mid-stream errors fail fast (no retry).

use std::time::Duration;

/// Retry-policy configuration per CONTEXT.md D-04.
///
/// Defaults are deliberately conservative — a single retry (2 attempts
/// total) with exponential jitter takes a flaky-429 bench run back to green
/// without introducing observable latency on the happy path.
///
/// # Field semantics
///
/// - `max_attempts` — total attempts including the first try. `2` means one
///   retry after the first failure; `1` disables retries.
/// - `initial_interval` — backoff on the first retry.
/// - `max_interval` — cap applied to the exponential curve.
/// - `multiplier` — exponent base (`2.0` doubles the interval each retry).
/// - `randomization_factor` — jitter ratio in `[0.0, 1.0]`; `0.5` gives
///   `±50%` variance centered on the computed interval (see
///   `exponential_backoff::Backoff::new` for wire semantics).
///
/// # Why `PartialEq` but not `Eq`
///
/// `f64` fields preclude `Eq`; tests rely on `PartialEq` for equality
/// assertions against the defaults.
#[derive(Clone, Debug, PartialEq)]
pub struct RetryPolicy {
    /// Total attempts, including the first try. Default `2` (one retry).
    pub max_attempts: u32,
    /// First retry backoff. Default `500ms`.
    pub initial_interval: Duration,
    /// Cap on the exponential curve. Default `8s`.
    pub max_interval: Duration,
    /// Exponent base. Default `2.0`.
    pub multiplier: f64,
    /// Jitter ratio. Default `0.5`.
    pub randomization_factor: f64,
}

impl Default for RetryPolicy {
    /// D-04 defaults: `{ max_attempts: 2, initial: 500ms, max: 8s,
    /// multiplier: 2.0, randomization_factor: 0.5 }`.
    fn default() -> Self {
        Self {
            max_attempts: 2,
            initial_interval: Duration::from_millis(500),
            max_interval: Duration::from_secs(8),
            multiplier: 2.0,
            randomization_factor: 0.5,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::RetryPolicy;
    use std::time::Duration;

    #[test]
    fn default_matches_d04_exact_values() {
        let p = RetryPolicy::default();
        assert_eq!(p.max_attempts, 2, "D-04 locks max_attempts = 2");
        assert_eq!(
            p.initial_interval,
            Duration::from_millis(500),
            "D-04 locks initial_interval = 500ms"
        );
        assert_eq!(
            p.max_interval,
            Duration::from_secs(8),
            "D-04 locks max_interval = 8s"
        );
        assert!(
            (p.multiplier - 2.0).abs() < f64::EPSILON,
            "D-04 locks multiplier = 2.0; got {}",
            p.multiplier
        );
        assert!(
            (p.randomization_factor - 0.5).abs() < f64::EPSILON,
            "D-04 locks randomization_factor = 0.5; got {}",
            p.randomization_factor
        );
    }

    #[test]
    fn debug_emits_all_fields() {
        let p = RetryPolicy::default();
        let s = format!("{p:?}");
        assert!(s.contains("max_attempts"), "{s}");
        assert!(s.contains("initial_interval"), "{s}");
        assert!(s.contains("max_interval"), "{s}");
        assert!(s.contains("multiplier"), "{s}");
        assert!(s.contains("randomization_factor"), "{s}");
    }

    #[test]
    fn clone_produces_equal_value() {
        let p = RetryPolicy::default();
        let q = p.clone();
        assert_eq!(p, q);
    }

    #[test]
    fn custom_values_roundtrip_via_clone() {
        let p = RetryPolicy {
            max_attempts: 5,
            initial_interval: Duration::from_millis(100),
            max_interval: Duration::from_secs(30),
            multiplier: 1.5,
            randomization_factor: 0.25,
        };
        let q = p.clone();
        assert_eq!(p, q);
        assert_eq!(q.max_attempts, 5);
        assert!((q.multiplier - 1.5).abs() < f64::EPSILON);
    }
}
