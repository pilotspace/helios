//! Resilience layer: circuit breaker, exponential-backoff retry, and graceful
//! fallback for model providers (MDL-09, MDL-10).
//!
//! # Design
//!
//! [`CircuitBreaker`] is a thread-safe state machine tracking consecutive
//! failures against a configurable threshold. When open, it blocks calls for
//! [`ResilienceConfig::pause_duration`] before allowing a single probe.
//!
//! [`ResilientModelWrapper`] wraps a primary `Model` with retry logic, circuit
//! breaker integration, and an optional fallback model. It implements the
//! [`Model`] trait so it is a drop-in wrapper.
//!
//! # Locking discipline
//!
//! Uses `std::sync::Mutex<CircuitInner>`. The guard drops BEFORE any `.await`
//! per workspace `#![deny(clippy::await_holding_lock)]`. Pattern copied from
//! `helios-provider/src/mock.rs:178-190`.

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Circuit breaker states per MDL-10.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CircuitState {
    /// Normal operation, requests pass through.
    Closed,
    /// Failures exceeded threshold, requests blocked for pause_duration.
    Open,
    /// Pause expired, one probe request allowed to test recovery.
    HalfOpen,
}

/// Observable event emitted by the resilience layer for UI consumption.
#[derive(Clone, Debug)]
pub enum ResilienceEvent {
    /// Rate limit detected, retrying after delay.
    RateLimited {
        /// Milliseconds until the next retry.
        retry_after_ms: u64,
    },
    /// Retry attempt N of max.
    RetryAttempt {
        /// Current attempt number (1-based).
        attempt: u32,
        /// Maximum attempts configured.
        max: u32,
    },
    /// Circuit breaker opened, probing in duration.
    CircuitOpened {
        /// Duration until the next probe attempt.
        probe_in: Duration,
    },
    /// Circuit breaker probe succeeded, circuit closing.
    CircuitRecovered,
    /// Falling back to secondary model.
    FallingBack {
        /// Primary model name.
        from: String,
        /// Fallback model name.
        to: String,
    },
}

/// Configuration for resilience behavior.
#[derive(Clone, Debug)]
pub struct ResilienceConfig {
    /// Maximum retry attempts (including first try). Default: 4 (3 retries).
    pub max_retries: u32,
    /// Initial backoff interval. Default: 1s.
    pub initial_backoff: Duration,
    /// Backoff multiplier. Default: 2.0.
    pub backoff_multiplier: f64,
    /// Maximum backoff cap. Default: 8s.
    pub max_backoff: Duration,
    /// Consecutive failures before circuit opens. Default: 3.
    pub failure_threshold: u32,
    /// Duration circuit stays open before probing. Default: 30s.
    pub pause_duration: Duration,
}

impl Default for ResilienceConfig {
    fn default() -> Self {
        Self {
            max_retries: 4,
            initial_backoff: Duration::from_secs(1),
            backoff_multiplier: 2.0,
            max_backoff: Duration::from_secs(8),
            failure_threshold: 3,
            pause_duration: Duration::from_secs(30),
        }
    }
}

/// Internal mutable state for the circuit breaker.
struct CircuitInner {
    state: CircuitState,
    failure_count: u32,
    opened_at: Option<Instant>,
}

/// Thread-safe circuit breaker state machine.
///
/// Transitions:
/// - `Closed` -> `Open` after `failure_threshold` consecutive failures
/// - `Open` -> `HalfOpen` after `pause_duration` expires
/// - `HalfOpen` -> `Closed` on success
/// - `HalfOpen` -> `Open` on failure (fresh timestamp)
pub struct CircuitBreaker {
    inner: Mutex<CircuitInner>,
    config: ResilienceConfig,
}

impl CircuitBreaker {
    /// Create a new circuit breaker with the given configuration.
    pub fn new(config: ResilienceConfig) -> Self {
        Self {
            inner: Mutex::new(CircuitInner {
                state: CircuitState::Closed,
                failure_count: 0,
                opened_at: None,
            }),
            config,
        }
    }

