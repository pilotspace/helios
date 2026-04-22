//! Plan 03-02 — `AnthropicModel` integration tests against `wiremock`.
//!
//! All tests run OFFLINE — no live API calls. `wiremock::MockServer` replays
//! hand-authored SSE fixtures; the adapter's only view of the world is the
//! mock server's `base_url`.
//!
//! # Coverage (per PROV-02 + Plan 03-02 behaviors)
//!
//! - Happy-path text response (Behavior 1).
//! - D-10: `ToolUseStart` pair on `content_block_start{tool_use}` (Behavior 2).
//! - Thinking block passthrough (Behavior 3).
//! - `:ping` keepalive → [`StreamEvent::Ping`] (Behavior 4).
//! - HTTP 500 exhausts retry → `Err` (Behavior 5).
//! - Malformed SSE → `StreamEvent::Error` mid-stream + terminate (Behavior 6).
//! - Cancellation mid-stream terminates quickly (Behavior 7, D-01).
//! - Request body contains `cache_control` on terminal system + tool
//!   blocks (Behavior 8, D-02).
//! - Retry on 429 succeeds on attempt 2 (Behavior 9, D-04).
//! - Fail-fast on 400 (Behavior 10, D-04).
//! - `anthropic-version` header present (Behavior 11).
//! - `x-api-key` header present (Behavior 12, D-08).

#![allow(clippy::too_many_lines, clippy::doc_markdown)]

use std::time::{Duration, Instant};

use futures::StreamExt;
use helios_core::event::{ContentBlockStart, StreamEvent};
use helios_core::model::{
    ContentBlock, Message, ModelRequest, ModelSpec, Phase, Provider, Role, StopReason,
};
use helios_core::tool::ToolSchema;
use helios_core::traits::{CancellationToken, Model};
use helios_provider::{AnthropicConfig, AnthropicModel, CacheControlPolicy, RetryPolicy};
use secrecy::SecretString;
use serde_json::json;
use wiremock::matchers::{header, header_exists, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

// ---- Fixtures ---------------------------------------------------------------

const HAPPY_TEXT_SSE: &str = include_str!("fixtures/anthropic/happy_text.sse");
const TOOL_USE_SSE: &str = include_str!("fixtures/anthropic/tool_use.sse");
const THINKING_SSE: &str = include_str!("fixtures/anthropic/thinking.sse");
const PING_SSE: &str = include_str!("fixtures/anthropic/ping_keepalive.sse");
const MALFORMED_SSE: &str = include_str!("fixtures/anthropic/malformed.sse");

// ---- Builders ---------------------------------------------------------------

const TEST_API_KEY: &str = "sk-ant-test-0123456789";

fn test_config(base_url: &str) -> AnthropicConfig {
    AnthropicConfig {
        base_url: base_url.to_owned(),
        api_key: SecretString::from(TEST_API_KEY.to_owned()),
        api_version: "2023-06-01",
        beta_headers: vec![],
        cache_control: CacheControlPolicy::OnSystemAndTools,
        model_id: "claude-opus-4-7".to_owned(),
        retry_policy: RetryPolicy::default(),
    }
}

/// Fast-retry config so 429 / 5xx tests finish in < 1s. Without this the
/// default `initial_interval = 500ms` × jitter makes tests slow.
fn fast_retry_config(base_url: &str) -> AnthropicConfig {
    let mut c = test_config(base_url);
    c.retry_policy = RetryPolicy {
        max_attempts: 2,
        initial_interval: Duration::from_millis(10),
        max_interval: Duration::from_millis(50),
        multiplier: 2.0,
        randomization_factor: 0.0,
    };
    c
}

fn text_request() -> ModelRequest {
    ModelRequest {
        system: "helpful assistant".to_owned(),
        messages: vec![Message {
            role: Role::User,
            content: vec![ContentBlock::Text { text: "hi".into() }],
        }],
        tools: vec![],
        model_spec: ModelSpec::Single {
            provider: Provider::Anthropic,
            name: "claude-opus-4-7".into(),
            version: None,
        },
        phase: Phase::Act,
        max_tokens: None,
    }
}

fn request_with_tools() -> ModelRequest {
    let mut req = text_request();
    req.tools = vec![
        ToolSchema {
            name: "Bash".into(),
            description: "Run shell".into(),
            input_schema: json!({"type":"object","properties":{"cmd":{"type":"string"}},"required":["cmd"]}),
        },
        ToolSchema {
            name: "Read".into(),
            description: "Read file".into(),
            input_schema: json!({"type":"object","properties":{"path":{"type":"string"}}}),
        },
    ];
    req
}

async fn mock_sse_ok(body: &str) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(
            // `set_body_raw` lets us pin the Content-Type to
            // `text/event-stream` — `set_body_string` hardcodes text/plain
            // and reqwest-eventsource rejects non-`text/event-stream` bodies
            // as `InvalidContentType`.
            ResponseTemplate::new(200).set_body_raw(body.to_owned(), "text/event-stream"),
        )
        .mount(&server)
        .await;
    server
}

