//! `CostTracker` — per-session and per-day USD spend tracking (T8, Phase 18).
//!
//! # Design
//!
//! `CostTracker` accumulates token usage from [`TokenUsage`] events, converts
//! to USD using a [`Pricing`] rate card, and computes both session-scoped and
//! day-scoped totals. Crossing [`CostConfig::warn_threshold_usd`] emits a
//! non-blocking notification; crossing [`CostConfig::hard_cap_usd`] cancels
//! the active run via [`CancellationToken`] and returns
//! [`CostLimitReached::HardCap`].
//!
//! # Locking discipline
//!
//! Internal state is `Mutex<CostState>`. The guard drops BEFORE any `.await`
//! per `#![deny(clippy::await_holding_lock)]` in the workspace.
//!
//! # Day boundary
//!
//! "Today" is the UTC calendar date at the time `add_usage` is called.
//! When the date changes, the day accumulator resets. Across-session totals
//! are **not** persisted in this layer — callers that need persistence should
//! call `session_cost_usd()` and save it alongside the session record.

use std::sync::Mutex;

use chrono::{DateTime, NaiveDate, Utc};
use helios_core::model::{Pricing, TokenUsage};
use helios_core::traits::CancellationToken;

/// Configuration for cost limits, loadable from `<proj>/.helios/settings.toml`.
#[derive(Clone, Debug, Default)]
pub struct CostConfig {
    /// Emit a non-blocking warning when the session cost crosses this amount.
    /// `None` = no warning.
    pub warn_threshold_usd: Option<f64>,
    /// Cancel the active run when the session cost crosses this amount.
    /// `None` = no hard cap.
    pub hard_cap_usd: Option<f64>,
}

/// Outcome of [`CostTracker::add_usage`].
#[derive(Debug, Clone, PartialEq)]
pub enum CostEvent {
    /// Normal accumulation; no threshold crossed.
    Ok,
    /// Session cost crossed `warn_threshold_usd`.
    WarnThresholdCrossed {
        /// Current session cost in USD.
        session_usd: f64,
        /// Configured warn threshold.
        threshold_usd: f64,
    },
    /// Session cost crossed `hard_cap_usd`; [`CancellationToken`] has been
    /// cancelled. Callers should surface this as a fatal error.
    HardCapExceeded {
        /// Current session cost in USD.
        session_usd: f64,
        /// Configured hard cap.
        cap_usd: f64,
    },
}

/// Internal mutable cost state.
struct CostState {
    /// Cumulative cost for the current session (USD).
    session_usd: f64,
    /// Cumulative cost for today (UTC, resets at midnight).
    day_usd: f64,
    /// UTC date for which `day_usd` was last accumulated.
    day_date: NaiveDate,
    /// Whether the warn threshold has already been signalled this session
    /// (avoids repeated notifications).
    warn_signalled: bool,
}

impl CostState {
    fn new(now: DateTime<Utc>) -> Self {
        Self {
            session_usd: 0.0,
            day_usd: 0.0,
            day_date: now.date_naive(),
            warn_signalled: false,
        }
    }

    /// Reset the day accumulator if the UTC date has changed.
    fn maybe_reset_day(&mut self, now: DateTime<Utc>) {
        let today = now.date_naive();
        if today != self.day_date {
            self.day_usd = 0.0;
            self.day_date = today;
        }
    }
}

/// Thread-safe cost accumulator.
///
/// Construct via [`CostTracker::new`]; call [`add_usage`] after each model
/// response; poll [`session_cost_usd`] and [`day_cost_usd`] for display.
pub struct CostTracker {
    state: Mutex<CostState>,
    config: CostConfig,
    cancel: CancellationToken,
}

impl CostTracker {
    /// Create a new tracker.
    ///
    /// `cancel` is the session-level cancellation token that will be cancelled
    /// if the hard cap is reached.
    #[must_use]
    pub fn new(config: CostConfig, cancel: CancellationToken) -> Self {
        Self {
            state: Mutex::new(CostState::new(Utc::now())),
            config,
            cancel,
        }
    }

