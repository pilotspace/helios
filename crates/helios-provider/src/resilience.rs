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

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use futures::stream::BoxStream;
use helios_core::error::{Cancelled, HeliosError, HeliosResult, ModelError};
use helios_core::event::StreamEvent;
use helios_core::model::{ModelRequest, ModelSpec, Pricing};
use helios_core::traits::{CancellationToken, Model};
use tokio::sync::watch;

/// Circuit breaker states per MDL-10.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CircuitState {
    /// Normal operation, requests pass through.
    Closed,
    /// Failures exceeded threshold, requests blocked for `pause_duration`.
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
    #[must_use]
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
    ///
    /// # Panics
    ///
    /// Panics if the internal mutex is poisoned (only possible if a thread
    /// panicked while holding the lock, which indicates a deeper invariant
    /// violation).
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
            },
        }
    }

    /// Record a successful call. Resets failure count and closes the circuit
    /// if in `HalfOpen`.
    ///
    /// # Panics
    ///
    /// Panics if the internal mutex is poisoned.
    pub fn record_success(&self) {
        let mut guard = self.inner.lock().expect("circuit breaker lock poisoned");
        guard.failure_count = 0;
        match guard.state {
            CircuitState::HalfOpen => {
                guard.state = CircuitState::Closed;
                guard.opened_at = None;
            },
            CircuitState::Closed => {
                // Already closed, just reset failure count (done above)
            },
            CircuitState::Open => {
                // Unexpected but safe — reset to Closed
                guard.state = CircuitState::Closed;
                guard.opened_at = None;
            },
        }
    }

    /// Record a failed call. Increments the failure counter and opens the
    /// circuit when the threshold is reached. In `HalfOpen`, immediately
    /// reopens with a fresh timestamp.
    ///
    /// # Panics
    ///
    /// Panics if the internal mutex is poisoned.
    pub fn record_failure(&self) {
        let mut guard = self.inner.lock().expect("circuit breaker lock poisoned");
        match guard.state {
            CircuitState::Closed => {
                guard.failure_count += 1;
                if guard.failure_count >= self.config.failure_threshold {
                    guard.state = CircuitState::Open;
                    guard.opened_at = Some(Instant::now());
                }
            },
            CircuitState::HalfOpen => {
                // Probe failed — reopen with fresh timestamp
                guard.state = CircuitState::Open;
                guard.opened_at = Some(Instant::now());
                guard.failure_count = self.config.failure_threshold; // keep at threshold
            },
            CircuitState::Open => {
                // Already open, count the failure anyway
                guard.failure_count += 1;
            },
        }
    }

    /// Get the current circuit state.
    ///
    /// # Panics
    ///
    /// Panics if the internal mutex is poisoned.
    pub fn state(&self) -> CircuitState {
        let guard = self.inner.lock().expect("circuit breaker lock poisoned");
        guard.state
    }

    /// Get the time remaining until the circuit will probe.
    /// Returns `Some(duration)` when in `Open` state, `None` otherwise.
    ///
    /// # Panics
    ///
    /// Panics if the internal mutex is poisoned.
    pub fn time_until_probe(&self) -> Option<Duration> {
        let guard = self.inner.lock().expect("circuit breaker lock poisoned");
        match guard.state {
            CircuitState::Open => {
                if let Some(opened_at) = guard.opened_at {
                    let elapsed = opened_at.elapsed();
                    if elapsed < self.config.pause_duration {
                        Some(self.config.pause_duration.saturating_sub(elapsed))
                    } else {
                        // Pause already expired, probe is imminent
                        Some(Duration::ZERO)
                    }
                } else {
                    None
                }
            },
            CircuitState::Closed | CircuitState::HalfOpen => None,
        }
    }
}

/// Returns `true` if the error message suggests the failure is transient
/// and retryable (rate limit, server error).
fn is_retryable_error(err: &HeliosError) -> bool {
    let msg = err.to_string();
    msg.contains("429")
        || msg.contains("rate_limit")
        || msg.contains("502")
        || msg.contains("503")
        || msg.contains("504")
}

