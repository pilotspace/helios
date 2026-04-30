//! `ProviderRateLimiter` — per-provider token-bucket rate limiting (T7, Phase 18).
//!
//! # Design
//!
//! Each provider gets an independent `TokenBucket` tracking two budgets:
//!
//! - **tokens/min** — cumulative token spend (input + output).
//! - **requests/min** — call count.
//!
//! Budgets refill once per minute using a sliding-window approach: on each
//! `try_acquire` the elapsed time since the last refill is computed; if ≥ 60 s
//! the counters reset. Partial-minute refill is **not** pro-rated — the full
//! window resets when any call is made after the window expires.
//!
//! # Locking discipline
//!
//! Internal state is `Mutex<BucketState>`. The guard drops BEFORE any `.await`
//! per `#![deny(clippy::await_holding_lock)]` in the workspace.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use helios_core::model::Provider;

/// Window length for the sliding-window rate limiter.
const WINDOW: Duration = Duration::from_secs(60);

/// Per-provider rate-limit configuration, loadable from `settings.toml`.
#[derive(Clone, Debug, Default)]
pub struct ProviderLimitConfig {
    /// Maximum tokens (input + output) allowed per minute. `None` = unlimited.
    pub tokens_per_min: Option<u64>,
    /// Maximum requests allowed per minute. `None` = unlimited.
    pub requests_per_min: Option<u64>,
}

/// Outcome of a `try_acquire` call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AcquireResult {
    /// Request permitted; proceed.
    Allowed,
    /// Token budget exceeded for the current window.
    TokensBudgetExceeded {
        /// Approximate ms until the window resets.
        retry_after_ms: u64,
    },
    /// Request-count budget exceeded for the current window.
    RequestsBudgetExceeded {
        /// Approximate ms until the window resets.
        retry_after_ms: u64,
    },
}

/// Internal sliding-window bucket state.
struct BucketState {
    tokens_used: u64,
    requests_used: u64,
    window_start: Instant,
}

impl BucketState {
    fn new() -> Self {
        Self {
            tokens_used: 0,
            requests_used: 0,
            window_start: Instant::now(),
        }
    }

    /// Reset counters if the current window has expired.
    fn maybe_reset(&mut self) {
        if self.window_start.elapsed() >= WINDOW {
            self.tokens_used = 0;
            self.requests_used = 0;
            self.window_start = Instant::now();
        }
    }

    /// Milliseconds remaining in the current window.
    #[allow(clippy::cast_possible_truncation)]
    fn ms_until_reset(&self) -> u64 {
        let elapsed = self.window_start.elapsed();
        if elapsed >= WINDOW {
            0
        } else {
            WINDOW.saturating_sub(elapsed).as_millis() as u64
        }
    }
}

/// Per-provider token-bucket rate limiter.
///
/// Construct via [`ProviderRateLimiter::new`]. Call [`try_acquire`] before
/// each model request; call [`record_usage`] after to account for tokens used.
pub struct ProviderRateLimiter {
    config: ProviderLimitConfig,
    state: Arc<Mutex<BucketState>>,
}

impl ProviderRateLimiter {
    /// Create a new rate limiter with the given config.
    #[must_use]
    pub fn new(config: ProviderLimitConfig) -> Self {
        Self {
            config,
            state: Arc::new(Mutex::new(BucketState::new())),
        }
    }

    /// Try to acquire a slot for one request.
    ///
    /// Checks both request-count and token-budget limits. Returns
    /// [`AcquireResult::Allowed`] if the call is permitted; the appropriate
    /// budget-exceeded variant otherwise.
    ///
    /// The request counter is incremented on success. Tokens are recorded
    /// separately via [`record_usage`] once the actual token count is known.
    ///
    /// # Panics
    ///
    /// Panics if the internal mutex is poisoned.
    #[must_use]
    pub fn try_acquire(&self) -> AcquireResult {
        let mut guard = self.state.lock().expect("rate limiter lock poisoned");
        guard.maybe_reset();

        // Check requests/min limit first
        if self
            .config
            .requests_per_min
            .is_some_and(|lim| guard.requests_used >= lim)
        {
            return AcquireResult::RequestsBudgetExceeded {
                retry_after_ms: guard.ms_until_reset(),
            };
        }

        // Check tokens/min limit (pre-flight, actual tokens recorded via record_usage)
        if self
            .config
            .tokens_per_min
            .is_some_and(|lim| guard.tokens_used >= lim)
        {
            return AcquireResult::TokensBudgetExceeded {
                retry_after_ms: guard.ms_until_reset(),
            };
        }

        // Permit the request and increment counter
        guard.requests_used += 1;
        AcquireResult::Allowed
    }

    /// Record actual token usage after a completed request.
    ///
    /// This deducts from the token budget for the current window. If called
    /// after the window resets it is a no-op (the window already cleared).
    ///
    /// # Panics
    ///
    /// Panics if the internal mutex is poisoned.
    pub fn record_usage(&self, tokens: u64) {
        let mut guard = self.state.lock().expect("rate limiter lock poisoned");
        // If window already reset, this usage belongs to the new window.
        guard.maybe_reset();
        guard.tokens_used = guard.tokens_used.saturating_add(tokens);
    }

