//! T8 — Telegram long-poll worker.
//!
//! Implements the `getUpdates` long-poll loop, outbound `sendMessage` with
//! Markdown formatting, inline keyboard `Approve`/`Deny` buttons via
//! `answerCallbackQuery`, a global 1 msg/sec rate limiter, and a mini
//! circuit-breaker that opens after 3 consecutive 5xx errors within 30 s and
//! resets after 60 s.
//!
//! # Architecture
//!
//! ```text
//! run_worker(token, config, cancel) ──► poll_loop(...)
//!                                           │
//!                           ┌──────────────┘
//!                           ▼
//!                    getUpdates (long-poll 25 s)
//!                           │ Message
//!                    route_update(update, ...)
//!                           │
//!               allowed? ──► send_message("Task queued: <id>")
//!               denied?  ──► drop silently
//!               callback? ─► answer_callback_query(...)
//! ```
//!
//! # Rate limiting
//!
//! Telegram Bot API permits at most 1 message/sec to any chat globally
//! (30 msgs/sec total, but we self-limit to 1 msg/sec for safety).
//! `RateLimiter` sleeps the delta between `last_sent` and `now` before each
//! `sendMessage` call.
//!
//! # Circuit breaker
//!
//! Opens on 3 consecutive `TelegramError::Network` or HTTP 5xx within 30 s.
//! While open (60 s), all poll iterations are skipped with a log warning.
//! Resets automatically after the cooldown period.

use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio_util::sync::CancellationToken;
use tracing::{debug, info, warn};

use crate::config::TelegramSettings;
use crate::inbound_queue::{InboundQueue, is_allowed, make_task};
use crate::telegram::{TelegramError, TelegramResult};

// ---------------------------------------------------------------------------
// Telegram API types (inbound)
// ---------------------------------------------------------------------------

/// A single update from `getUpdates`.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct TgUpdate {
    /// Monotonically-increasing update ID (used as offset).
    pub update_id: i64,
    /// Optional text message.
    pub message: Option<TgMessage>,
    /// Optional inline keyboard callback.
    pub callback_query: Option<TgCallbackQuery>,
}

/// A Telegram text message.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct TgMessage {
    /// Chat the message was sent in.
    pub chat: TgChat,
    /// Sender.
    pub from: Option<TgUser>,
    /// Message text.
    pub text: Option<String>,
    /// Unique message ID within the chat.
    pub message_id: i64,
}

/// A Telegram chat (DM or group).
#[derive(Debug, Clone, serde::Deserialize)]
pub struct TgChat {
    /// Chat ID used for `sendMessage`.
    pub id: i64,
}

/// A Telegram user.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct TgUser {
    /// Unique user ID.
    pub id: i64,
    /// First name.
    pub first_name: String,
    /// Username (without @).
    pub username: Option<String>,
}

/// An inline keyboard callback query.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct TgCallbackQuery {
    /// Unique callback query ID (used by `answerCallbackQuery`).
    pub id: String,
    /// User who clicked.
    pub from: TgUser,
    /// Callback data payload.
    pub data: Option<String>,
    /// Message the button was attached to.
    pub message: Option<TgMessage>,
}

/// Outer Telegram API response envelope.
#[derive(Debug, serde::Deserialize)]
struct TgApiResponse<T> {
    ok: bool,
    result: Option<T>,
    description: Option<String>,
    /// Retry-After header value for 429 responses (returned in the body too).
    parameters: Option<TgResponseParameters>,
}

/// Extended parameters block (rate-limit retry-after, etc.).
#[derive(Debug, serde::Deserialize)]
struct TgResponseParameters {
    retry_after: Option<u64>,
}

// ---------------------------------------------------------------------------
// Rate limiter
// ---------------------------------------------------------------------------

/// Simple token-bucket-style 1 msg/sec global rate limiter.
///
/// Sleeps for the remaining duration since `last_sent` before each send.
#[derive(Debug, Default)]
pub struct RateLimiter {
    last_sent: Option<Instant>,
    min_gap: Duration,
}

impl RateLimiter {
    /// Create a new rate limiter with a minimum gap between sends.
    #[must_use]
    pub fn new(min_gap: Duration) -> Self {
        Self {
            last_sent: None,
            min_gap,
        }
    }