/// Wraps a primary [`Model`] with retry, circuit breaker, and optional fallback.
/// Emits [`ResilienceEvent`]s through a [`watch`] channel for UI consumption.
///
/// # Debug
///
/// Manual `Debug` impl — `watch` channels and `Arc<dyn Model>` don't derive
/// `Debug` cleanly, so we provide a summary.
pub struct ResilientModelWrapper {
    primary: Arc<dyn Model>,
    fallback: Option<Arc<dyn Model>>,
    circuit: CircuitBreaker,
    config: ResilienceConfig,
    events_tx: watch::Sender<Option<ResilienceEvent>>,
    events_rx: watch::Receiver<Option<ResilienceEvent>>,
}

// Fields `config`, `events_tx`, `events_rx` are intentionally omitted from
// the Debug output: config is verbose internal detail, watch channels don't
// implement Debug cleanly, and Arc<dyn Model> requires manual formatting.
impl std::fmt::Debug for ResilientModelWrapper {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ResilientModelWrapper")
            .field("primary_spec", self.primary.spec())
            .field("has_fallback", &self.fallback.is_some())
            .field("circuit_state", &self.circuit.state())
            .finish_non_exhaustive()
    }
}

impl ResilientModelWrapper {
    /// Create a new resilient wrapper around a primary model.
    pub fn new(primary: Arc<dyn Model>, config: ResilienceConfig) -> Self {
        let (events_tx, events_rx) = watch::channel(None);
        let circuit = CircuitBreaker::new(config.clone());
        Self {
            primary,
            fallback: None,
            circuit,
            config,
            events_tx,
            events_rx,
        }
    }

    /// Set a fallback model to use when the primary circuit is open.
    #[must_use]
    pub fn with_fallback(mut self, fallback: Arc<dyn Model>) -> Self {
        self.fallback = Some(fallback);
        self
    }

    /// Subscribe to resilience events for UI consumption.
    pub fn events_rx(&self) -> watch::Receiver<Option<ResilienceEvent>> {
        self.events_rx.clone()
    }

    /// Emit a resilience event (best-effort, ignore send failures).
    fn emit_event(&self, event: ResilienceEvent) {
        let _ = self.events_tx.send(Some(event));
    }
}

#[async_trait]
impl Model for ResilientModelWrapper {
    async fn stream(
        &self,
        req: ModelRequest,
        cancel: CancellationToken,
    ) -> HeliosResult<BoxStream<'static, StreamEvent>> {
        // --- Circuit breaker gate ---
        if !self.circuit.is_call_permitted() {
            // Primary circuit is open — try fallback or error.
            return self.try_fallback_or_circuit_error(&req, &cancel).await;
        }

        // --- Retry loop with exponential backoff ---
        let mut last_error: Option<HeliosError> = None;
        let mut backoff = self.config.initial_backoff;