    /// Current tokens used in this window.
    ///
    /// # Panics
    ///
    /// Panics if the internal mutex is poisoned.
    #[must_use]
    pub fn tokens_used(&self) -> u64 {
        let mut guard = self.state.lock().expect("rate limiter lock poisoned");
        guard.maybe_reset();
        guard.tokens_used
    }

    /// Current requests used in this window.
    ///
    /// # Panics
    ///
    /// Panics if the internal mutex is poisoned.
    #[must_use]
    pub fn requests_used(&self) -> u64 {
        let mut guard = self.state.lock().expect("rate limiter lock poisoned");
        guard.maybe_reset();
        guard.requests_used
    }
}

/// A registry of per-provider rate limiters, keyed by [`Provider`].
///
/// Constructed once at startup; cloned cheaply via inner `Arc`.
#[derive(Clone, Default)]
pub struct RateLimiterRegistry {
    limiters: std::collections::HashMap<String, Arc<ProviderRateLimiter>>,
}

impl RateLimiterRegistry {
    /// Create a new empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a limiter for a provider.
    pub fn register(&mut self, provider: Provider, config: ProviderLimitConfig) {
        let key = format!("{provider:?}");
        self.limiters
            .insert(key, Arc::new(ProviderRateLimiter::new(config)));
    }

    /// Get the limiter for a provider, if one was registered.
    #[must_use]
    pub fn get(&self, provider: Provider) -> Option<Arc<ProviderRateLimiter>> {
        let key = format!("{provider:?}");
        self.limiters.get(&key).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limiter_with(
        tokens_per_min: Option<u64>,
        requests_per_min: Option<u64>,
    ) -> ProviderRateLimiter {
        ProviderRateLimiter::new(ProviderLimitConfig {
            tokens_per_min,
            requests_per_min,
        })
    }

    // T7 Test 1: Limiter allows requests within budget
    #[test]
    fn rate_limiter_allows_within_budget() {
        let lim = limiter_with(Some(10_000), Some(10));

        let result = lim.try_acquire();
        assert_eq!(
            result,
            AcquireResult::Allowed,
            "first request within budget must be allowed"
        );

        lim.record_usage(100);
        assert_eq!(lim.tokens_used(), 100, "token usage must be recorded");
        assert_eq!(lim.requests_used(), 1, "request count must increment");
    }

    // T7 Test 2: Limiter blocks when request count budget exceeded
    #[test]
    fn rate_limiter_blocks_over_request_budget() {
        let lim = limiter_with(None, Some(2));

        assert_eq!(lim.try_acquire(), AcquireResult::Allowed, "1st request");
        assert_eq!(lim.try_acquire(), AcquireResult::Allowed, "2nd request");

        // 3rd request should be blocked
        let result = lim.try_acquire();
        assert!(
            matches!(result, AcquireResult::RequestsBudgetExceeded { .. }),
            "3rd request must be blocked: {result:?}"
        );
    }

    // T7 Test 3: Limiter blocks when token budget exceeded
    #[test]
    fn rate_limiter_blocks_over_token_budget() {
        let lim = limiter_with(Some(500), Some(100));

        // First request is allowed and records token usage.
        assert_eq!(lim.try_acquire(), AcquireResult::Allowed);
        lim.record_usage(600); // exceed 500 token budget

        // Next try_acquire checks tokens_used >= 500 and blocks.
        let result = lim.try_acquire();
        assert!(
            matches!(result, AcquireResult::TokensBudgetExceeded { .. }),
            "must block after token budget exhausted: {result:?}"
        );
    }

    // T7 Test 4: Unlimited config always allows
    #[test]
    fn rate_limiter_unlimited_config_always_allows() {
        let lim = limiter_with(None, None);
        for _ in 0..1000 {
            assert_eq!(lim.try_acquire(), AcquireResult::Allowed);
            lim.record_usage(1_000_000);
        }
    }

    // T7 Test 5: RateLimiterRegistry get/register roundtrip
    #[test]
    fn rate_limiter_registry_roundtrip() {
        let mut reg = RateLimiterRegistry::new();
        reg.register(
            Provider::Anthropic,
            ProviderLimitConfig {
                requests_per_min: Some(5),
                ..Default::default()
            },
        );

        let lim = reg.get(Provider::Anthropic);
        assert!(lim.is_some(), "registered limiter must be retrievable");

        let lim = lim.unwrap();
        for _ in 0..5 {
            assert_eq!(lim.try_acquire(), AcquireResult::Allowed);
        }
        assert!(
            matches!(
                lim.try_acquire(),
                AcquireResult::RequestsBudgetExceeded { .. }
            ),
            "6th request must be blocked"
        );

        // Unregistered provider returns None
        assert!(reg.get(Provider::OpenAI).is_none());
    }
}
