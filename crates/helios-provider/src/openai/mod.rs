//! `OpenAI` Chat Completions API streaming adapter.
//!
//! Per Phase 3 03-CONTEXT.md:
//! - **D-03** — `stream_options: { include_usage: true, include_obfuscation:
//!   false }` is MANDATORY on every streaming request. Without
//!   `include_usage`, `OpenAI` emits `usage: null` on the terminal chunk and
//!   Phase 7 cost tracking / Phase 9 TUI cost display silently zero out.
//! - **D-10** — `ToolUseStart` emitted on the FIRST `delta.tool_calls[i]`
//!   chunk (the chunk carrying both `id` and `function.name`); subsequent
//!   chunks at the same `index` emit `InputJsonDelta`; index advance
//!   emits `ContentBlockStop` + new `ContentBlockStart` + `ToolUseStart`.
//! - **D-11** — authoritative `TokenUsage` arrives ONCE on the terminal
//!   chunk (just before the `[DONE]` sentinel).
//! - **D-12** — `ToolSchema` is wrapped as `{type:"function", function:{name,
//!   description, parameters}}` (note `input_schema` → `parameters` rename).
//!
//! # Submodule layout
//!
//! - [`config`] — [`OpenAIConfig`] (Plan 03-01).
//! - [`sse_events`] — stateful `OpenAITranslator` (crate-private type,
//!   Plan 03-03 Task 1).
//! - [`tool_translate`] — [`tool_translate::translate_tools`] D-12 wrap
//!   (Plan 03-03 Task 1).
//! - [`request`] — [`request::build_request_body`] request-body builder
//!   with mandatory `stream_options` (Plan 03-03 Task 1).
//!
//! The `OpenAIModel` adapter + `impl Model` land in Plan 03-03 Task 2.

pub mod config;
pub mod request;
pub mod sse_events;
pub mod tool_translate;

pub use config::OpenAIConfig;

use async_trait::async_trait;
use futures::stream::BoxStream;
use helios_core::{
    error::{HeliosError, HeliosResult, ModelError},
    event::StreamEvent,
    model::{ModelRequest, ModelSpec, Pricing, Provider},
    traits::{CancellationToken, Model},
};
use reqwest::Client;
use secrecy::ExposeSecret;
use tokio::sync::mpsc;

use crate::error::shape_error;
use crate::openai::request::build_request_body;
use crate::openai::sse_events::OpenAITranslator;
use crate::pricing;

/// `OpenAI` Chat Completions API adapter.
///
/// Construct via [`OpenAIModel::new`] with an [`OpenAIConfig`]. Implements
/// [`helios_core::traits::Model`] — streams completions as
/// [`helios_core::event::StreamEvent`]s over an SSE connection.
///
/// # Thread safety
///
/// `OpenAIModel` is `Send + Sync + 'static`. The inner `reqwest::Client` is
/// cheaply cloneable and manages its own connection pool.
///
/// # Debug
///
/// Manual `Debug` impl omits the API key + organization captured inside
/// `config` (T-03-03-02 mitigation — same posture as [`OpenAIConfig`]'s
/// own `Debug` impl).
pub struct OpenAIModel {
    /// Adapter configuration (model id, key, organization, retry policy).
    config: OpenAIConfig,
    /// Reusable HTTP client (connection-pooled).
    client: Client,
    /// Identifying [`ModelSpec`].
    spec: ModelSpec,
    /// Pricing metadata for this model.
    pricing: Pricing,
    /// Context window (tokens) derived from `config.model_id`.
    context_window: u32,
}

impl OpenAIModel {
    /// Construct a new adapter.
    ///
    /// # Errors
    ///
    /// Returns `Err` if the [`reqwest::Client`] cannot be built (rustls
    /// init failure — extremely rare).
    pub fn new(config: OpenAIConfig) -> HeliosResult<Self> {
        let client = Client::builder().use_rustls_tls().build().map_err(|e| {
            HeliosError::Model(ModelError(format!(
                "provider=openai code=init message=reqwest client build failed: {e}"
            )))
        })?;

        let spec = ModelSpec::Single {
            provider: Provider::OpenAI,
            name: config.model_id.clone(),
            version: None,
        };

        let pricing = pricing::lookup(&spec);
        let context_window = context_window_for(&config.model_id);

        Ok(Self {
            config,
            client,
            spec,
            pricing,
            context_window,
        })
    }
}