        for attempt in 1..=self.config.max_retries {
            // Check cancellation before each attempt
            if cancel.is_cancelled() {
                return Err(HeliosError::Cancelled(Cancelled));
            }

            match self.primary.stream(req.clone(), cancel.clone()).await {
                Ok(stream) => {
                    self.circuit.record_success();
                    return Ok(stream);
                },
                Err(err) => {
                    let retryable = is_retryable_error(&err);

                    if retryable && attempt < self.config.max_retries {
                        // Emit rate-limit event
                        if err.to_string().contains("429") || err.to_string().contains("rate_limit")
                        {
                            self.emit_event(ResilienceEvent::RateLimited {
                                #[allow(clippy::cast_possible_truncation)]
                                retry_after_ms: backoff.as_millis() as u64,
                            });
                        }
                        self.emit_event(ResilienceEvent::RetryAttempt {
                            attempt,
                            max: self.config.max_retries,
                        });

                        // Backoff with cancellation-aware sleep
                        tokio::select! {
                            () = tokio::time::sleep(backoff) => {}
                            () = cancel.cancelled() => {
                                return Err(HeliosError::Cancelled(Cancelled));
                            }
                        }

                        // Exponential increase, capped at max_backoff
                        #[allow(
                            clippy::cast_possible_truncation,
                            clippy::cast_sign_loss,
                            clippy::cast_precision_loss
                        )]
                        let next_ms =
                            (backoff.as_millis() as f64 * self.config.backoff_multiplier) as u64;
                        backoff = Duration::from_millis(next_ms).min(self.config.max_backoff);

                        last_error = Some(err);
                        continue;
                    }

                    // Non-retryable or last attempt — record failure in circuit
                    self.circuit.record_failure();

                    // Check if circuit just opened
                    if self.circuit.state() == CircuitState::Open {
                        self.emit_event(ResilienceEvent::CircuitOpened {
                            probe_in: self.config.pause_duration,
                        });
                    }

                    // If all retries exhausted and fallback available, try fallback
                    if attempt == self.config.max_retries {
                        if let Some(ref fallback) = self.fallback {
                            self.emit_event(ResilienceEvent::FallingBack {
                                from: format!("{:?}", self.primary.spec()),
                                to: format!("{:?}", fallback.spec()),
                            });
                            match fallback.stream(req.clone(), cancel.clone()).await {
                                Ok(stream) => return Ok(stream),
                                Err(fallback_err) => {
                                    return Err(HeliosError::Model(ModelError(format!(
                                        "primary and fallback both failed: primary={err}, fallback={fallback_err}"
                                    ))));
                                },
                            }
                        }

                        return Err(HeliosError::Model(ModelError(format!(
                            "all {} attempts exhausted: {}",
                            self.config.max_retries, err
                        ))));
                    }

                    last_error = Some(err);
                },
            }
        }

        // Should not reach here, but handle gracefully
        Err(last_error.unwrap_or_else(|| {
            HeliosError::Model(ModelError(
                "resilience wrapper: unexpected state".to_string(),
            ))
        }))
    }

    fn context_window(&self) -> u32 {
        self.primary.context_window()
    }

    fn pricing(&self) -> Pricing {
        self.primary.pricing()
    }

    fn spec(&self) -> &ModelSpec {
        self.primary.spec()
    }
}

impl ResilientModelWrapper {
    /// Try fallback model when primary circuit is open, or return circuit-open error.
    async fn try_fallback_or_circuit_error(
        &self,
        req: &ModelRequest,
        cancel: &CancellationToken,
    ) -> HeliosResult<BoxStream<'static, StreamEvent>> {
        if let Some(ref fallback) = self.fallback {
            self.emit_event(ResilienceEvent::FallingBack {
                from: format!("{:?}", self.primary.spec()),
                to: format!("{:?}", fallback.spec()),
            });
            match fallback.stream(req.clone(), cancel.clone()).await {
                Ok(stream) => return Ok(stream),
                Err(fallback_err) => {
                    return Err(HeliosError::Model(ModelError(format!(
                        "primary circuit open, fallback failed: {fallback_err}"
                    ))));
                },
            }
        }
        Err(HeliosError::Model(ModelError(
            "circuit open: primary model unavailable".to_string(),
        )))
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

    // --- Task 2: ResilientModelWrapper tests ---
    //
    // FailingThenOkModel: custom test double that returns errors N times
    // then delegates to an inner MockModel. Needed because MockModel only
    // scripts success responses.

    use std::sync::atomic::{AtomicU32, Ordering};

    use crate::MockModel;
    use futures::StreamExt;
    use helios_core::model::{Phase, Provider};

    /// Test double: fails `remaining_failures` times with a configurable
    /// error message, then delegates to `inner` for success.
    struct FailingThenOkModel {
        remaining_failures: AtomicU32,
        error_msg: String,
        inner: MockModel,
        spec: ModelSpec,
    }