    /// Wait until we can send the next message.
    pub async fn acquire(&mut self) {
        if let Some(last) = self.last_sent {
            let elapsed = last.elapsed();
            if elapsed < self.min_gap {
                tokio::time::sleep(self.min_gap.saturating_sub(elapsed)).await;
            }
        }
        self.last_sent = Some(Instant::now());
    }
}

// ---------------------------------------------------------------------------
// Circuit breaker
// ---------------------------------------------------------------------------

/// State of the circuit breaker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CircuitState {
    /// Normal operation.
    Closed,
    /// Tripped — skip until this instant.
    Open {
        /// The instant after which the breaker resets to `Closed`.
        open_until: Instant,
    },
}

/// Mini circuit breaker: trips after `threshold` errors within `window`,
/// stays open for `cooldown`.
#[derive(Debug)]
pub struct CircuitBreaker {
    threshold: usize,
    window: Duration,
    cooldown: Duration,
    errors: Vec<Instant>,
    state: CircuitState,
}

impl CircuitBreaker {
    /// Create a new circuit breaker.
    #[must_use]
    pub fn new(threshold: usize, window: Duration, cooldown: Duration) -> Self {
        Self {
            threshold,
            window,
            cooldown,
            errors: Vec::new(),
            state: CircuitState::Closed,
        }
    }

    /// Returns `true` if the circuit is open (callers should skip).
    pub fn is_open(&mut self) -> bool {
        if let CircuitState::Open { open_until } = self.state {
            if Instant::now() >= open_until {
                self.state = CircuitState::Closed;
                self.errors.clear();
                info!("circuit breaker reset");
                return false;
            }
            return true;
        }
        false
    }

    /// Record a failure; trip the breaker if threshold exceeded.
    pub fn record_failure(&mut self) {
        let now = Instant::now();
        self.errors.retain(|&t| now.duration_since(t) < self.window);
        self.errors.push(now);
        if self.errors.len() >= self.threshold {
            let open_until = now + self.cooldown;
            warn!(
                "circuit breaker tripped ({} errors in {:?}), open until {:?}",
                self.errors.len(),
                self.window,
                open_until
            );
            self.state = CircuitState::Open { open_until };
        }
    }

    /// Record a success (clears the recent-error window).
    pub fn record_success(&mut self) {
        self.errors.clear();
    }
}

// ---------------------------------------------------------------------------
// Outbound helpers
// ---------------------------------------------------------------------------

/// Send a text message to a Telegram chat.
///
/// Uses `Markdown` parse mode. Respects the rate limiter.
///
/// # Errors
///
/// Returns [`TelegramError`] on network or API failure. On `429 Too Many
/// Requests`, sleeps for `retry_after` seconds and tries once more.
pub async fn send_message(
    chat_id: i64,
    text: &str,
    token: &str,
    client: &reqwest::Client,
    rate: &mut RateLimiter,
    base_url: &str,
) -> TelegramResult<()> {
    rate.acquire().await;

    let url = format!("{base_url}/bot{token}/sendMessage");
    let payload = serde_json::json!({
        "chat_id": chat_id,
        "text": text,
        "parse_mode": "Markdown",
    });

    let resp = client
        .post(&url)
        .json(&payload)
        .send()
        .await
        .map_err(|e| TelegramError::Network(e.to_string()))?;

    let status = resp.status();
    if status.as_u16() == 429 {
        // Parse retry_after from response body.
        let body: TgApiResponse<serde_json::Value> = resp
            .json()
            .await
            .map_err(|e| TelegramError::Network(format!("json decode: {e}")))?;
        let retry_after = body.parameters.and_then(|p| p.retry_after).unwrap_or(5);
        warn!("sendMessage 429: retry after {retry_after}s");
        tokio::time::sleep(Duration::from_secs(retry_after)).await;
        // One retry.
        rate.acquire().await;
        client
            .post(&url)
            .json(&payload)
            .send()
            .await
            .map_err(|e| TelegramError::Network(e.to_string()))?;
        return Ok(());
    }

    if !status.is_success() {
        return Err(TelegramError::Api(format!("sendMessage HTTP {status}")));
    }

    Ok(())
}

