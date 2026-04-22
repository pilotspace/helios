#![allow(
    clippy::doc_markdown,
    clippy::match_same_arms,
    clippy::redundant_pub_crate,
    clippy::inconsistent_struct_constructor,
    clippy::too_many_lines,
    clippy::needless_continue,
    clippy::manual_unwrap_or_default,
    clippy::collapsible_if,
    clippy::collapsible_match,
    clippy::items_after_statements
)]
//! Anthropic Messages API streaming adapter.
//!
//! Plan 03-02 populates this module with:
//! - [`config`] — [`AnthropicConfig`] + [`CacheControlPolicy`] (from Plan 03-01).
//! - [`sse_events`] — SSE event → [`helios_core::event::StreamEvent`] translator.
//! - [`tool_translate`] — `ToolSchema` → Anthropic `tools[]` body (D-12).
//! - [`request`] — [`helios_core::model::ModelRequest`] → Anthropic Messages
//!   request JSON body (D-02 cache-control).
//! - [`AnthropicModel`] — the full [`helios_core::traits::Model`] adapter.
//!
//! # Load-bearing invariants (CONTEXT.md)
//!
//! - **D-01** — cancellation via biased `tokio::select!`; dropping `cancel`
//!   terminates the stream within a tight latency bound.
//! - **D-02** — `cache_control` stamped on terminal system + terminal tool
//!   blocks per [`CacheControlPolicy`].
//! - **D-04** — retry the initial POST on 429 / 502 / 503 / 504 / timeout /
//!   connect with exponential-jittered backoff; fail-fast on 400 / 401 /
//!   403 / 404 / 413. **No** mid-stream retry once the body is streaming.
//! - **D-08** — `api_key: SecretString`; adapter `Debug` omits it.
//! - **D-10** — [`StreamEvent::ToolUseStart`] emitted on
//!   `content_block_start{type:tool_use}` (first-signal, not block-end).
//! - **D-11** — one authoritative
//!   [`StreamEvent::MessageDelta`]`{ usage: Some(..) }` on the terminal
//!   `message_delta` — aggregated from `message_start` + `message_delta`.
//! - **D-12** — `tools[]` direct passthrough of
//!   [`helios_core::tool::ToolSchema`].

pub mod config;
pub mod request;
pub mod sse_events;
pub mod tool_translate;

pub use config::{AnthropicConfig, CacheControlPolicy};

use std::time::Duration;

use async_trait::async_trait;
use futures::StreamExt;
use futures::stream::BoxStream;
use helios_core::error::HeliosResult;
use helios_core::event::StreamEvent;
use helios_core::model::{ModelRequest, ModelSpec, Pricing, Provider};
use helios_core::traits::{CancellationToken, Model};
use reqwest::{Client, RequestBuilder};
use reqwest_eventsource::{Event, EventSource, RequestBuilderExt};
use secrecy::ExposeSecret;

use crate::anthropic::request::build_request_body;
use crate::anthropic::sse_events::AnthropicTranslator;
use crate::error::shape_error;
use crate::pricing;
use crate::retry::RetryPolicy;

/// Fail-fast HTTP codes per D-04. Retrying these is always wrong.
const FAIL_FAST_CODES: &[u16] = &[400, 401, 403, 404, 413];
/// Retryable HTTP codes per D-04.
const RETRY_CODES: &[u16] = &[429, 502, 503, 504];

/// Anthropic Messages API streaming adapter.
///
/// Constructed from an [`AnthropicConfig`]; implements
/// [`helios_core::traits::Model`] to stream completions as
/// [`StreamEvent`]s over a single SSE connection.
///
/// # Thread safety
///
/// `AnthropicModel` is `Send + Sync + 'static`. The inner
/// [`reqwest::Client`] is cheaply cloneable and shares a connection pool.
///
/// # Debug
///
/// Manual `Debug` impl omits the API key captured inside `config`
/// (T-03-02-03 mitigation — same posture as `AnthropicConfig::fmt`).
pub struct AnthropicModel {
    /// Adapter configuration (model id, api key, retry policy, etc.).
    config: AnthropicConfig,
    /// Reusable HTTP client (connection-pooled).
    client: Client,
    /// Cached `ModelSpec::Single { provider: Anthropic, name: model_id, .. }`.
    spec: ModelSpec,
    /// Cached pricing lookup.
    pricing: Pricing,
    /// Model-id-derived context window (tokens).
    context_window: u32,
}