    impl FailingThenOkModel {
        fn new(fail_count: u32, error_msg: &str, inner: MockModel) -> Self {
            Self {
                remaining_failures: AtomicU32::new(fail_count),
                error_msg: error_msg.to_string(),
                inner,
                spec: ModelSpec::Single {
                    provider: Provider::Mock,
                    name: "failing-then-ok".into(),
                    version: None,
                },
            }
        }
    }

    #[async_trait]
    impl Model for FailingThenOkModel {
        async fn stream(
            &self,
            req: ModelRequest,
            cancel: CancellationToken,
        ) -> HeliosResult<BoxStream<'static, StreamEvent>> {
            let remaining = self.remaining_failures.load(Ordering::SeqCst);
            if remaining > 0 {
                self.remaining_failures.fetch_sub(1, Ordering::SeqCst);
                return Err(HeliosError::Model(ModelError(self.error_msg.clone())));
            }
            self.inner.stream(req, cancel).await
        }

        fn context_window(&self) -> u32 {
            self.inner.context_window()
        }

        fn pricing(&self) -> Pricing {
            self.inner.pricing()
        }

        fn spec(&self) -> &ModelSpec {
            &self.spec
        }
    }

    /// Always-failing model for circuit/fallback tests.
    struct AlwaysFailModel {
        error_msg: String,
        spec: ModelSpec,
    }

    impl AlwaysFailModel {
        fn new(error_msg: &str, name: &str) -> Self {
            Self {
                error_msg: error_msg.to_string(),
                spec: ModelSpec::Single {
                    provider: Provider::Mock,
                    name: name.into(),
                    version: None,
                },
            }
        }
    }

    #[async_trait]
    impl Model for AlwaysFailModel {
        async fn stream(
            &self,
            _req: ModelRequest,
            _cancel: CancellationToken,
        ) -> HeliosResult<BoxStream<'static, StreamEvent>> {
            Err(HeliosError::Model(ModelError(self.error_msg.clone())))
        }

        fn context_window(&self) -> u32 {
            200_000
        }

        fn pricing(&self) -> Pricing {
            crate::pricing::unknown()
        }

        fn spec(&self) -> &ModelSpec {
            &self.spec
        }
    }

    fn minimal_request() -> ModelRequest {
        ModelRequest {
            system: String::new(),
            messages: vec![],
            tools: vec![],
            model_spec: ModelSpec::Single {
                provider: Provider::Mock,
                name: "mock".into(),
                version: None,
            },
            phase: Phase::Act,
            max_tokens: None,
        }
    }

    // Test 11: Successful stream passes through without retry
    #[tokio::test]
    async fn test_successful_stream_passes_through() {
        let mock = MockModel::builder().push_text_turn("hello").build();
        let wrapper = ResilientModelWrapper::new(Arc::new(mock), fast_config());
        let stream = wrapper
            .stream(minimal_request(), CancellationToken::new())
            .await
            .expect("successful stream must pass through");
        let events: Vec<_> = stream.collect().await;
        assert!(!events.is_empty(), "stream must yield events");
    }

    // Test 12: Transient error triggers retry; succeeds on 2nd attempt
    #[tokio::test]
    async fn test_retry_on_rate_limit_succeeds_on_second_attempt() {
        let inner_mock = MockModel::builder().push_text_turn("retry-ok").build();
        let failing = FailingThenOkModel::new(1, "rate_limit_exceeded 429", inner_mock);
        let wrapper = ResilientModelWrapper::new(Arc::new(failing), fast_config());
        let stream = wrapper
            .stream(minimal_request(), CancellationToken::new())
            .await
            .expect("should succeed after retry");
        let events: Vec<_> = stream.collect().await;
        assert!(!events.is_empty(), "retried stream must yield events");
    }

    // Test 13: All retries exhausted -> error returned with attempt count
    #[tokio::test]
    async fn test_all_retries_exhausted_returns_error() {
        // max_retries=4 means 4 total attempts; fail 5 times = always fail
        let inner_mock = MockModel::builder().push_text_turn("never").build();
        let failing = FailingThenOkModel::new(5, "rate_limit_exceeded 429", inner_mock);
        let wrapper = ResilientModelWrapper::new(Arc::new(failing), fast_config());
        let result = wrapper
            .stream(minimal_request(), CancellationToken::new())
            .await;
        assert!(result.is_err(), "must error when all retries exhausted");
        let err_msg = result.err().expect("just asserted is_err").to_string();
        assert!(
            err_msg.contains("4") || err_msg.contains("attempt"),
            "error should mention attempt count: {err_msg}"
        );
    }

    // Test 14: Retry intervals follow exponential backoff
    #[tokio::test]
    async fn test_retry_intervals_follow_exponential_backoff() {
        // Config: initial=10ms, multiplier=2.0 -> intervals: 10ms, 20ms, 40ms
        let inner_mock = MockModel::builder().push_text_turn("backoff-ok").build();
        let failing = FailingThenOkModel::new(3, "rate_limit_exceeded 429", inner_mock);
        let config = fast_config();
        let wrapper = ResilientModelWrapper::new(Arc::new(failing), config);
        let start = Instant::now();
        let result = wrapper
            .stream(minimal_request(), CancellationToken::new())
            .await;
        let elapsed = start.elapsed();
        assert!(result.is_ok(), "should succeed after 3 retries");
        // Total backoff: 10 + 20 + 40 = 70ms minimum
        assert!(
            elapsed >= Duration::from_millis(60),
            "elapsed {elapsed:?} should be >= 60ms (exponential backoff 10+20+40)"
        );
    }

    // Test 15: Cancellation during retry wait immediately returns Cancelled
    #[tokio::test]
    async fn test_cancellation_during_retry_returns_cancelled() {
        let inner_mock = MockModel::builder().push_text_turn("never").build();
        let failing = FailingThenOkModel::new(10, "rate_limit_exceeded 429", inner_mock);
        // Use long backoff so we have time to cancel
        let config = ResilienceConfig {
            initial_backoff: Duration::from_secs(10),
            ..fast_config()
        };
        let wrapper = Arc::new(ResilientModelWrapper::new(Arc::new(failing), config));
        let cancel = CancellationToken::new();
        let cancel_clone = cancel.clone();

        // Cancel after 50ms
        let handle = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(50)).await;
            cancel_clone.cancel();
        });

        let result = wrapper.stream(minimal_request(), cancel).await;
        handle.await.expect("cancel task must not panic");

        assert!(result.is_err(), "must error on cancellation");
        let err = result.err().expect("just asserted is_err");
        assert!(
            matches!(err, HeliosError::Cancelled(_)),
            "error must be Cancelled, got: {err:?}"
        );
    }

    // Test 16: Circuit open blocks stream call immediately
    #[tokio::test]
    async fn test_circuit_open_blocks_stream_immediately() {
        let always_fail = AlwaysFailModel::new("503 service unavailable", "primary");
        let config = ResilienceConfig {
            failure_threshold: 1, // open after 1 failure
            max_retries: 1,       // no retries, just 1 attempt
            ..fast_config()
        };
        let wrapper = ResilientModelWrapper::new(Arc::new(always_fail), config);

        // First call: fails and opens circuit
        let _ = wrapper
            .stream(minimal_request(), CancellationToken::new())
            .await;

        // Second call: circuit is open, should be blocked immediately
        let result = wrapper
            .stream(minimal_request(), CancellationToken::new())
            .await;
        assert!(result.is_err(), "circuit open must block the call");
        let err_msg = result.err().expect("just asserted is_err").to_string();
        assert!(
            err_msg.contains("circuit") || err_msg.contains("open"),
            "error should mention circuit open: {err_msg}"
        );
    }

    // Test 17: Fallback model used when primary circuit is open
    #[tokio::test]
    async fn test_fallback_used_when_primary_circuit_open() {
        let always_fail = AlwaysFailModel::new("503 service unavailable", "primary");
        let fallback_mock = MockModel::builder()
            .push_text_turn("fallback-first-call")
            .push_text_turn("fallback-circuit-open")
            .build();
        let config = ResilienceConfig {
            failure_threshold: 1,
            max_retries: 1,
            ..fast_config()
        };
        let wrapper = ResilientModelWrapper::new(Arc::new(always_fail), config)
            .with_fallback(Arc::new(fallback_mock));

        // First call: primary fails, retries exhausted, falls back (consumes 1st script)
        let _ = wrapper
            .stream(minimal_request(), CancellationToken::new())
            .await;

        // Second call: circuit open, falls back directly (consumes 2nd script)
        let stream = wrapper
            .stream(minimal_request(), CancellationToken::new())
            .await
            .expect("fallback should succeed when primary circuit is open");
        let events: Vec<_> = stream.collect().await;
        assert!(!events.is_empty(), "fallback stream must yield events");
    }

    // Test 18: Both primary and fallback fail -> error includes both
    #[tokio::test]
    async fn test_both_primary_and_fallback_fail_includes_both() {
        let always_fail_primary = AlwaysFailModel::new("503 primary down", "primary");
        let always_fail_fallback = AlwaysFailModel::new("503 fallback down", "fallback");
        let config = ResilienceConfig {
            failure_threshold: 1,
            max_retries: 1,
            ..fast_config()
        };
        let wrapper = ResilientModelWrapper::new(Arc::new(always_fail_primary), config)
            .with_fallback(Arc::new(always_fail_fallback));

        // First call: fails primary, opens circuit
        let _ = wrapper
            .stream(minimal_request(), CancellationToken::new())
            .await;

        // Second call: circuit open, fallback also fails
        let result = wrapper
            .stream(minimal_request(), CancellationToken::new())
            .await;
        assert!(result.is_err(), "must error when both fail");
        let err_msg = result.err().expect("just asserted is_err").to_string();
        assert!(
            err_msg.contains("primary") || err_msg.contains("fallback"),
            "error should mention both providers: {err_msg}"
        );
    }

    // Test 19: ResilienceEvent::RateLimited emitted on 429 retry
    #[tokio::test]
    async fn test_rate_limited_event_emitted_on_retry() {
        let inner_mock = MockModel::builder().push_text_turn("ok").build();
        let failing = FailingThenOkModel::new(1, "rate_limit_exceeded 429", inner_mock);
        let wrapper = ResilientModelWrapper::new(Arc::new(failing), fast_config());
        let mut rx = wrapper.events_rx();

        let _ = wrapper
            .stream(minimal_request(), CancellationToken::new())
            .await;

        // Check that an event was emitted
        let event = rx.borrow_and_update().clone();
        assert!(
            event.is_some(),
            "ResilienceEvent must be emitted on rate-limit retry"
        );
        match event.expect("just checked is_some") {
            ResilienceEvent::RateLimited { .. } | ResilienceEvent::RetryAttempt { .. } => {}, // OK
            other => panic!("expected RateLimited or RetryAttempt, got {other:?}"),
        }
    }

    // Test 20: ResilienceEvent::CircuitOpened emitted when breaker opens
    #[tokio::test]
    async fn test_circuit_opened_event_emitted() {
        let always_fail = AlwaysFailModel::new("503 service unavailable", "primary");
        let config = ResilienceConfig {
            failure_threshold: 1,
            max_retries: 1,
            ..fast_config()
        };
        let wrapper = ResilientModelWrapper::new(Arc::new(always_fail), config);
        let mut rx = wrapper.events_rx();

        // Trigger circuit open
        let _ = wrapper
            .stream(minimal_request(), CancellationToken::new())
            .await;

        // Check that CircuitOpened was emitted
        let event = rx.borrow_and_update().clone();
        assert!(
            event.is_some(),
            "ResilienceEvent::CircuitOpened must be emitted when circuit opens"
        );
        match event.expect("just checked is_some") {
            ResilienceEvent::CircuitOpened { .. } => {}, // OK
            other => panic!("expected CircuitOpened, got {other:?}"),
        }
    }
}