async fn collect_stream(
    model: &AnthropicModel,
    req: ModelRequest,
    cancel: CancellationToken,
) -> Vec<StreamEvent> {
    let mut stream = model.stream(req, cancel).await.expect("stream should open");
    let mut out = Vec::new();
    while let Some(ev) = stream.next().await {
        out.push(ev);
    }
    out
}

// ---- Tests ------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn test_anthropic_happy_path_text_response() {
    let server = mock_sse_ok(HAPPY_TEXT_SSE).await;
    let model = AnthropicModel::new(test_config(&server.uri())).expect("model");
    let events = collect_stream(&model, text_request(), CancellationToken::new()).await;

    // Expected ordered variants:
    //   MessageStart → ContentBlockStart{Text} → TextDelta → TextDelta
    //   → ContentBlockStop → MessageDelta{Some(usage)} → MessageStop.
    let variants: Vec<&str> = events.iter().map(stream_event_tag).collect();
    assert!(
        variants.contains(&"MessageStart"),
        "expected MessageStart: {variants:?}"
    );
    assert!(
        variants.contains(&"TextDelta"),
        "expected TextDelta: {variants:?}"
    );
    assert!(
        variants.contains(&"MessageStop"),
        "expected MessageStop: {variants:?}"
    );

    // D-11: final MessageDelta carries Some(usage) with merged in/out tokens.
    let delta = events
        .iter()
        .rev()
        .find_map(|e| match e {
            StreamEvent::MessageDelta { usage, stop_reason } => Some((*usage, *stop_reason)),
            _ => None,
        })
        .expect("MessageDelta must be present");
    let (usage, stop) = delta;
    let usage = usage.expect("MessageDelta.usage must be Some");
    assert_eq!(stop, Some(StopReason::EndTurn));
    assert_eq!(usage.prompt_tokens, 12, "prompt tokens from fixture");
    assert_eq!(usage.completion_tokens, 4, "completion tokens from fixture");
}