    /// Check if a call is permitted through the circuit.
    ///
    /// - `Closed`: always permitted.
    /// - `Open`: permitted only after `pause_duration` has elapsed since the
    ///   circuit opened, in which case the state transitions to `HalfOpen`.
    /// - `HalfOpen`: permitted (the single probe request).
    pub fn is_call_permitted(&self) -> bool {
        let mut guard = self.inner.lock().expect("circuit breaker lock poisoned");
        match guard.state {
            CircuitState::Closed | CircuitState::HalfOpen => true,
            CircuitState::Open => {
                // Check if pause has expired
                if let Some(opened_at) = guard.opened_at {
                    if opened_at.elapsed() >= self.config.pause_duration {
                        guard.state = CircuitState::HalfOpen;
                        true
                    } else {
                        false
                    }
                } else {
                    // Should not happen, but be safe
                    false
                }
            }
        }
    }

    /// Record a successful call. Resets failure count and closes the circuit
    /// if in `HalfOpen`.
    pub fn record_success(&self) {
        let mut guard = self.inner.lock().expect("circuit breaker lock poisoned");
        guard.failure_count = 0;
        match guard.state {
            CircuitState::HalfOpen => {
                guard.state = CircuitState::Closed;
                guard.opened_at = None;
            }
            CircuitState::Closed => {
                // Already closed, just reset failure count (done above)
            }
            CircuitState::Open => {
                // Unexpected but safe — reset to Closed
                guard.state = CircuitState::Closed;
                guard.opened_at = None;
            }
        }
    }

    /// Record a failed call. Increments the failure counter and opens the
    /// circuit when the threshold is reached. In `HalfOpen`, immediately
    /// reopens with a fresh timestamp.
    pub fn record_failure(&self) {
        let mut guard = self.inner.lock().expect("circuit breaker lock poisoned");
        match guard.state {
            CircuitState::Closed => {
                guard.failure_count += 1;
                if guard.failure_count >= self.config.failure_threshold {
                    guard.state = CircuitState::Open;
                    guard.opened_at = Some(Instant::now());
                }
            }
            CircuitState::HalfOpen => {
                // Probe failed — reopen with fresh timestamp
                guard.state = CircuitState::Open;
                guard.opened_at = Some(Instant::now());
                guard.failure_count = self.config.failure_threshold; // keep at threshold
            }
            CircuitState::Open => {
                // Already open, count the failure anyway
                guard.failure_count += 1;
            }
        }
    }

    /// Get the current circuit state.
    pub fn state(&self) -> CircuitState {
        let guard = self.inner.lock().expect("circuit breaker lock poisoned");
        guard.state
    }