/// Answer a callback query (dismiss the loading spinner on the inline button).
///
/// # Errors
///
/// Returns [`TelegramError`] on network or API failure.
pub async fn answer_callback_query(
    callback_query_id: &str,
    text: Option<&str>,
    token: &str,
    client: &reqwest::Client,
    base_url: &str,
) -> TelegramResult<()> {
    let url = format!("{base_url}/bot{token}/answerCallbackQuery");
    let mut payload = serde_json::json!({ "callback_query_id": callback_query_id });
    if let Some(t) = text {
        payload["text"] = serde_json::Value::String(t.to_string());
    }

    let resp = client
        .post(&url)
        .json(&payload)
        .send()
        .await
        .map_err(|e| TelegramError::Network(e.to_string()))?;

    if !resp.status().is_success() {
        let status = resp.status();
        return Err(TelegramError::Api(format!(
            "answerCallbackQuery HTTP {status}"
        )));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Poll loop internals
// ---------------------------------------------------------------------------

/// Fetch a batch of updates from Telegram's `getUpdates` endpoint.
///
/// `offset` is the next `update_id` to fetch (exclusive lower bound). Returns
/// the raw list; callers advance `offset` to `max(update_id) + 1`.
///
/// # Errors
///
/// Returns [`TelegramError`] on network or API failure.
async fn get_updates(
    offset: i64,
    timeout_secs: u32,
    token: &str,
    client: &reqwest::Client,
    base_url: &str,
) -> TelegramResult<Vec<TgUpdate>> {
    let url = format!("{base_url}/bot{token}/getUpdates");
    let payload = serde_json::json!({
        "offset": offset,
        "timeout": timeout_secs,
        "allowed_updates": ["message", "callback_query"],
    });

    let resp = client
        .post(&url)
        .json(&payload)
        // Give 5 extra seconds beyond the Telegram long-poll timeout.
        .timeout(Duration::from_secs(u64::from(timeout_secs) + 5))
        .send()
        .await
        .map_err(|e| TelegramError::Network(e.to_string()))?;

    let status = resp.status();
    if status.as_u16() == 429 {
        let body: TgApiResponse<Vec<TgUpdate>> = resp
            .json()
            .await
            .map_err(|e| TelegramError::Network(format!("json: {e}")))?;
        let retry = body.parameters.and_then(|p| p.retry_after).unwrap_or(10);
        warn!("getUpdates 429: retry after {retry}s");
        tokio::time::sleep(Duration::from_secs(retry)).await;
        return Ok(Vec::new());
    }

    if !status.is_success() {
        return Err(TelegramError::Api(format!("getUpdates HTTP {status}")));
    }

    let body: TgApiResponse<Vec<TgUpdate>> = resp
        .json()
        .await
        .map_err(|e| TelegramError::Network(format!("json decode: {e}")))?;

    if !body.ok {
        return Err(TelegramError::Api(
            body.description
                .unwrap_or_else(|| "unknown error".to_string()),
        ));
    }

    Ok(body.result.unwrap_or_default())
}

// ---------------------------------------------------------------------------
// Update router
// ---------------------------------------------------------------------------

/// Route a single update: whitelist check, text dispatch, or callback ack.
///
/// Whitelisted text messages are enqueued into `queue`; the task ID from the
/// queue entry is used in the reply so it matches what the consumer will run.
async fn route_update(
    update: &TgUpdate,
    allowed_user_id: Option<i64>,
    token: &str,
    client: &reqwest::Client,
    rate: &mut RateLimiter,
    base_url: &str,
    queue: &InboundQueue,
) -> TelegramResult<()> {
    if let Some(cb) = &update.callback_query {
        // Always ACK callbacks regardless of whitelist — otherwise the button
        // spinner runs forever for any user.
        let sender_allowed = is_allowed(cb.from.id, allowed_user_id);

        let ack_text = if sender_allowed {
            Some("Acknowledged")
        } else {
            Some("Not authorised")
        };
        answer_callback_query(&cb.id, ack_text, token, client, base_url).await?;

        if sender_allowed {
            debug!("callback from {} data={:?}", cb.from.id, cb.data);
            if let Some(msg) = &cb.message {
                let reply = match cb.data.as_deref() {
                    Some("approve") => "✅ Approved",
                    Some("deny") => "❌ Denied",
                    other => {
                        debug!("unknown callback data: {other:?}");
                        return Ok(());
                    },
                };
                send_message(msg.chat.id, reply, token, client, rate, base_url).await?;
            }
        }
        return Ok(());
    }

    if let Some(msg) = &update.message {
        let sender_id = msg.from.as_ref().map(|u| u.id);

        // Whitelist check via inbound_queue::is_allowed.
        let sender_allowed = match sender_id {
            Some(id) => is_allowed(id, allowed_user_id),
            None => allowed_user_id.is_none(), // no sender info: only allow when no whitelist
        };

        if !sender_allowed {
            debug!("dropped message from non-whitelisted sender {sender_id:?}");
            return Ok(());
        }

        let text = msg.text.as_deref().unwrap_or("").trim();
        if text.is_empty() {
            return Ok(());
        }

        let sid = sender_id.unwrap_or(0);
        let task = make_task(text, msg.chat.id, sid);
        let task_id = task.task_id.clone();

        match queue.try_enqueue(task) {
            Ok(()) => {
                info!("queued task {task_id} from Telegram ({sid}): {text:.60}");
                let reply = format!("Task queued: `{task_id}`");
                send_message(msg.chat.id, &reply, token, client, rate, base_url).await?;
            },
            Err(e) => {
                warn!("queue full, dropping task from {sid}: {e}");
                send_message(
                    msg.chat.id,
                    "Queue full — try again in a moment.",
                    token,
                    client,
                    rate,
                    base_url,
                )
                .await?;
            },
        }
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// Public worker entry point
// ---------------------------------------------------------------------------

/// Run the Telegram polling worker until `cancel` is triggered.
///
/// This function is intended to be spawned as a Tokio task. It returns when
/// cancellation fires or when `token` is found to be invalid.
///
/// Whitelisted inbound text messages are enqueued into `queue` so the
/// `run_inbound_consumer` task can execute them as headless sessions.
///
/// # Parameters
///
/// - `token` — the Telegram Bot API token retrieved from the keychain.
/// - `config` — a snapshot of `TelegramSettings` from `DaemonConfig`.
/// - `cancel` — child `CancellationToken`; cancelled when daemon shuts down.
/// - `base_url` — override the Telegram API base URL (used in tests).
/// - `queue` — shared inbound task queue produced by the polling worker and
///   consumed by [`run_inbound_consumer`].
///
/// # Panics
///
/// Panics if the `reqwest` client cannot be built (invalid TLS configuration).
/// This is considered unrecoverable at startup.
pub async fn run_worker(
    token: String,
    config: TelegramSettings,
    cancel: CancellationToken,
    base_url: &str,
    queue: Arc<InboundQueue>,
) {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(
            u64::from(config.poll_timeout_secs) + 10,
        ))
        .build()
        .expect("reqwest client build should succeed");

    let mut rate = RateLimiter::new(Duration::from_millis(1_000));
    let mut cb = CircuitBreaker::new(3, Duration::from_secs(30), Duration::from_secs(60));
    let mut offset: i64 = 0;

    info!(
        "Telegram worker started (poll_timeout={}s)",
        config.poll_timeout_secs
    );

    loop {
        tokio::select! {
            biased;
            () = cancel.cancelled() => {
                info!("Telegram worker cancelled");
                return;
            }
            () = async {} => {}
        }

        if cb.is_open() {
            warn!("circuit breaker open — pausing 5s before retry");
            tokio::select! {
                biased;
                () = cancel.cancelled() => return,
                () = tokio::time::sleep(Duration::from_secs(5)) => {}
            }
            continue;
        }

        let updates =
            match get_updates(offset, config.poll_timeout_secs, &token, &client, base_url).await {
                Ok(u) => {
                    cb.record_success();
                    u
                },
                Err(TelegramError::Network(e)) => {
                    warn!("getUpdates network error: {e}");
                    cb.record_failure();
                    tokio::select! {
                        biased;
                        () = cancel.cancelled() => return,
                        () = tokio::time::sleep(Duration::from_secs(2)) => {}
                    }
                    continue;
                },
                Err(TelegramError::Api(e)) => {
                    warn!("getUpdates API error: {e}");
                    cb.record_failure();
                    tokio::select! {
                        biased;
                        () = cancel.cancelled() => return,
                        () = tokio::time::sleep(Duration::from_secs(5)) => {}
                    }
                    continue;
                },
                Err(e) => {
                    warn!("getUpdates unexpected error: {e}");
                    continue;
                },
            };

        for update in &updates {
            let result = route_update(
                update,
                config.allowed_user_id,
                &token,
                &client,
                &mut rate,
                base_url,
                &queue,
            )
            .await;

            if let Err(e) = result {
                warn!("route_update error: {e}");
            }

            // Advance offset to avoid re-processing this update.
            if update.update_id >= offset {
                offset = update.update_id + 1;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Inbound task consumer
// ---------------------------------------------------------------------------

/// Drain the `InboundQueue`, run each task as a headless session, and send a
/// Telegram reply with the outcome.
///
/// Intended to be spawned alongside `run_worker`. Exits when `cancel` fires
/// or all queue senders are dropped.
///
/// # Parameters
///
/// - `queue` — shared queue produced by `run_worker`.
/// - `token` — bot token for reply messages.
/// - `cancel` — child `CancellationToken`.
/// - `base_url` — Telegram API base URL override (tests).
pub async fn run_inbound_consumer(
    queue: Arc<InboundQueue>,
    token: String,
    cancel: CancellationToken,
    base_url: &str,
) {
    let client = reqwest::Client::new();
    let mut rate = RateLimiter::new(Duration::from_millis(1_000));

    info!("Inbound task consumer started");

    loop {
        let task = tokio::select! {
            biased;
            () = cancel.cancelled() => {
                info!("Inbound consumer cancelled");
                return;
            }
            t = queue.recv() => {
                if let Some(t) = t {
                    t
                } else {
                    info!("Inbound queue closed, consumer exiting");
                    return;
                }
            }
        };

        let task_id = task.task_id.clone();
        info!("running headless task {task_id}: {:.60}", task.prompt);

        // run_headless returns HeadlessOutcome directly (not Result).
        let outcome = helios_engine::run_headless(
            helios_engine::HeadlessConfig::new(task.prompt.clone(), task_id.clone()),
            cancel.child_token(),
        )
        .await;

        let reply = format!(
            "Task `{task_id}` {}\n{}",
            if outcome.success {
                "succeeded ✅"
            } else {
                "failed ❌"
            },
            outcome.summary.as_deref().unwrap_or("")
        );

        if let Err(e) = send_message(
            task.reply_chat_id,
            &reply,
            &token,
            &client,
            &mut rate,
            base_url,
        )
        .await
        {
            warn!("failed to send task result for {task_id}: {e}");
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::TelegramSettings;
    use tokio_util::sync::CancellationToken;
    use wiremock::matchers::{body_partial_json, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn default_settings() -> TelegramSettings {
        TelegramSettings {
            enabled: true,
            allowed_user_id: Some(111),
            poll_timeout_secs: 1,
        }
    }

    // ------------------------------------------------------------------ helpers

    /// Build a fake `getUpdates` response with a single text message.
    fn updates_response(update_id: i64, from_user_id: i64, text: &str) -> serde_json::Value {
        serde_json::json!({
            "ok": true,
            "result": [{
                "update_id": update_id,
                "message": {
                    "message_id": 1,
                    "from": { "id": from_user_id, "first_name": "Tester", "is_bot": false },
                    "chat": { "id": from_user_id, "type": "private" },
                    "text": text
                }
            }]
        })
    }

    /// Build a fake `getUpdates` response with a callback query.
    fn callback_response(
        update_id: i64,
        from_user_id: i64,
        callback_id: &str,
        data: &str,
    ) -> serde_json::Value {
        serde_json::json!({
            "ok": true,
            "result": [{
                "update_id": update_id,
                "callback_query": {
                    "id": callback_id,
                    "from": { "id": from_user_id, "first_name": "Tester", "is_bot": false },
                    "data": data,
                    "message": {
                        "message_id": 10,
                        "chat": { "id": from_user_id, "type": "private" },
                        "text": "pending"
                    }
                }
            }]
        })
    }

    /// Build an empty `getUpdates` response.
    fn empty_updates() -> serde_json::Value {
        serde_json::json!({ "ok": true, "result": [] })
    }

    // ------------------------------------------------------------------ tests

    /// Outbound `sendMessage` formats the JSON body correctly (chat_id, text,
    /// parse_mode=Markdown).
    #[tokio::test]
    async fn test_send_message_outbound_format() {
        let server = MockServer::start().await;

        Mock::given(method("POST"))
            .and(path("/botTOKEN/sendMessage"))
            .and(body_partial_json(serde_json::json!({
                "chat_id": 999i64,
                "parse_mode": "Markdown",
            })))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "ok": true,
                "result": { "message_id": 1 }
            })))
            .mount(&server)
            .await;

        let client = reqwest::Client::new();
        let mut rate = RateLimiter::new(Duration::from_millis(0));
        let result = send_message(
            999,
            "Hello *world*",
            "TOKEN",
            &client,
            &mut rate,
            &server.uri(),
        )
        .await;
        assert!(result.is_ok(), "sendMessage should succeed: {result:?}");
    }

    /// Whitelist enforcement: messages from non-whitelisted users are dropped
    /// silently (no `sendMessage` call to the server).
    #[tokio::test]
    async fn test_whitelist_drops_non_whitelisted() {
        let server = MockServer::start().await;

        // getUpdates returns a message from user 999 (not whitelisted).
        Mock::given(method("POST"))
            .and(path("/botTOKEN/getUpdates"))
            .respond_with(ResponseTemplate::new(200).set_body_json(updates_response(
                1,
                999,
                "run tests",
            )))
            .mount(&server)
            .await;

        // If sendMessage is called, the test should fail — mock returns 500
        // so the test would catch it.
        Mock::given(method("POST"))
            .and(path("/botTOKEN/sendMessage"))
            .respond_with(ResponseTemplate::new(500))
            .mount(&server)
            .await;

        let client = reqwest::Client::new();
        let mut rate = RateLimiter::new(Duration::from_millis(0));

        // Build update and route it with allowed_user_id=111.
        let updates = get_updates(0, 1, "TOKEN", &client, &server.uri())
            .await
            .unwrap();
        assert_eq!(updates.len(), 1);

        let queue = InboundQueue::new();
        let result = route_update(
            &updates[0],
            Some(111), // whitelist: only 111 allowed
            "TOKEN",
            &client,
            &mut rate,
            &server.uri(),
            &queue,
        )
        .await;
        assert!(result.is_ok(), "drop should not error: {result:?}");
        assert!(
            queue.is_empty(),
            "non-whitelisted sender must not be enqueued"
        );
    }

    /// Whitelisted messages trigger a `sendMessage` reply.
    #[tokio::test]
    async fn test_whitelisted_message_queues_and_replies() {
        let server = MockServer::start().await;

        Mock::given(method("POST"))
            .and(path("/botTOKEN/getUpdates"))
            .respond_with(ResponseTemplate::new(200).set_body_json(updates_response(
                2,
                111,
                "run nightly tests",
            )))
            .mount(&server)
            .await;

        Mock::given(method("POST"))
            .and(path("/botTOKEN/sendMessage"))
            .and(body_partial_json(serde_json::json!({ "chat_id": 111i64 })))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "ok": true,
                "result": { "message_id": 2 }
            })))
            .mount(&server)
            .await;

        let client = reqwest::Client::new();
        let mut rate = RateLimiter::new(Duration::from_millis(0));

        let updates = get_updates(0, 1, "TOKEN", &client, &server.uri())
            .await
            .unwrap();
        let queue = InboundQueue::new();
        let result = route_update(
            &updates[0],
            Some(111),
            "TOKEN",
            &client,
            &mut rate,
            &server.uri(),
            &queue,
        )
        .await;
        assert!(result.is_ok(), "reply should succeed: {result:?}");
        assert!(!queue.is_empty(), "whitelisted message must be enqueued");
    }

    /// Callback query from whitelisted user is ACKed and Approve/Deny handled.
    #[tokio::test]
    async fn test_approval_callback_routing() {
        let server = MockServer::start().await;

        Mock::given(method("POST"))
            .and(path("/botTOKEN/answerCallbackQuery"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "ok": true,
                "result": true
            })))
            .mount(&server)
            .await;

        Mock::given(method("POST"))
            .and(path("/botTOKEN/sendMessage"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "ok": true,
                "result": { "message_id": 3 }
            })))
            .mount(&server)
            .await;

        let client = reqwest::Client::new();
        let mut rate = RateLimiter::new(Duration::from_millis(0));

        // Simulate a callback from the whitelisted user.
        let fake_response = callback_response(3, 111, "cq_abc", "approve");
        let updates: Vec<TgUpdate> =
            serde_json::from_value(fake_response["result"].clone()).unwrap();
        assert_eq!(updates.len(), 1);

        let queue = InboundQueue::new();
        let result = route_update(
            &updates[0],
            Some(111),
            "TOKEN",
            &client,
            &mut rate,
            &server.uri(),
            &queue,
        )
        .await;
        assert!(
            result.is_ok(),
            "approve callback should succeed: {result:?}"
        );
    }

    /// 429 response from `sendMessage` triggers a backoff and retry.
    #[tokio::test]
    async fn test_send_message_429_retry() {
        let server = MockServer::start().await;

        // First call returns 429; second returns 200.
        Mock::given(method("POST"))
            .and(path("/botTOKEN/sendMessage"))
            .respond_with(ResponseTemplate::new(429).set_body_json(serde_json::json!({
                "ok": false,
                "description": "Too Many Requests: retry after 1",
                "parameters": { "retry_after": 0 }
            })))
            .up_to_n_times(1)
            .mount(&server)
            .await;

        Mock::given(method("POST"))
            .and(path("/botTOKEN/sendMessage"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "ok": true,
                "result": { "message_id": 5 }
            })))
            .mount(&server)
            .await;

        let client = reqwest::Client::new();
        let mut rate = RateLimiter::new(Duration::from_millis(0));
        let result = send_message(
            111,
            "retry test",
            "TOKEN",
            &client,
            &mut rate,
            &server.uri(),
        )
        .await;
        assert!(
            result.is_ok(),
            "second attempt after 429 should succeed: {result:?}"
        );
    }

    /// `run_worker` respects cancellation and exits promptly.
    #[tokio::test]
    async fn test_run_worker_cancels_cleanly() {
        let server = MockServer::start().await;

        // Return empty updates to keep the worker alive until cancelled.
        Mock::given(method("POST"))
            .and(path("/botTOKEN/getUpdates"))
            .respond_with(ResponseTemplate::new(200).set_body_json(empty_updates()))
            .mount(&server)
            .await;

        let cancel = CancellationToken::new();
        let cancel_clone = cancel.clone();
        let base = server.uri();

        let queue = InboundQueue::new();
        let handle = tokio::spawn(async move {
            run_worker(
                "TOKEN".to_string(),
                default_settings(),
                cancel_clone,
                &base,
                queue,
            )
            .await;
        });

        // Cancel immediately after spawning.
        cancel.cancel();
        let result = tokio::time::timeout(Duration::from_secs(5), handle).await;
        assert!(result.is_ok(), "worker should exit within 5s after cancel");
    }

    /// Circuit breaker opens after 3 consecutive network errors.
    #[test]
    fn test_circuit_breaker_trips_after_threshold() {
        let mut cb = CircuitBreaker::new(3, Duration::from_secs(30), Duration::from_secs(60));
        assert!(!cb.is_open());

        cb.record_failure();
        assert!(!cb.is_open());
        cb.record_failure();
        assert!(!cb.is_open());
        cb.record_failure();
        // After 3 failures within the window, should be open.
        assert!(cb.is_open());
    }

    /// Rate limiter: `acquire()` imposes the minimum gap between calls.
    #[tokio::test]
    async fn test_rate_limiter_gap_enforced() {
        let mut rate = RateLimiter::new(Duration::from_millis(50));
        let start = Instant::now();
        rate.acquire().await; // first call — no sleep
        rate.acquire().await; // second call — should sleep ~50 ms
        let elapsed = start.elapsed();
        // Allow ±30 ms tolerance.
        assert!(
            elapsed >= Duration::from_millis(40),
            "expected ≥40 ms gap, got {elapsed:?}"
        );
    }
}
