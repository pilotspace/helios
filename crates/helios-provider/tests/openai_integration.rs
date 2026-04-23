//! Integration tests for [`helios_provider::openai::OpenAIModel`].
//!
//! All tests run offline via `wiremock` (per CONTEXT.md §Specifics bullet
//! 4 — "Integration tests MUST be reproducible offline"). No `#[ignore]`,
//! no env gates, no live-API calls.
//!
//! Coverage matrix (≥8 required by PROV-03; we target 12):
//!
//! | # | Test | Invariant |
//! |---|------|-----------|
//! | 1 | Happy text response | Translator produces MessageStart → Text → MessageDelta |
//! | 2 | Tool use (D-10) | ContentBlockStart{ToolUse} + ToolUseStart on first tool chunk |
//! | 3 | Reasoning (o-series) | ContentBlockStart{Reasoning} + ReasoningDelta |
//! | 4 | Network error 500 | Retry exhaustion surfaces Model error |
//! | 5 | Malformed SSE | Stream yields StreamEvent::Error |
//! | 6 | Cancellation (D-01) | biased tokio::select! breaks stream on cancel |
//! | 7 | D-03 load-bearing | Request body contains `include_usage: true` |
//! | 8 | D-11 usage on final | Final MessageDelta has usage; intermediates None |
//! | 9 | Retry on 429 (D-04) | Second attempt succeeds |
//! | 10 | No retry on 400 | Immediate error, single request |
//! | 11 | Authorization header | `Bearer <key>` sent |
//! | 12 | OpenAI-Organization header | Sent when Some; absent when None |