#[tokio::test(flavor = "multi_thread")]
async fn test_anthropic_tool_use_response_d10() {
    let server = mock_sse_ok(TOOL_USE_SSE).await;
    let model = AnthropicModel::new(test_config(&server.uri())).expect("model");
    let events = collect_stream(&model, request_with_tools(), CancellationToken::new()).await;

    // D-10: `content_block_start{tool_use}` must emit BOTH
    // `ContentBlockStart{ToolUse}` AND `ToolUseStart` in order.
    let tool_use_start_pos = events.iter().position(|e| {
        matches!(
            e,
            StreamEvent::ContentBlockStart {
                block: ContentBlockStart::ToolUse { .. },
                ..
            }
        )
    });
    let tus_pos = events
        .iter()
        .position(|e| matches!(e, StreamEvent::ToolUseStart { .. }));
    assert!(
        tool_use_start_pos.is_some(),
        "ContentBlockStart{{ToolUse}} missing: {events:?}"
    );
    assert!(tus_pos.is_some(), "ToolUseStart missing: {events:?}");
    assert!(
        tool_use_start_pos < tus_pos,
        "D-10 order: ContentBlockStart must precede ToolUseStart"
    );

    // Tool name is carried on both events.
    let name1 = events
        .iter()
        .find_map(|e| match e {
            StreamEvent::ContentBlockStart {
                block: ContentBlockStart::ToolUse { name, .. },
                ..
            } => Some(name.clone()),
            _ => None,
        })
        .expect("name on ContentBlockStart");
    let name2 = events
        .iter()
        .find_map(|e| match e {
            StreamEvent::ToolUseStart { name, .. } => Some(name.clone()),
            _ => None,
        })
        .expect("name on ToolUseStart");
    assert_eq!(name1, "Bash");
    assert_eq!(name2, "Bash");

    // InputJsonDelta fragments were emitted.
    assert!(
        events
            .iter()
            .any(|e| matches!(e, StreamEvent::InputJsonDelta { .. })),
        "InputJsonDelta missing: {events:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn test_anthropic_thinking_blocks() {
    let server = mock_sse_ok(THINKING_SSE).await;
    let model = AnthropicModel::new(test_config(&server.uri())).expect("model");
    let events = collect_stream(&model, text_request(), CancellationToken::new()).await;

    assert!(
        events.iter().any(|e| matches!(
            e,
            StreamEvent::ContentBlockStart {
                block: ContentBlockStart::Thinking,
                ..
            }
        )),
        "Thinking ContentBlockStart missing: {events:?}"
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e, StreamEvent::ThinkingDelta { .. })),
        "ThinkingDelta missing: {events:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn test_anthropic_ping_keepalive_passes_through() {
    // CONTEXT.md §Specifics bullet 2 — `:ping` events must pass through
    // as [`StreamEvent::Ping`] with zero filtering / coalescing.
    let server = mock_sse_ok(PING_SSE).await;
    let model = AnthropicModel::new(test_config(&server.uri())).expect("model");
    let events = collect_stream(&model, text_request(), CancellationToken::new()).await;

    let pings = events
        .iter()
        .filter(|e| matches!(e, StreamEvent::Ping))
        .count();
    assert!(
        pings >= 2,
        "expected ≥2 Ping events from the fixture (got {pings}): {events:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn test_anthropic_network_error_surfaces_model_error() {
    // HTTP 500 is retryable (D-04 does NOT list 500 as retryable — only
    // 502/503/504 — so 500 fails fast). Expect the stream open to
    // surface an Err immediately or a terminal StreamEvent::Error.
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(ResponseTemplate::new(500).set_body_string("internal oops"))
        .mount(&server)
        .await;
    let model = AnthropicModel::new(fast_retry_config(&server.uri())).expect("model");
    let res = model.stream(text_request(), CancellationToken::new()).await;
    match res {
        Err(helios_core::error::HeliosError::Model(e)) => {
            assert!(e.0.contains("provider=anthropic"), "{}", e.0);
            assert!(
                e.0.contains("500") || e.0.contains("internal oops"),
                "500 signal missing: {}",
                e.0
            );
        },
        Err(other) => panic!("expected HeliosError::Model, got {other:?}"),
        Ok(_) => panic!("500 without body must fail at stream() open time"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn test_anthropic_malformed_sse_surfaces_error_event() {
    // Behavior 6: HTTP 200 + malformed payload → stream yields a terminal
    // `StreamEvent::Error` and then ends. `stream()` itself succeeds.
    let server = mock_sse_ok(MALFORMED_SSE).await;
    let model = AnthropicModel::new(test_config(&server.uri())).expect("model");
    let events = collect_stream(&model, text_request(), CancellationToken::new()).await;

    assert!(
        events
            .iter()
            .any(|e| matches!(e, StreamEvent::Error { .. })),
        "malformed SSE must surface StreamEvent::Error: {events:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn test_anthropic_cancellation_mid_stream_drops_connection_d01() {
    // D-01: biased `tokio::select!` on CancellationToken must terminate
    // the stream quickly (not wait for the next upstream event).
    //
    // Strategy: mock responds with a 2-second delay; cancel 100ms in;
    // assert total elapsed time < 1 second (well under the 2s delay).
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_raw(HAPPY_TEXT_SSE, "text/event-stream")
                .set_delay(Duration::from_secs(2)),
        )
        .mount(&server)
        .await;

    let model = AnthropicModel::new(test_config(&server.uri())).expect("model");
    let cancel = CancellationToken::new();
    let cancel_clone = cancel.clone();

    // Spawn a task that cancels after 100ms.
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(100)).await;
        cancel_clone.cancel();
    });

    let start = Instant::now();
    let res = model.stream(text_request(), cancel).await;
    // Either: stream() errors with `cancelled`, or it returned a stream
    // that yields no events and terminates. Both are compliant with D-01.
    match res {
        Err(_) => {
            let elapsed = start.elapsed();
            assert!(
                elapsed < Duration::from_millis(800),
                "cancel should terminate within 800ms, took {elapsed:?}"
            );
        },
        Ok(mut stream) => {
            let _ = stream.next().await; // stream drops after cancel
            let elapsed = start.elapsed();
            assert!(
                elapsed < Duration::from_millis(800),
                "cancel should terminate within 800ms, took {elapsed:?}"
            );
        },
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn test_anthropic_cache_control_header_emitted_d02() {
    // D-02: cache_control markers on terminal system + terminal tool
    // block when policy is OnSystemAndTools. Verified by capturing the
    // request body via `MockServer::received_requests()` — matching with
    // a custom predicate on the builder is simpler in wiremock 0.6.
    let server = mock_sse_ok(HAPPY_TEXT_SSE).await;
    let model = AnthropicModel::new(test_config(&server.uri())).expect("model");
    let _ = collect_stream(&model, request_with_tools(), CancellationToken::new()).await;

    // Secondary assertion — parse the request body out of wiremock and
    // manually check `system[last].cache_control` + `tools[last].cache_control`.
    let received = server.received_requests().await.expect("recorded");
    assert_eq!(received.len(), 1);
    let body: serde_json::Value =
        serde_json::from_slice(&received[0].body).expect("request body is JSON");
    let sys = body["system"].as_array().expect("system array");
    assert!(
        sys.last().and_then(|b| b.get("cache_control")).is_some(),
        "terminal system block must carry cache_control: {}",
        body
    );
    let tools = body["tools"].as_array().expect("tools array");
    assert!(
        tools.last().and_then(|t| t.get("cache_control")).is_some(),
        "terminal tool block must carry cache_control: {}",
        body
    );
    // Non-terminal tool does NOT carry the marker.
    assert!(
        tools[0].get("cache_control").is_none(),
        "non-terminal tool block must not carry cache_control"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn test_anthropic_retry_on_429_d04() {
    // D-04: 429 with `Retry-After: 0` → retry → 2nd attempt succeeds.
    let server = MockServer::start().await;
    // First response: 429.
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(
            ResponseTemplate::new(429)
                .insert_header("retry-after", "0")
                .set_body_string("rate limited"),
        )
        .up_to_n_times(1)
        .mount(&server)
        .await;
    // Second response: 200.
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(HAPPY_TEXT_SSE, "text/event-stream"))
        .mount(&server)
        .await;

    let model = AnthropicModel::new(fast_retry_config(&server.uri())).expect("model");
    let events = collect_stream(&model, text_request(), CancellationToken::new()).await;
    assert!(
        events.iter().any(|e| matches!(e, StreamEvent::MessageStop)),
        "retry must recover and reach MessageStop: {events:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn test_anthropic_no_retry_on_400_d04_fail_fast() {
    // D-04: 400 is fail-fast (never retried).
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(ResponseTemplate::new(400).set_body_string("malformed request"))
        .expect(1) // EXACTLY one call — no retry.
        .mount(&server)
        .await;

    let model = AnthropicModel::new(fast_retry_config(&server.uri())).expect("model");
    let res = model.stream(text_request(), CancellationToken::new()).await;
    match res {
        Err(helios_core::error::HeliosError::Model(e)) => {
            assert!(e.0.contains("400"), "error must reference 400: {}", e.0);
        },
        Err(other) => panic!("expected HeliosError::Model, got {other:?}"),
        Ok(_) => panic!("400 must fail fast; stream() should return Err"),
    }
    // Drop mock server to force verification — wiremock's `expect(1)` panics
    // on drop if call count != 1.
}

#[tokio::test(flavor = "multi_thread")]
async fn test_anthropic_api_version_header_sent() {
    // Behavior 11 — the `anthropic-version` header is required by the API;
    // mock matcher `header(...)` fails the match if it's missing.
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .and(header("anthropic-version", "2023-06-01"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(HAPPY_TEXT_SSE, "text/event-stream"))
        .mount(&server)
        .await;
    let model = AnthropicModel::new(test_config(&server.uri())).expect("model");
    let events = collect_stream(&model, text_request(), CancellationToken::new()).await;
    // If the header is missing, wiremock returns 404 and the stream is
    // empty (no MessageStop). Presence of MessageStop == header matched.
    assert!(
        events.iter().any(|e| matches!(e, StreamEvent::MessageStop)),
        "anthropic-version header missing or mismatched; events: {events:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn test_anthropic_x_api_key_header_sent_d08() {
    // D-08: x-api-key header carries the SecretString-exposed key. If
    // missing OR wrong value, wiremock mismatches → empty stream.
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .and(header_exists("x-api-key"))
        .and(header("x-api-key", TEST_API_KEY))
        .respond_with(ResponseTemplate::new(200).set_body_raw(HAPPY_TEXT_SSE, "text/event-stream"))
        .mount(&server)
        .await;
    let model = AnthropicModel::new(test_config(&server.uri())).expect("model");
    let events = collect_stream(&model, text_request(), CancellationToken::new()).await;
    assert!(
        events.iter().any(|e| matches!(e, StreamEvent::MessageStop)),
        "x-api-key header missing or mismatched; events: {events:?}"
    );
}

// ---- Helpers ----------------------------------------------------------------

fn stream_event_tag(ev: &StreamEvent) -> &'static str {
    match ev {
        StreamEvent::MessageStart { .. } => "MessageStart",
        StreamEvent::ContentBlockStart { .. } => "ContentBlockStart",
        StreamEvent::TextDelta { .. } => "TextDelta",
        StreamEvent::ToolUseStart { .. } => "ToolUseStart",
        StreamEvent::InputJsonDelta { .. } => "InputJsonDelta",
        StreamEvent::ThinkingDelta { .. } => "ThinkingDelta",
        StreamEvent::ReasoningDelta { .. } => "ReasoningDelta",
        StreamEvent::ContentBlockStop { .. } => "ContentBlockStop",
        StreamEvent::MessageDelta { .. } => "MessageDelta",
        StreamEvent::MessageStop => "MessageStop",
        StreamEvent::Ping => "Ping",
        StreamEvent::Error { .. } => "Error",
    }
}