/// Derive the context-window budget (in tokens) from the model id.
///
/// Values snapshotted 2026-04-22 from the `OpenAI` model-card pages. The
/// default (128 k) is conservative — Phase 5 compaction uses this as an
/// advisory cap only.
#[must_use]
fn context_window_for(model_id: &str) -> u32 {
    match model_id {
        "gpt-5" | "gpt-5-mini" => 400_000,
        "o3" | "o4-mini" => 200_000,
        _ => 128_000,
    }
}

/// Manual [`Debug`] impl — omits the `client` handle (not useful in
/// diagnostics) and the `pricing` card (redundant with `spec`). The API
/// key is omitted transitively via [`OpenAIConfig`]'s own `Debug` impl.
#[allow(clippy::missing_fields_in_debug)]
impl std::fmt::Debug for OpenAIModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenAIModel")
            .field("spec", &self.spec)
            .field("context_window", &self.context_window)
            .field("config", &self.config)
            .finish()
    }
}

#[async_trait]
impl Model for OpenAIModel {
    async fn stream(
        &self,
        req: ModelRequest,
        cancel: CancellationToken,
    ) -> HeliosResult<BoxStream<'static, StreamEvent>> {
        // Pre-build the request body once so the retry loop does not need
        // to re-translate the ModelRequest on each attempt.
        let body = build_request_body(&req, &self.config.model_id);

        // Issue the HTTP POST with retry on 429/5xx. Retry happens
        // BEFORE any bytes stream — per D-04 / Phase 5 ENG-04, no
        // mid-stream retry.
        let response = post_with_retry(&self.client, &self.config, &body, &cancel).await?;

        // Spawn a background task that drives the SSE parse + translator,
        // forwarding StreamEvents into an mpsc channel. The biased
        // `tokio::select!` below guarantees D-01 cancellation latency: a
        // cancelled token wins against stream poll.
        let (tx, rx) = mpsc::channel::<StreamEvent>(64);
        let drain_cancel = cancel.clone();
        tokio::spawn(drain_sse(response, tx, drain_cancel));