    /// Get the time remaining until the circuit will probe.
    /// Returns `Some(duration)` when in `Open` state, `None` otherwise.
    pub fn time_until_probe(&self) -> Option<Duration> {
        let guard = self.inner.lock().expect("circuit breaker lock poisoned");
        match guard.state {
            CircuitState::Open => {
                if let Some(opened_at) = guard.opened_at {
                    let elapsed = opened_at.elapsed();
                    if elapsed < self.config.pause_duration {
                        Some(self.config.pause_duration - elapsed)
                    } else {
                        // Pause already expired, probe is imminent
                        Some(Duration::ZERO)
                    }
                } else {
                    None
                }
            }
            CircuitState::Closed | CircuitState::HalfOpen => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn fast_config() -> ResilienceConfig {
        ResilienceConfig {
            max_retries: 4,
            initial_backoff: Duration::from_millis(10),
            backoff_multiplier: 2.0,
            max_backoff: Duration::from_millis(80),
            failure_threshold: 3,
            pause_duration: Duration::from_millis(50),
        }
    }

    // --- Task 1: CircuitBreaker state machine tests ---

    #[test]
    fn test_circuit_starts_closed() {
        let cb = CircuitBreaker::new(fast_config());
        assert_eq!(cb.state(), CircuitState::Closed);
    }

    #[test]
    fn test_record_success_keeps_closed_resets_failure_count() {
        let cb = CircuitBreaker::new(fast_config());
        cb.record_failure(); // 1 failure
        cb.record_success(); // should reset
        cb.record_failure(); // 1 failure (not 2)
        cb.record_failure(); // 2 failures
        // Should still be closed (threshold is 3)
        assert_eq!(cb.state(), CircuitState::Closed);
    }

    #[test]
    fn test_three_failures_transitions_to_open() {
        let cb = CircuitBreaker::new(fast_config());
        cb.record_failure();
        cb.record_failure();
        cb.record_failure();
        assert_eq!(
            cb.state(),
            CircuitState::Open,
            "3 consecutive failures must open the circuit"
        );
    }

    #[test]
    fn test_is_call_permitted_true_when_closed() {
        let cb = CircuitBreaker::new(fast_config());
        assert!(
            cb.is_call_permitted(),
            "calls must be permitted when circuit is Closed"
        );
    }

    #[test]
    fn test_is_call_permitted_false_when_open_within_pause() {
        let cb = CircuitBreaker::new(fast_config());
        cb.record_failure();
        cb.record_failure();
        cb.record_failure();
        assert_eq!(cb.state(), CircuitState::Open);
        // Within pause_duration (50ms), calls should be blocked
        assert!(
            !cb.is_call_permitted(),
            "calls must be blocked when circuit is Open and within pause"
        );
    }

    #[test]
    fn test_is_call_permitted_true_after_pause_transitions_to_half_open() {
        let cb = CircuitBreaker::new(fast_config());
        cb.record_failure();
        cb.record_failure();
        cb.record_failure();
        assert_eq!(cb.state(), CircuitState::Open);
        // Wait for pause to expire
        std::thread::sleep(Duration::from_millis(60));
        assert!(
            cb.is_call_permitted(),
            "calls must be permitted after pause expires (half-open)"
        );
        assert_eq!(
            cb.state(),
            CircuitState::HalfOpen,
            "state must transition to HalfOpen after pause"
        );
    }

    #[test]
    fn test_record_success_in_half_open_transitions_to_closed() {
        let cb = CircuitBreaker::new(fast_config());
        // Get to HalfOpen
        cb.record_failure();
        cb.record_failure();
        cb.record_failure();
        std::thread::sleep(Duration::from_millis(60));
        let _ = cb.is_call_permitted(); // triggers HalfOpen transition
        assert_eq!(cb.state(), CircuitState::HalfOpen);
        // Success in HalfOpen should close circuit
        cb.record_success();
        assert_eq!(
            cb.state(),
            CircuitState::Closed,
            "success in HalfOpen must close the circuit"
        );
    }

    #[test]
    fn test_record_failure_in_half_open_reopens_circuit() {
        let cb = CircuitBreaker::new(fast_config());
        // Get to HalfOpen
        cb.record_failure();
        cb.record_failure();
        cb.record_failure();
        std::thread::sleep(Duration::from_millis(60));
        let _ = cb.is_call_permitted(); // triggers HalfOpen transition
        assert_eq!(cb.state(), CircuitState::HalfOpen);
        // Failure in HalfOpen should reopen with fresh timestamp
        cb.record_failure();
        assert_eq!(
            cb.state(),
            CircuitState::Open,
            "failure in HalfOpen must reopen the circuit"
        );
        // The circuit should still be blocking (fresh timestamp)
        assert!(
            !cb.is_call_permitted(),
            "reopened circuit must block calls (fresh pause)"
        );
    }

    #[test]
    fn test_circuit_state_observable_time_until_probe() {
        let cb = CircuitBreaker::new(fast_config());
        // Closed state: no probe needed
        assert!(
            cb.time_until_probe().is_none(),
            "Closed state should have no probe timer"
        );
        // Open state: should have time until probe
        cb.record_failure();
        cb.record_failure();
        cb.record_failure();
        assert_eq!(cb.state(), CircuitState::Open);
        let remaining = cb.time_until_probe();
        assert!(
            remaining.is_some(),
            "Open state must report time until probe"
        );
        assert!(
            remaining.expect("just checked is_some") <= Duration::from_millis(50),
            "time_until_probe must be <= pause_duration"
        );
    }

    #[test]
    fn test_failure_threshold_configurable() {
        let config = ResilienceConfig {
            failure_threshold: 5,
            ..fast_config()
        };
        let cb = CircuitBreaker::new(config);
        // 4 failures: still closed (threshold is 5)
        for _ in 0..4 {
            cb.record_failure();
        }
        assert_eq!(
            cb.state(),
            CircuitState::Closed,
            "4 failures with threshold=5 must stay Closed"
        );
        // 5th failure: opens
        cb.record_failure();
        assert_eq!(
            cb.state(),
            CircuitState::Open,
            "5th failure with threshold=5 must open the circuit"
        );
    }
}