impl AnthropicModel {
    /// Construct a new adapter from [`AnthropicConfig`].
    ///
    /// # Errors
    ///
    /// Returns [`helios_core::error::HeliosError::Model`] with
    /// `code=client_build` if `reqwest::Client::builder().build()` fails
    /// (extremely rare — typically indicates a broken TLS config).
    pub fn new(config: AnthropicConfig) -> HeliosResult<Self> {
        let client = Client::builder()
            // `reqwest` 0.12 in this workspace ships with default-features
            // off + `rustls-tls` explicitly enabled, so TLS backs out of
            // the box. We only set the connect timeout here — the full
            // request timeout is deliberately unset because streaming
            // responses are long-lived (watchdog enforces idle bounds at
            // Phase 5).
            .connect_timeout(Duration::from_secs(5))
            .build()
            .map_err(|e| shape_error("anthropic", "client_build", e.to_string()))?;

        let spec = ModelSpec::Single {
            provider: Provider::Anthropic,
            name: config.model_id.clone(),
            version: None,
        };
        let pricing = pricing::lookup(&spec);
        let context_window = context_window_for(&config.model_id);

        Ok(Self {
            client,
            config,
            spec,
            pricing,
            context_window,
        })
    }

    fn build_request(&self, body: &serde_json::Value) -> RequestBuilder {
        let mut req = self
            .client
            .post(format!(
                "{}/v1/messages",
                self.config.base_url.trim_end_matches('/')
            ))
            .header("x-api-key", self.config.api_key.expose_secret())
            .header("anthropic-version", self.config.api_version)
            .header("content-type", "application/json")
            // `reqwest-eventsource` sets `accept: text/event-stream` for us
            // via `EventSource::new`, but we set it explicitly so the
            // request shape is deterministic in tests.
            .header("accept", "text/event-stream")
            .json(body);
        if !self.config.beta_headers.is_empty() {
            req = req.header("anthropic-beta", self.config.beta_headers.join(","));
        }
        req
    }
}

/// Map a model id to its advertised context window (tokens). All current
/// claude-4 family models ship 200k contexts; unknown models conservatively
/// fall back to 100k.
fn context_window_for(model_id: &str) -> u32 {
    match model_id {
        "claude-opus-4-7"
        | "claude-sonnet-4-6"
        | "claude-haiku-4-5-20251001"
        | "claude-haiku-4-5" => 200_000,
        _ => 100_000,
    }
}

impl std::fmt::Debug for AnthropicModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // `AnthropicConfig::Debug` already omits api_key (T-03-02-03).
        f.debug_struct("AnthropicModel")
            .field("config", &self.config)
            .field("spec", &self.spec)
            .finish_non_exhaustive()
    }
}

#[async_trait]
impl Model for AnthropicModel {
    async fn stream(
        &self,
        req: ModelRequest,
        cancel: CancellationToken,
    ) -> HeliosResult<BoxStream<'static, StreamEvent>> {
        let body = build_request_body(&req, &self.config.model_id, self.config.cache_control);
        let retry = self.config.retry_policy.clone();

        // D-04: retry INITIAL request on 429/5xx/timeout/connect; fail fast
        // on other 4xx. Once the first `Event::Open` arrives we commit to
        // the stream — no mid-stream retry.
        let source = connect_with_retry(self, &body, &retry, &cancel).await?;

        let stream = build_event_stream(source, cancel);
        Ok(Box::pin(stream))
    }

    fn context_window(&self) -> u32 {
        self.context_window
    }

    fn pricing(&self) -> Pricing {
        self.pricing.clone()
    }

    fn spec(&self) -> &ModelSpec {
        &self.spec
    }
}