        let stream = async_stream::stream! {
            let mut rx = rx;
            loop {
                tokio::select! {
                    biased;
                    () = cancel.cancelled() => { break; }
                    maybe_ev = rx.recv() => {
                        match maybe_ev {
                            Some(ev) => yield ev,
                            None => break,
                        }
                    }
                }
            }
        };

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

/// POST the request body with D-04 retry semantics.
///
/// Retries on 429 / 502 / 503 / 504 / timeout / connect. Fails fast on
/// 400 / 401 / 403 / 404 / 413 and on any success (2xx) return. Each retry
/// respects the configured `RetryPolicy` jittered backoff and the
/// caller-supplied [`CancellationToken`].
async fn post_with_retry(
    client: &Client,
    config: &OpenAIConfig,
    body: &serde_json::Value,
    cancel: &CancellationToken,
) -> HeliosResult<reqwest::Response> {
    use exponential_backoff::Backoff;

    let policy = &config.retry_policy;
    let backoff = Backoff::new(
        policy.max_attempts,
        policy.initial_interval,
        policy.max_interval,
    );

    let url = format!("{}/v1/chat/completions", config.base_url);
    // `Backoff::iter()` yields `Option<Duration>` per attempt: `Some(d)`
    // means "sleep d then retry"; `None` means "retries exhausted".
    let mut iter = backoff.into_iter();
    // Holds the most-recent retryable error for the "retries exhausted"
    // terminal path. The initial `None` is overwritten before it would be
    // read (we only reach the iterator-exhausted branch after at least one
    // retryable failure populated `last_err`), but we initialize it for
    // Rust control-flow reasons.
    #[allow(unused_assignments)]
    let mut last_err: Option<HeliosError> = None;

    loop {
        if cancel.is_cancelled() {
            return Err(shape_error(
                "openai",
                "cancelled",
                "cancelled before request issued",
            ));
        }

        // Build a fresh request builder each attempt (reqwest::RequestBuilder
        // is not Clone once .body()/.json() is set with owned content).
        let mut req = client
            .post(&url)
            .header(
                reqwest::header::AUTHORIZATION,
                format!("Bearer {}", config.api_key.expose_secret()),
            )
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .header(reqwest::header::ACCEPT, "text/event-stream")
            .json(body);

        if let Some(org) = &config.organization {
            req = req.header("OpenAI-Organization", org.as_str());
        }

        // D-31 — fold `config.extra_headers` (default empty) onto every
        // outbound request. OpenRouter uses this to inject `HTTP-Referer`
        // + `X-Title` identification. Per-attempt injection keeps semantics
        // identical across the retry loop.
        for (name, value) in &config.extra_headers {
            req = req.header(name.clone(), value.clone());
        }

        let send_fut = req.send();
        let resp = tokio::select! {
            biased;
            () = cancel.cancelled() => {
                return Err(shape_error("openai", "cancelled", "cancelled mid-request"));
            }
            r = send_fut => r,
        };

        match resp {
            Ok(r) => {
                let status = r.status();
                if status.is_success() {
                    return Ok(r);
                }

                let code = status.as_u16();
                let retryable = matches!(code, 429 | 502 | 503 | 504);

                // Drain body for error context (best-effort).
                let body_text = r.text().await.unwrap_or_default();

                let err = shape_error(
                    "openai",
                    &code.to_string(),
                    format!("HTTP {code}: {body_text}"),
                );

                if !retryable {
                    return Err(err);
                }

                last_err = Some(err);
            },
            Err(e) => {
                let retryable = e.is_timeout() || e.is_connect();
                let err = shape_error(
                    "openai",
                    if retryable { "network" } else { "request" },
                    e.to_string(),
                );
                if !retryable {
                    return Err(err);
                }
                last_err = Some(err);
            },
        }

        // Compute next backoff; if the iterator is exhausted, return the last
        // error we saw. `Backoff` yields `Option<Duration>`: `Some(d)` means
        // "sleep d then retry"; `None` means "attempts exhausted".
        let Some(wait) = iter.next() else {
            return Err(last_err.unwrap_or_else(|| {
                shape_error("openai", "retry_exhausted", "no retry attempts remaining")
            }));
        };

        let Some(d) = wait else {
            return Err(last_err.unwrap_or_else(|| {
                shape_error("openai", "retry_exhausted", "no retry attempts remaining")
            }));
        };

        tokio::select! {
            biased;
            () = cancel.cancelled() => {
                return Err(shape_error("openai", "cancelled", "cancelled during backoff"));
            }
            () = tokio::time::sleep(d) => {}
        }
    }
}

/// Drive the SSE parse loop in a background task, forwarding translated
/// [`StreamEvent`]s into `tx`. On error, emits `StreamEvent::Error` and
/// terminates the channel. On `[DONE]` sentinel, cleanly closes the
/// channel (drops `tx`).
///
/// # SSE framing
///
/// `OpenAI`'s SSE is simple: each frame is `data: <json>\n\n` (or the
/// literal `data: [DONE]\n\n`). We parse the raw bytes stream directly
/// because `reqwest-eventsource` issues its OWN request (taking a
/// `RequestBuilder`, not a `Response`) — incompatible with our external
/// retry loop which has already consumed the builder. Hand-rolled SSE is
/// ~20 LOC and sufficient for `OpenAI`'s format (no multi-line `data:`
/// accumulation, no `event:` field, no `id:` field, no retry hints).
async fn drain_sse(
    response: reqwest::Response,
    tx: mpsc::Sender<StreamEvent>,
    cancel: CancellationToken,
) {
    use futures::StreamExt;

    let mut translator = OpenAITranslator::new();
    let mut bytes_stream = response.bytes_stream();
    let mut buffer = Vec::<u8>::with_capacity(8192);

    loop {
        let next = tokio::select! {
            biased;
            () = cancel.cancelled() => {
                return;
            }
            n = bytes_stream.next() => n,
        };

        let Some(item) = next else {
            // Stream ended — parse any remaining buffered frame.
            if !buffer.is_empty() {
                let _ = flush_frames(&mut buffer, &mut translator, &tx).await;
            }
            return;
        };

        match item {
            Ok(chunk) => {
                buffer.extend_from_slice(&chunk);
                match flush_frames(&mut buffer, &mut translator, &tx).await {
                    Ok(FlushOutcome::Continue) => {},
                    // `Done` = clean [DONE] terminator. `Err(())` = translator
                    // emitted an Error event OR receiver dropped — either way,
                    // shut down the drain task.
                    Ok(FlushOutcome::Done) | Err(()) => return,
                }
            },
            Err(err) => {
                let _ = tx
                    .send(StreamEvent::Error {
                        kind: "sse".to_owned(),
                        message: err.to_string(),
                    })
                    .await;
                return;
            },
        }
    }
}

/// Outcome of draining buffered SSE frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FlushOutcome {
    /// Keep reading more bytes from the stream.
    Continue,
    /// `[DONE]` sentinel was observed or the receiver dropped — terminate.
    Done,
}