    /// Compute the USD cost of one [`TokenUsage`] against a [`Pricing`] rate card.
    ///
    /// For `Pricing::TwoTier`, uses the planner card (conservative estimate).
    #[must_use]
    pub fn compute_cost(usage: &TokenUsage, pricing: &Pricing) -> f64 {
        match pricing {
            Pricing::Single {
                prompt_per_million,
                completion_per_million,
                cache_write_per_million,
                cache_read_per_million,
            } => {
                let prompt = f64::from(usage.prompt_tokens) * prompt_per_million / 1_000_000.0;
                let completion =
                    f64::from(usage.completion_tokens) * completion_per_million / 1_000_000.0;
                let cache_write = cache_write_per_million.map_or(0.0, |r| {
                    f64::from(usage.cache_creation_tokens) * r / 1_000_000.0
                });
                let cache_read = cache_read_per_million.map_or(0.0, |r| {
                    f64::from(usage.cache_read_tokens) * r / 1_000_000.0
                });
                prompt + completion + cache_write + cache_read
            },
            Pricing::TwoTier { planner, .. } => Self::compute_cost(usage, planner),
        }
    }

    /// Record token usage for the given pricing card.
    ///
    /// Returns a [`CostEvent`] indicating whether a threshold was crossed.
    /// If the hard cap is crossed, the [`CancellationToken`] is cancelled.
    ///
    /// # Panics
    ///
    /// Panics if the internal mutex is poisoned.
    pub fn add_usage(&self, usage: &TokenUsage, pricing: &Pricing) -> CostEvent {
        let cost = Self::compute_cost(usage, pricing);
        let now = Utc::now();

        let (session_usd, warn_threshold_crossed, hard_cap_crossed) = {
            let mut guard = self.state.lock().expect("cost tracker lock poisoned");
            guard.maybe_reset_day(now);
            guard.session_usd += cost;
            guard.day_usd += cost;

            let session = guard.session_usd;

            let warn = self
                .config
                .warn_threshold_usd
                .is_some_and(|t| session >= t && !guard.warn_signalled);
            if warn {
                guard.warn_signalled = true;
            }

            let hard = self.config.hard_cap_usd.is_some_and(|cap| session >= cap);
            (session, warn, hard)
        }; // lock released here

        if hard_cap_crossed {
            self.cancel.cancel();
            return CostEvent::HardCapExceeded {
                session_usd,
                cap_usd: self.config.hard_cap_usd.expect("checked above"),
            };
        }

        if warn_threshold_crossed {
            return CostEvent::WarnThresholdCrossed {
                session_usd,
                threshold_usd: self.config.warn_threshold_usd.expect("checked above"),
            };
        }

        CostEvent::Ok
    }

    /// Current session cost in USD.
    ///
    /// # Panics
    ///
    /// Panics if the internal mutex is poisoned.
    #[must_use]
    pub fn session_cost_usd(&self) -> f64 {
        let guard = self.state.lock().expect("cost tracker lock poisoned");
        guard.session_usd
    }

    /// Current day cost in USD (UTC date, resets at midnight).
    ///
    /// # Panics
    ///
    /// Panics if the internal mutex is poisoned.
    #[must_use]
    pub fn day_cost_usd(&self) -> f64 {
        let guard = self.state.lock().expect("cost tracker lock poisoned");
        guard.day_usd
    }