/// Establish an SSE connection with D-04-compliant retry.
///
/// Returns an [`EventSource`] that has already received `Event::Open` OR
/// bubbles the terminal error.
async fn connect_with_retry(
    model: &AnthropicModel,
    body: &serde_json::Value,
    retry: &RetryPolicy,
    cancel: &CancellationToken,
) -> HeliosResult<EventSource> {
    use exponential_backoff::Backoff;

    // D-04 retry semantics:
    //
    // - `retry.max_attempts` is the TOTAL attempts including the first
    //   try (e.g. `2` == one retry).
    // - `exponential_backoff::Backoff::new(N, ..)` yields `Some(Some(d))`
    //   for intermediate delays and `Some(None)` on the FINAL retry
    //   (indicating "retry but without sleep"). A terminal `None` marks
    //   "no more retries."
    // - To bound retries to `max_attempts - 1`, we configure `Backoff::new`
    //   with that upper bound and treat BOTH `Some(Some(_))` and
    //   `Some(None)` as "retry permitted" — defaulting the sleep to
    //   `Duration::ZERO` when the iterator signals no-sleep.
    let max_attempts = retry.max_attempts.max(1);
    #[allow(clippy::cast_possible_truncation)]
    let backoff = Backoff::new(
        max_attempts.saturating_sub(1),
        retry.initial_interval,
        Some(retry.max_interval),
    );
    let mut delays = backoff.into_iter();

    /// Fetch the next retry delay, `None` if out of retries, `Some(dur)`
    /// if a retry is permitted (`Duration::ZERO` for the no-sleep slot).
    fn next_delay(iter: &mut exponential_backoff::IntoIter) -> Option<Duration> {
        match iter.next() {
            Some(Some(d)) => Some(d),
            Some(None) => Some(Duration::ZERO),
            None => None,
        }
    }

    loop {
        if cancel.is_cancelled() {
            return Err(shape_error("anthropic", "cancelled", "request cancelled"));
        }

        // Build a fresh RequestBuilder per attempt — EventSource::new
        // clones internally, but we reconstruct in case Anthropic needs a
        // fresh request id.
        let builder = model.build_request(body);
        let mut source = match builder.eventsource() {
            Ok(s) => s,
            Err(e) => {
                return Err(shape_error("anthropic", "source_init", e.to_string()));
            },
        };
        // D-04: DISABLE reqwest-eventsource's built-in retry — we
        // orchestrate retry at the AnthropicModel layer via RetryPolicy.
        // Letting the library also retry would double-retry silently.
        source.set_retry_policy(Box::new(reqwest_eventsource::retry::Never));

        // Drive the source until we see `Event::Open` (success) or the
        // first error (decide retry / fail-fast).
        match tokio::select! {
            biased;
            () = cancel.cancelled() => {
                return Err(shape_error("anthropic", "cancelled", "request cancelled"));
            }
            ev = source.next() => ev,
        } {
            Some(Ok(Event::Open)) => {
                return Ok(source);
            },
            Some(Ok(Event::Message(_))) => {
                // Unexpected — `EventSource` always yields `Open` before
                // messages. Treat as a protocol violation; return error.
                return Err(shape_error(
                    "anthropic",
                    "protocol",
                    "received Message before Open",
                ));
            },
            Some(Err(reqwest_eventsource::Error::InvalidStatusCode(status, resp))) => {
                let code = status.as_u16();
                let retryable = RETRY_CODES.contains(&code);
                let fail_fast = FAIL_FAST_CODES.contains(&code);
                if retryable && !fail_fast {
                    if let Some(delay) = next_delay(&mut delays) {
                        // Respect Retry-After for 429s when present.
                        let delay = if code == 429 {
                            retry_after_or(&resp, delay)
                        } else {
                            delay
                        };
                        tokio::select! {
                            biased;
                            () = cancel.cancelled() => {
                                return Err(shape_error("anthropic", "cancelled", "request cancelled"));
                            }
                            () = tokio::time::sleep(delay) => {}
                        }
                        continue;
                    }
                }
                // Out of retries, or non-retryable — return with code.
                let body_text = match resp.text().await {
                    Ok(t) => t,
                    Err(_) => String::new(),
                };
                return Err(shape_error("anthropic", &code.to_string(), body_text));
            },
            Some(Err(reqwest_eventsource::Error::Transport(e))) => {
                // D-04: retry only on timeout / connect; other transport
                // errors (e.g. body-decode mid-handshake) fail fast.
                if e.is_timeout() || e.is_connect() {
                    if let Some(delay) = next_delay(&mut delays) {
                        tokio::select! {
                            biased;
                            () = cancel.cancelled() => {
                                return Err(shape_error("anthropic", "cancelled", "request cancelled"));
                            }
                            () = tokio::time::sleep(delay) => {}
                        }
                        continue;
                    }
                }
                return Err(shape_error("anthropic", "network", e.to_string()));
            },
            Some(Err(e)) => {
                // InvalidContentType, StreamEnded, Utf8, Parser,
                // InvalidLastEventId — all terminal pre-stream errors.
                return Err(shape_error("anthropic", "source", e.to_string()));
            },
            None => {
                // Stream closed before Open — treat as transient.
                if let Some(delay) = next_delay(&mut delays) {
                    tokio::select! {
                        biased;
                        () = cancel.cancelled() => {
                            return Err(shape_error("anthropic", "cancelled", "request cancelled"));
                        }
                        () = tokio::time::sleep(delay) => {}
                    }
                    continue;
                }
                return Err(shape_error(
                    "anthropic",
                    "source",
                    "stream closed before Open",
                ));
            },
        }
    }
}