/// Drain complete SSE frames out of `buffer` and forward translated
/// [`StreamEvent`]s into `tx`. Returns [`FlushOutcome::Done`] when the
/// `[DONE]` sentinel is observed (clean termination) or the receiver
/// dropped (caller cancelled).
async fn flush_frames(
    buffer: &mut Vec<u8>,
    translator: &mut OpenAITranslator,
    tx: &mpsc::Sender<StreamEvent>,
) -> Result<FlushOutcome, ()> {
    // SSE frames are separated by blank lines (\n\n or \r\n\r\n).
    loop {
        let Some(end) = find_frame_terminator(buffer) else {
            return Ok(FlushOutcome::Continue);
        };

        let frame_bytes = buffer[..end.0].to_vec();
        buffer.drain(..end.1);
        let frame = String::from_utf8_lossy(&frame_bytes);

        // Extract the `data:` payload. OpenAI's SSE never uses the
        // `event:` field so we ignore everything except `data:` lines.
        let mut data_parts: Vec<String> = Vec::new();
        for line in frame.lines() {
            if let Some(rest) = line.strip_prefix("data:") {
                let payload = rest.strip_prefix(' ').unwrap_or(rest);
                data_parts.push(payload.to_owned());
            }
        }

        if data_parts.is_empty() {
            continue;
        }
        let payload = data_parts.join("\n");

        if OpenAITranslator::is_done_sentinel(&payload) {
            return Ok(FlushOutcome::Done);
        }

        match translator.translate_chunk(&payload) {
            Ok(events) => {
                for ev in events {
                    if tx.send(ev).await.is_err() {
                        return Err(());
                    }
                }
            },
            Err(e) => {
                let _ = tx
                    .send(StreamEvent::Error {
                        kind: "translate".to_owned(),
                        message: format!("{e}"),
                    })
                    .await;
                return Err(());
            },
        }
    }
}

/// Find the end of the next SSE frame in `buffer`.
///
/// Returns `Some((content_end, consume_up_to))` — `content_end` is the
/// index BEFORE the blank-line terminator, `consume_up_to` is the index
/// AFTER the terminator (caller drains up to this).
fn find_frame_terminator(buffer: &[u8]) -> Option<(usize, usize)> {
    // Try `\n\n` first (LF-only, common in OpenAI's response).
    for i in 0..buffer.len().saturating_sub(1) {
        if buffer[i] == b'\n' && buffer[i + 1] == b'\n' {
            return Some((i, i + 2));
        }
        // Also handle `\r\n\r\n`.
        if i + 3 < buffer.len()
            && buffer[i] == b'\r'
            && buffer[i + 1] == b'\n'
            && buffer[i + 2] == b'\r'
            && buffer[i + 3] == b'\n'
        {
            return Some((i, i + 4));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{OpenAIConfig, OpenAIModel, context_window_for};
    use secrecy::SecretString;

    #[test]
    fn openai_config_reserved_surface_compiles() {
        // Smoke check — prove `OpenAIConfig` is re-exported at the
        // module root so `helios_provider::openai::OpenAIConfig`
        // resolves for Plans 03-03 / 03-04.
        let _c = OpenAIConfig::new(
            SecretString::from("sk-openai-placeholder".to_owned()),
            "gpt-5",
        );
    }

    #[test]
    fn context_window_for_gpt5_is_400k() {
        assert_eq!(context_window_for("gpt-5"), 400_000);
        assert_eq!(context_window_for("gpt-5-mini"), 400_000);
    }

    #[test]
    fn context_window_for_oseries_is_200k() {
        assert_eq!(context_window_for("o3"), 200_000);
        assert_eq!(context_window_for("o4-mini"), 200_000);
    }

    #[test]
    fn context_window_for_unknown_falls_back_to_128k() {
        assert_eq!(context_window_for("some-future-model"), 128_000);
    }

    #[test]
    fn openai_model_new_constructs_from_config() {
        let cfg = OpenAIConfig::new(SecretString::from("sk-test-key".to_owned()), "gpt-5");
        let m = OpenAIModel::new(cfg).expect("OpenAIModel::new must succeed");
        assert_eq!(m.context_window, 400_000);
    }

    #[test]
    fn openai_model_debug_does_not_leak_api_key() {
        let cfg = OpenAIConfig::new(
            SecretString::from("sk-supersecret-ABC123".to_owned()),
            "gpt-5",
        );
        let m = OpenAIModel::new(cfg).expect("model");
        let s = format!("{m:?}");
        assert!(
            !s.contains("sk-supersecret-ABC123"),
            "Debug leaked api_key: {s}"
        );
        assert!(!s.contains("api_key"), "Debug must omit api_key field: {s}");
    }
}