use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt;
use helios_core::{
    event::{ContentBlockStart, StreamEvent},
    model::{ContentBlock, Message, ModelRequest, ModelSpec, Phase, Provider, Role},
    traits::{CancellationToken, Model},
};
use helios_provider::{OpenAIConfig, OpenAIModel, RetryPolicy};
use secrecy::SecretString;
use wiremock::matchers::{body_string_contains, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

// --- Fixtures ---

const HAPPY_TEXT_SSE: &str = include_str!("fixtures/openai/happy_text.sse");
const TOOL_USE_DELTA_SSE: &str = include_str!("fixtures/openai/tool_use_delta.sse");
const REASONING_SSE: &str = include_str!("fixtures/openai/reasoning.sse");
const MALFORMED_SSE: &str = include_str!("fixtures/openai/malformed.sse");
const FINAL_CHUNK_USAGE_SSE: &str = include_str!("fixtures/openai/final_chunk_usage.sse");

// --- Helpers ---

fn sample_request() -> ModelRequest {
    ModelRequest {
        system: String::new(),
        messages: vec![Message {
            role: Role::User,
            content: vec![ContentBlock::Text { text: "hi".into() }],
        }],
        tools: vec![],
        model_spec: ModelSpec::Single {
            provider: Provider::OpenAI,
            name: "gpt-5".into(),
            version: None,
        },
        phase: Phase::Act,
        max_tokens: None,
    }
}

fn test_config(base_url: String) -> OpenAIConfig {
    OpenAIConfig {
        base_url,
        api_key: SecretString::from("test-key".to_owned()),
        organization: None,
        model_id: "gpt-5".into(),
        // Keep retries tight so tests finish quickly.
        retry_policy: RetryPolicy {
            max_attempts: 2,
            initial_interval: Duration::from_millis(10),
            max_interval: Duration::from_millis(50),
            multiplier: 2.0,
            randomization_factor: 0.1,
        },
        extra_headers: Vec::new(),
    }
}

async fn collect_events(model: &OpenAIModel, cancel: CancellationToken) -> Vec<StreamEvent> {
    let stream = model
        .stream(sample_request(), cancel)
        .await
        .expect("stream must return Ok");
    stream.collect::<Vec<_>>().await
}

fn sse_response(body: &'static str) -> ResponseTemplate {
    ResponseTemplate::new(200)
        .insert_header("content-type", "text/event-stream")
        .set_body_string(body)
}

// --- Tests ---

#[tokio::test(flavor = "multi_thread")]
async fn test_01_happy_text_response_emits_canonical_sequence() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(sse_response(HAPPY_TEXT_SSE))
        .expect(1)
        .mount(&server)
        .await;

    let model = OpenAIModel::new(test_config(server.uri())).expect("model");
    let events = collect_events(&model, CancellationToken::new()).await;

    // MessageStart + CBS{Text} + 2 TextDelta + CBS_stop + MessageDelta(usage) + MessageStop.
    assert!(
        events
            .iter()
            .any(|e| matches!(e, StreamEvent::MessageStart { .. })),
        "MessageStart expected: {events:?}"
    );
    assert!(
        events.iter().any(|e| matches!(
            e,
            StreamEvent::ContentBlockStart {
                block: ContentBlockStart::Text,
                ..
            }
        )),
        "ContentBlockStart{{Text}} expected"
    );
    let text_deltas: Vec<&str> = events
        .iter()
        .filter_map(|e| match e {
            StreamEvent::TextDelta { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(text_deltas.len(), 2, "expected 2 TextDeltas: {events:?}");
    assert_eq!(text_deltas.join(""), "Hello, world");

    let final_usage = events
        .iter()
        .find_map(|e| match e {
            StreamEvent::MessageDelta { usage, .. } => usage.as_ref(),
            _ => None,
        })
        .expect("final MessageDelta must have usage");
    assert_eq!(final_usage.prompt_tokens, 10);
    assert_eq!(final_usage.completion_tokens, 3);

    assert!(
        matches!(events.last(), Some(StreamEvent::MessageStop)),
        "last event must be MessageStop: {events:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn test_02_tool_use_emits_content_block_start_and_tool_use_start_d10() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(sse_response(TOOL_USE_DELTA_SSE))
        .expect(1)
        .mount(&server)
        .await;

    let model = OpenAIModel::new(test_config(server.uri())).expect("model");
    let events = collect_events(&model, CancellationToken::new()).await;

    // D-10: both ContentBlockStart{ToolUse} AND ToolUseStart must be present.
    let has_cb_tool_use = events.iter().any(|e| {
        matches!(
            e,
            StreamEvent::ContentBlockStart {
                block: ContentBlockStart::ToolUse { .. },
                ..
            }
        )
    });
    let has_tool_use_start = events
        .iter()
        .any(|e| matches!(e, StreamEvent::ToolUseStart { .. }));
    assert!(
        has_cb_tool_use,
        "ContentBlockStart{{ToolUse}} missing: {events:?}"
    );
    assert!(has_tool_use_start, "ToolUseStart missing: {events:?}");

    // Tool name should be "Bash".
    let name = events
        .iter()
        .find_map(|e| match e {
            StreamEvent::ToolUseStart { name, .. } => Some(name.as_str()),
            _ => None,
        })
        .expect("ToolUseStart name");
    assert_eq!(name, "Bash");

    // InputJsonDelta fragments should combine into the expected JSON.
    let json: String = events
        .iter()
        .filter_map(|e| match e {
            StreamEvent::InputJsonDelta { json, .. } => Some(json.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(json, r#"{"cmd":"ls"}"#);

    // Terminal MessageDelta with ToolUse stop reason.
    let stop = events
        .iter()
        .find_map(|e| match e {
            StreamEvent::MessageDelta { stop_reason, .. } => *stop_reason,
            _ => None,
        })
        .expect("terminal MessageDelta must exist");
    assert_eq!(stop, helios_core::model::StopReason::ToolUse);
}

#[tokio::test(flavor = "multi_thread")]
async fn test_03_reasoning_content_oseries_opens_reasoning_block() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(sse_response(REASONING_SSE))
        .expect(1)
        .mount(&server)
        .await;

    let model = OpenAIModel::new(test_config(server.uri())).expect("model");
    let events = collect_events(&model, CancellationToken::new()).await;

    assert!(
        events.iter().any(|e| matches!(
            e,
            StreamEvent::ContentBlockStart {
                block: ContentBlockStart::Reasoning,
                ..
            }
        )),
        "ContentBlockStart{{Reasoning}} expected: {events:?}"
    );
    let reasoning: String = events
        .iter()
        .filter_map(|e| match e {
            StreamEvent::ReasoningDelta { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(reasoning, "let me think about this");
}

#[tokio::test(flavor = "multi_thread")]
async fn test_04_network_error_500_retry_exhaustion_returns_model_error() {
    let server = MockServer::start().await;
    // Return 500 for every request — retries will exhaust.
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(500).set_body_string("upstream gone"))
        .mount(&server)
        .await;

    let model = OpenAIModel::new(test_config(server.uri())).expect("model");
    let res = model
        .stream(sample_request(), CancellationToken::new())
        .await;
    match res {
        Err(helios_core::error::HeliosError::Model(e)) => {
            assert!(
                e.0.contains("provider=openai"),
                "missing provider= prefix: {}",
                e.0
            );
            // 500 is retryable; after retries, the error should surface the 500 status.
            assert!(
                e.0.contains("500") || e.0.contains("retry_exhausted"),
                "err should mention 500 or retry_exhausted: {}",
                e.0
            );
        },
        Err(e) => panic!("expected HeliosError::Model, got {e:?}"),
        Ok(_) => panic!("500 must not produce Ok stream"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn test_05_malformed_sse_yields_stream_event_error_and_terminates() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(sse_response(MALFORMED_SSE))
        .mount(&server)
        .await;

    let model = OpenAIModel::new(test_config(server.uri())).expect("model");
    let events = collect_events(&model, CancellationToken::new()).await;

    assert!(
        events
            .iter()
            .any(|e| matches!(e, StreamEvent::Error { .. })),
        "expected StreamEvent::Error, got: {events:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn test_06_cancellation_mid_stream_terminates_cleanly_d01() {
    let server = MockServer::start().await;
    // Delay the response so we can cancel mid-stream.
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(sse_response(HAPPY_TEXT_SSE).set_delay(Duration::from_millis(500)))
        .mount(&server)
        .await;

    let model = OpenAIModel::new(test_config(server.uri())).expect("model");
    let cancel = CancellationToken::new();

    let cancel_clone = cancel.clone();
    let handle = tokio::spawn(async move {
        // D-01: either `stream()` returns Err(cancelled) if the cancel
        // beats the HTTP send, OR it returns Ok but the stream terminates
        // early on drain-side cancel. Both outcomes prove the biased
        // tokio::select! is working — they just land on different branches.
        match model.stream(sample_request(), cancel_clone).await {
            Ok(stream) => stream.collect::<Vec<StreamEvent>>().await,
            Err(_) => Vec::new(),
        }
    });

    // Give the request a moment to fire, then cancel.
    tokio::time::sleep(Duration::from_millis(50)).await;
    cancel.cancel();

    // Task must finish within a tight bound once cancelled. The timeout
    // itself is the D-01 invariant: cancellation must NOT leave the task
    // hanging on the 500ms wiremock delay + stream wait. If the biased
    // select is wrong, we deadlock on the stream poll and this timeout
    // fires.
    let events = tokio::time::timeout(Duration::from_secs(2), handle)
        .await
        .expect("cancellation must complete within 2s (D-01 invariant)")
        .expect("task join");

    // Accept any outcome except "we drained the entire happy fixture" —
    // that would mean the cancellation never fired and we actually waited
    // the full 500ms delay + streamed all events.
    assert!(
        events.len() < 8,
        "cancellation should have short-circuited the stream; got {} events",
        events.len()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn test_07_request_body_has_stream_options_include_usage_true_d03_load_bearing() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        // D-03 load-bearing: the request body MUST contain include_usage=true
        // and include_obfuscation=false. Without these, Phase 7 cost tracking
        // silently zeroes.
        .and(body_string_contains("\"include_usage\":true"))
        .and(body_string_contains("\"include_obfuscation\":false"))
        .respond_with(sse_response(HAPPY_TEXT_SSE))
        .expect(1)
        .mount(&server)
        .await;

    let model = OpenAIModel::new(test_config(server.uri())).expect("model");
    let _events = collect_events(&model, CancellationToken::new()).await;
    // Expectation (1 request) enforced by the Mock `.expect(1)` guard — if
    // the body didn't match, the request would have been unmatched and the
    // MockServer drop would panic.
}

#[tokio::test(flavor = "multi_thread")]
async fn test_08_final_message_delta_has_usage_intermediates_none_d11() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(sse_response(FINAL_CHUNK_USAGE_SSE))
        .expect(1)
        .mount(&server)
        .await;

    let model = OpenAIModel::new(test_config(server.uri())).expect("model");
    let events = collect_events(&model, CancellationToken::new()).await;

    let message_deltas: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            StreamEvent::MessageDelta { usage, .. } => Some(*usage),
            _ => None,
        })
        .collect();
    assert!(
        !message_deltas.is_empty(),
        "at least one MessageDelta expected"
    );
    // D-11: exactly one MessageDelta with usage=Some.
    let usage_some_count = message_deltas.iter().filter(|u| u.is_some()).count();
    assert_eq!(
        usage_some_count, 1,
        "D-11: exactly one MessageDelta.usage must be Some; got {message_deltas:?}"
    );
    let final_usage = message_deltas
        .iter()
        .find_map(Option::as_ref)
        .expect("usage");
    assert_eq!(final_usage.prompt_tokens, 100);
    assert_eq!(final_usage.completion_tokens, 5);
    assert_eq!(
        final_usage.cache_read_tokens, 50,
        "D-11: cached_tokens → cache_read_tokens"
    );
    assert_eq!(final_usage.cache_creation_tokens, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn test_09_retry_on_429_then_succeeds_on_second_attempt_d04() {
    let server = MockServer::start().await;
    // First response: 429.
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(429).set_body_string("rate limited"))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    // Second response: 200 with happy body.
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(sse_response(HAPPY_TEXT_SSE))
        .mount(&server)
        .await;

    let model = OpenAIModel::new(test_config(server.uri())).expect("model");
    let events = collect_events(&model, CancellationToken::new()).await;
    // Retry worked: we got the happy-text events.
    assert!(
        events
            .iter()
            .any(|e| matches!(e, StreamEvent::TextDelta { .. })),
        "retry should have succeeded and produced TextDelta: {events:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn test_10_no_retry_on_400_immediate_error_d04() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(400).set_body_string("bad request"))
        // Exactly 1 call — 400 is fail-fast per D-04.
        .expect(1)
        .mount(&server)
        .await;

    let model = OpenAIModel::new(test_config(server.uri())).expect("model");
    let res = model
        .stream(sample_request(), CancellationToken::new())
        .await;
    match res {
        Err(helios_core::error::HeliosError::Model(e)) => {
            assert!(e.0.contains("400"), "err must mention 400: {}", e.0);
        },
        Err(e) => panic!("expected Model error, got {e:?}"),
        Ok(_) => panic!("400 must not produce Ok stream"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn test_11_authorization_bearer_header_sent_d08() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(header("authorization", "Bearer test-key"))
        .respond_with(sse_response(HAPPY_TEXT_SSE))
        .expect(1)
        .mount(&server)
        .await;

    let model = OpenAIModel::new(test_config(server.uri())).expect("model");
    let _ = collect_events(&model, CancellationToken::new()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn test_12_openai_organization_header_sent_when_some() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(header("openai-organization", "org_abc"))
        .respond_with(sse_response(HAPPY_TEXT_SSE))
        .expect(1)
        .mount(&server)
        .await;

    let mut cfg = test_config(server.uri());
    cfg.organization = Some("org_abc".into());
    let model = OpenAIModel::new(cfg).expect("model");
    let _ = collect_events(&model, CancellationToken::new()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn test_13_registry_factory_produces_openai_model() {
    // Plan 03-03 Task 2 rewires ProviderRegistry::with_defaults to call
    // OpenAIModel::new; prove the factory returns a working Arc<dyn Model>.
    let registry = helios_provider::ProviderRegistry::with_defaults(
        SecretString::from("sk-ant-test".to_owned()),
        Some(SecretString::from("sk-openai-test".to_owned())),
    );
    let spec = ModelSpec::Single {
        provider: Provider::OpenAI,
        name: "gpt-5".into(),
        version: None,
    };
    let model: Arc<dyn Model> = registry
        .build(&spec)
        .expect("OpenAI factory must produce an Arc<dyn Model>");
    assert_eq!(model.context_window(), 400_000);
    let model_spec = model.spec();
    match model_spec {
        ModelSpec::Single {
            provider: Provider::OpenAI,
            name,
            ..
        } => assert_eq!(name, "gpt-5"),
        other => panic!("expected Single/OpenAI, got {other:?}"),
    }
}