/// Parse the `Retry-After` header (seconds) from a 429 response; fall back to
/// the exponential-backoff delay when missing / malformed.
fn retry_after_or(resp: &reqwest::Response, default_delay: Duration) -> Duration {
    resp.headers()
        .get(reqwest::header::RETRY_AFTER)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<u64>().ok())
        .map_or(default_delay, Duration::from_secs)
}

/// Drive a post-`Open` [`EventSource`] through the translator, yielding
/// `StreamEvent`s. Cancellation is biased over polling (D-01).
fn build_event_stream(
    mut source: EventSource,
    cancel: CancellationToken,
) -> impl futures::Stream<Item = StreamEvent> + Send + 'static {
    async_stream::stream! {
        let mut translator = AnthropicTranslator::new();
        loop {
            let next = tokio::select! {
                biased;
                () = cancel.cancelled() => {
                    // D-01: drop the source; reqwest closes the connection.
                    break;
                }
                next = source.next() => next,
            };
            match next {
                None => break,
                Some(Ok(Event::Open)) => {
                    // Reconnect (shouldn't happen — we set Never policy) —
                    // treat as no-op continuation.
                    continue;
                }
                Some(Ok(Event::Message(msg))) => {
                    match translator.translate(&msg.event, &msg.data) {
                        Ok(events) => {
                            for ev in events {
                                yield ev;
                            }
                        }
                        Err(e) => {
                            yield StreamEvent::Error {
                                kind: "translate".to_owned(),
                                message: e.to_string(),
                            };
                            break;
                        }
                    }
                }
                Some(Err(reqwest_eventsource::Error::StreamEnded)) => break,
                Some(Err(e)) => {
                    yield StreamEvent::Error {
                        kind: "stream".to_owned(),
                        message: e.to_string(),
                    };
                    break;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{AnthropicConfig, AnthropicModel, CacheControlPolicy, context_window_for};
    use helios_core::traits::Model;
    use secrecy::SecretString;

    fn sample_config() -> AnthropicConfig {
        AnthropicConfig::new(
            SecretString::from("sk-ant-placeholder".to_owned()),
            "claude-opus-4-7",
        )
    }

    #[test]
    fn context_window_for_claude_4_family_is_200k() {
        assert_eq!(context_window_for("claude-opus-4-7"), 200_000);
        assert_eq!(context_window_for("claude-sonnet-4-6"), 200_000);
        assert_eq!(context_window_for("claude-haiku-4-5-20251001"), 200_000);
    }

    #[test]
    fn context_window_unknown_model_falls_back() {
        // Defensive: unknown models still report a non-zero window so
        // compaction heuristics don't divide by zero.
        assert!(context_window_for("future-model-v99") > 0);
    }

    #[test]
    fn anthropic_model_new_succeeds() {
        let model = AnthropicModel::new(sample_config());
        assert!(
            model.is_ok(),
            "new must succeed with a valid config: {:?}",
            model.err()
        );
    }

    #[test]
    fn anthropic_model_debug_omits_api_key() {
        let config = AnthropicConfig::new(
            SecretString::from("sk-ant-SECRET-KEY-9876543210".to_owned()),
            "claude-opus-4-7",
        );
        let model = AnthropicModel::new(config).expect("new");
        let s = format!("{model:?}");
        assert!(
            !s.contains("sk-ant-SECRET"),
            "Debug must not leak api_key: {s}"
        );
        assert!(
            !s.contains("9876543210"),
            "Debug must not leak key body: {s}"
        );
    }

    #[test]
    fn anthropic_model_spec_matches_model_id() {
        use helios_core::model::{ModelSpec, Provider};
        let cfg = AnthropicConfig::new(
            SecretString::from("sk-ant-test".to_owned()),
            "claude-haiku-4-5-20251001",
        );
        let model = AnthropicModel::new(cfg).expect("new");
        match model.spec() {
            ModelSpec::Single { provider, name, .. } => {
                assert_eq!(*provider, Provider::Anthropic);
                assert_eq!(name, "claude-haiku-4-5-20251001");
            },
            ModelSpec::TwoTier { .. } => panic!("expected Single spec, got TwoTier"),
        }
    }

    #[test]
    fn anthropic_model_cache_control_default_is_on_system_and_tools() {
        // Sanity: AnthropicConfig::new defaults to D-02's recommended
        // policy. The adapter consumes config.cache_control on every
        // stream() call.
        assert_eq!(
            sample_config().cache_control,
            CacheControlPolicy::OnSystemAndTools
        );
    }
}