    /// Format a human-readable summary: `"$X.XX today · $Y.YY session"`.
    ///
    /// # Panics
    ///
    /// Panics if the internal mutex is poisoned.
    #[must_use]
    pub fn summary(&self) -> String {
        let guard = self.state.lock().expect("cost tracker lock poisoned");
        format!(
            "${:.2} today · ${:.2} session",
            guard.day_usd, guard.session_usd
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Helper to build a simple `Pricing::Single` for tests.
    fn single_pricing(prompt_per_m: f64, completion_per_m: f64) -> Pricing {
        Pricing::Single {
            prompt_per_million: prompt_per_m,
            completion_per_million: completion_per_m,
            cache_write_per_million: None,
            cache_read_per_million: None,
        }
    }

    fn usage(prompt: u32, completion: u32) -> TokenUsage {
        TokenUsage {
            prompt_tokens: prompt,
            completion_tokens: completion,
            cache_read_tokens: 0,
            cache_creation_tokens: 0,
        }
    }

    // T8 Test 1: CostTracker accumulates per session
    #[test]
    fn cost_tracker_accumulates_per_session() {
        let pricing = single_pricing(3.0, 15.0); // $3/$15 per million
        let tracker = CostTracker::new(CostConfig::default(), CancellationToken::new());

        // 1M prompt tokens = $3, 100k completion = $1.50
        tracker.add_usage(&usage(1_000_000, 100_000), &pricing);
        let cost = tracker.session_cost_usd();
        assert!(
            (cost - 4.5).abs() < 1e-9,
            "session cost must be $4.50, got {cost}"
        );

        // Add another 500k prompt = $1.50
        tracker.add_usage(&usage(500_000, 0), &pricing);
        let cost2 = tracker.session_cost_usd();
        assert!(
            (cost2 - 6.0).abs() < 1e-9,
            "session cost must be $6.00 after 2nd add, got {cost2}"
        );
    }

    // T8 Test 2: Day and session accumulators track independently within a day
    #[test]
    fn cost_tracker_accumulates_per_day() {
        let pricing = single_pricing(1.0, 1.0);
        let tracker = CostTracker::new(CostConfig::default(), CancellationToken::new());

        tracker.add_usage(&usage(1_000_000, 0), &pricing);
        tracker.add_usage(&usage(1_000_000, 0), &pricing);

        // Same session same day → both accumulators should match
        let session = tracker.session_cost_usd();
        let day = tracker.day_cost_usd();
        assert!(
            (session - 2.0).abs() < 1e-9,
            "session must be $2.00, got {session}"
        );
        assert!((day - 2.0).abs() < 1e-9, "day must be $2.00, got {day}");
    }

    // T8 Test 3: WarnThresholdCrossed emitted at threshold
    #[test]
    fn cost_tracker_emits_warn_at_threshold() {
        let pricing = single_pricing(1.0, 0.0);
        let config = CostConfig {
            warn_threshold_usd: Some(0.50),
            hard_cap_usd: None,
        };
        let tracker = CostTracker::new(config, CancellationToken::new());

        // $0.30 — under threshold
        let ev1 = tracker.add_usage(&usage(300_000, 0), &pricing);
        assert_eq!(ev1, CostEvent::Ok, "under threshold must return Ok");

        // $0.30 more → total $0.60, crosses $0.50 threshold
        let ev2 = tracker.add_usage(&usage(300_000, 0), &pricing);
        assert!(
            matches!(ev2, CostEvent::WarnThresholdCrossed { .. }),
            "crossing threshold must emit WarnThresholdCrossed, got {ev2:?}"
        );

        // Third call — warn already signalled, must return Ok (not repeated)
        let ev3 = tracker.add_usage(&usage(100_000, 0), &pricing);
        assert_eq!(
            ev3,
            CostEvent::Ok,
            "warn must not be repeated after first signal"
        );
    }

    // T8 Test 4: HardCapExceeded cancels the token and returns correct event
    #[test]
    fn cost_tracker_cancels_at_hard_cap() {
        let pricing = single_pricing(1.0, 0.0);
        let config = CostConfig {
            warn_threshold_usd: None,
            hard_cap_usd: Some(1.0),
        };
        let cancel = CancellationToken::new();
        let tracker = CostTracker::new(config, cancel.clone());

        // $0.80 — under cap
        let ev1 = tracker.add_usage(&usage(800_000, 0), &pricing);
        assert_eq!(ev1, CostEvent::Ok);
        assert!(!cancel.is_cancelled(), "token must not be cancelled yet");

        // $0.30 more → total $1.10, crosses $1.00 cap
        let ev2 = tracker.add_usage(&usage(300_000, 0), &pricing);
        assert!(
            matches!(ev2, CostEvent::HardCapExceeded { .. }),
            "crossing hard cap must emit HardCapExceeded, got {ev2:?}"
        );
        assert!(
            cancel.is_cancelled(),
            "CancellationToken must be cancelled at hard cap"
        );
    }

    // T8 Test 5: summary() formats correctly
    #[test]
    fn cost_tracker_summary_format() {
        let pricing = single_pricing(1.0, 0.0);
        let tracker = CostTracker::new(CostConfig::default(), CancellationToken::new());
        tracker.add_usage(&usage(1_234_000, 0), &pricing);
        let s = tracker.summary();
        // Expect "$1.23 today · $1.23 session"
        assert!(s.contains("today"), "summary must contain 'today': {s}");
        assert!(s.contains("session"), "summary must contain 'session': {s}");
        assert!(s.contains("1.23"), "summary must contain cost: {s}");
    }
}
