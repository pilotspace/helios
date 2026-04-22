//! `MockModel` — deterministic scripted `Model` implementation (CONTEXT.md D-06).
//!
//! **TDD RED stub — impl not yet populated.** This file ships the 11-test
//! suite first (per task `tdd="true"`) so the following `feat` commit
//! populates the impl driven by concrete compilable failures.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use futures::stream::{self, BoxStream};
use helios_core::{
    error::{HeliosError, HeliosResult, ModelError},
    event::StreamEvent,
    id::ToolCallId,
    model::{ModelRequest, ModelSpec, Pricing, Provider},
    traits::{CancellationToken, Model},
};

/// Scripted internal state behind the `Arc<Mutex>`.
///
/// # RED phase
///
/// Type is fully defined but the impl is skeletal — all methods return a
/// `not_yet_implemented` error so every Task 2 test fails red.
struct MockState {
    #[allow(dead_code)]
    scripts: VecDeque<Vec<StreamEvent>>,
    #[allow(dead_code)]
    call_count: u32,
    #[allow(dead_code)]
    last_request: Option<ModelRequest>,
}

/// Deterministic `Model` test double — scripts `Vec<StreamEvent>` turns
/// popped per `.stream()` call.
///
/// # RED stub — Task 2 GREEN populates
pub struct MockModel {
    #[allow(dead_code)]
    inner: Arc<Mutex<MockState>>,
    #[allow(dead_code)]
    spec: ModelSpec,
    #[allow(dead_code)]
    pricing: Pricing,
    #[allow(dead_code)]
    context_window: u32,
}

/// Fluent builder for [`MockModel`].
///
/// # RED stub — Task 2 GREEN populates
pub struct MockModelBuilder {
    #[allow(dead_code)]
    scripts: VecDeque<Vec<StreamEvent>>,
    #[allow(dead_code)]
    spec: ModelSpec,
    #[allow(dead_code)]
    pricing: Pricing,
    #[allow(dead_code)]
    context_window: u32,
}

impl Default for MockModelBuilder {
    fn default() -> Self {
        Self {
            scripts: VecDeque::new(),
            spec: ModelSpec::Single {
                provider: Provider::Mock,
                name: "mock".into(),
                version: None,
            },
            pricing: crate::pricing::unknown(),
            context_window: 200_000,
        }
    }
}

impl MockModelBuilder {
    /// Override the `ModelSpec` returned by [`MockModel::spec`]. RED stub.
    #[must_use]
    #[allow(unused_mut)]
    #[allow(clippy::missing_const_for_fn)]
    pub fn spec(mut self, _spec: ModelSpec) -> Self {
        unimplemented!("RED: MockModelBuilder::spec — GREEN phase populates")
    }
    /// Override the `Pricing` returned by [`MockModel::pricing`]. RED stub.
    #[must_use]
    #[allow(unused_mut)]
    pub fn pricing(mut self, _pricing: Pricing) -> Self {
        unimplemented!("RED: MockModelBuilder::pricing — GREEN phase populates")
    }
    /// Override the context-window advertised by
    /// [`MockModel::context_window`]. RED stub.
    #[must_use]
    #[allow(unused_mut)]
    pub fn context_window(mut self, _n: u32) -> Self {
        unimplemented!("RED: MockModelBuilder::context_window — GREEN phase populates")
    }
    /// Push a raw `Vec<StreamEvent>` turn onto the script queue. RED stub.
    #[must_use]
    #[allow(unused_mut)]
    pub fn push_events(mut self, _events: Vec<StreamEvent>) -> Self {
        unimplemented!("RED: MockModelBuilder::push_events — GREEN phase populates")
    }
    /// Push a text-turn (uses `helios_core::testing::text_turn`). RED stub.
    #[must_use]
    pub fn push_text_turn(self, _text: &str) -> Self {
        unimplemented!("RED: MockModelBuilder::push_text_turn — GREEN phase populates")
    }
    /// Push a tool-use turn (D-10 compliant: `ContentBlockStart` +
    /// `ToolUseStart` pair). RED stub.
    #[must_use]
    pub fn push_tool_use_turn(self, _id: ToolCallId, _name: &str, _json: &str) -> Self {
        unimplemented!("RED: MockModelBuilder::push_tool_use_turn — GREEN phase populates")
    }
    /// Push a thinking-turn (extended thinking mode). RED stub.
    #[must_use]
    pub fn push_thinking_turn(self, _text: &str) -> Self {
        unimplemented!("RED: MockModelBuilder::push_thinking_turn — GREEN phase populates")
    }
    /// Finalize the builder into a [`MockModel`]. RED stub.
    #[must_use]
    pub fn build(self) -> MockModel {
        unimplemented!("RED: MockModelBuilder::build — GREEN phase populates")
    }
}

impl MockModel {
    /// Fluent builder.
    #[must_use]
    pub fn builder() -> MockModelBuilder {
        MockModelBuilder::default()
    }

    /// Test accessor — count of `.stream()` invocations observed.
    ///
    /// # Errors
    ///
    /// Returns `HeliosError::Model` if the internal mutex is poisoned (a
    /// poisoned lock means a prior `.stream()` panicked while holding the
    /// guard; recovery is caller-driven). RED phase always errors.
    #[allow(clippy::unused_self)]
    pub fn call_count(&self) -> HeliosResult<u32> {
        Err(HeliosError::Model(ModelError(
            "RED: MockModel::call_count — GREEN phase populates".into(),
        )))
    }

    /// Test accessor — last `ModelRequest` passed to `.stream()`.
    ///
    /// # Errors
    ///
    /// Returns `HeliosError::Model` if the internal mutex is poisoned.
    /// RED phase always errors.
    #[allow(clippy::unused_self)]
    pub fn last_request(&self) -> HeliosResult<Option<ModelRequest>> {
        Err(HeliosError::Model(ModelError(
            "RED: MockModel::last_request — GREEN phase populates".into(),
        )))
    }
}

#[async_trait]
impl Model for MockModel {
    async fn stream(
        &self,
        _req: ModelRequest,
        _cancel: CancellationToken,
    ) -> HeliosResult<BoxStream<'static, StreamEvent>> {
        // RED — always errors; every behavior test fails until GREEN populates.
        let _: BoxStream<'static, StreamEvent> = Box::pin(stream::iter(Vec::<StreamEvent>::new()));
        Err(HeliosError::Model(ModelError(
            "RED: MockModel::stream — GREEN phase populates".into(),
        )))
    }
    fn context_window(&self) -> u32 {
        0
    }
    fn pricing(&self) -> Pricing {
        crate::pricing::unknown()
    }
    fn spec(&self) -> &ModelSpec {
        // RED — leak a static spec; GREEN returns &self.spec.
        static RED_SPEC: std::sync::OnceLock<ModelSpec> = std::sync::OnceLock::new();
        RED_SPEC.get_or_init(|| ModelSpec::Single {
            provider: Provider::Mock,
            name: "red-stub".into(),
            version: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{MockModel, MockModelBuilder};
    use futures::StreamExt;
    use helios_core::{
        error::HeliosError,
        event::StreamEvent,
        id::ToolCallId,
        model::{ModelRequest, ModelSpec, Phase, Provider},
        traits::{CancellationToken, Model},
    };
    use std::sync::Arc;

    /// Minimal `ModelRequest` for tests — no public API surface.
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

    #[tokio::test]
    async fn test_01_empty_script_errors_noscriptedresponse() {
        // Empty script — no turns queued. `.stream()` must surface
        // `HeliosError::Model(ModelError("NoScriptedResponse ... call_count=1"))`.
        let mock = MockModel::builder().build();
        let res = mock
            .stream(minimal_request(), CancellationToken::new())
            .await;
        match res {
            Err(HeliosError::Model(e)) => {
                let s = e.0;
                assert!(
                    s.contains("NoScriptedResponse"),
                    "msg must mention NoScriptedResponse: {s}"
                );
                assert!(
                    s.contains("call_count=1"),
                    "msg must include call_count=1: {s}"
                );
            },
            Err(e) => panic!("expected HeliosError::Model, got {e:?}"),
            Ok(_) => panic!("expected Err(NoScriptedResponse), got Ok(stream)"),
        }
    }

    #[tokio::test]
    async fn test_02_single_text_response_emits_text_turn_events() {
        let events = helios_core::testing::text_turn("hello");
        let expected_len = events.len();
        let mock = MockModel::builder().push_text_turn("hello").build();
        let stream = mock
            .stream(minimal_request(), CancellationToken::new())
            .await
            .expect("stream must succeed");
        let collected: Vec<_> = stream.collect().await;
        assert_eq!(
            collected.len(),
            expected_len,
            "text_turn event count mismatch"
        );
    }

    #[tokio::test]
    async fn test_03_multi_script_consumes_turns_in_order_then_errors() {
        let mock = MockModel::builder()
            .push_text_turn("first")
            .push_text_turn("second")
            .build();
        // First call.
        let s1 = mock
            .stream(minimal_request(), CancellationToken::new())
            .await
            .expect("first call must succeed");
        assert!(s1.count().await > 0);
        // Second call.
        let s2 = mock
            .stream(minimal_request(), CancellationToken::new())
            .await
            .expect("second call must succeed");
        assert!(s2.count().await > 0);
        // Third call exhausts script.
        let res = mock
            .stream(minimal_request(), CancellationToken::new())
            .await;
        match res {
            Err(HeliosError::Model(e)) => {
                assert!(e.0.contains("NoScriptedResponse"), "{}", e.0);
                assert!(e.0.contains("call_count=3"), "{}", e.0);
            },
            Err(e) => panic!("expected HeliosError::Model(NoScriptedResponse), got {e:?}"),
            Ok(_) => panic!("expected Err(NoScriptedResponse), got Ok(stream)"),
        }
    }

    #[tokio::test]
    async fn test_04_call_count_increments_on_every_stream_invocation() {
        let mock = MockModel::builder()
            .push_text_turn("a")
            .push_text_turn("b")
            .build();
        let _ = mock
            .stream(minimal_request(), CancellationToken::new())
            .await;
        let _ = mock
            .stream(minimal_request(), CancellationToken::new())
            .await;
        // Exhaust → errors but still increments.
        let _ = mock
            .stream(minimal_request(), CancellationToken::new())
            .await;
        assert_eq!(mock.call_count().expect("call_count"), 3);
    }

    #[tokio::test]
    async fn test_05_last_request_captures_most_recent_request() {
        let mock = MockModel::builder().push_text_turn("x").build();
        let req = minimal_request();
        let _ = mock.stream(req.clone(), CancellationToken::new()).await;
        let last = mock.last_request().expect("last_request");
        assert!(last.is_some(), "last_request must be Some after .stream()");
        assert_eq!(last.unwrap().system, req.system);
    }

    #[tokio::test]
    async fn test_06_pre_cancelled_token_does_not_block_stream_construction() {
        // MockModel doesn't block on the token inside its body (events are
        // pre-built and handed out via stream::iter). The caller is
        // responsible for honoring cancellation via tokio::select!.
        let cancel = CancellationToken::new();
        cancel.cancel();
        let mock = MockModel::builder().push_text_turn("x").build();
        let stream = mock
            .stream(minimal_request(), cancel)
            .await
            .expect("stream construction must succeed even with pre-cancelled token");
        // Events are still emitted — cancellation is caller-respected, not
        // MockModel-enforced (documented surface contract).
        let n = stream.count().await;
        assert!(n > 0);
    }

    #[tokio::test]
    async fn test_07_ping_roundtrip_single_event() {
        let mock = MockModel::builder()
            .push_events(vec![StreamEvent::Ping])
            .build();
        let stream = mock
            .stream(minimal_request(), CancellationToken::new())
            .await
            .expect("stream must succeed");
        let collected: Vec<_> = stream.collect().await;
        assert_eq!(collected.len(), 1);
        assert!(matches!(collected[0], StreamEvent::Ping));
    }

    #[tokio::test]
    async fn test_08_tool_use_turn_emits_full_seven_event_sequence() {
        // D-10: ContentBlockStart{ToolUse} + ToolUseStart pair required.
        let tool_id = ToolCallId::new();
        let events = helios_core::testing::tool_use_turn(tool_id, "Bash", r#"{"cmd":"ls"}"#);
        let expected_len = events.len();
        let mock = MockModel::builder()
            .push_tool_use_turn(tool_id, "Bash", r#"{"cmd":"ls"}"#)
            .build();
        let stream = mock
            .stream(minimal_request(), CancellationToken::new())
            .await
            .expect("stream must succeed");
        let collected: Vec<_> = stream.collect().await;
        assert_eq!(collected.len(), expected_len);
        // Verify ToolUseStart is present (D-10 compliance).
        let has_tool_use_start = collected
            .iter()
            .any(|e| matches!(e, StreamEvent::ToolUseStart { .. }));
        assert!(
            has_tool_use_start,
            "ToolUseStart event missing from tool_use_turn"
        );
    }

    #[tokio::test]
    async fn test_09_thinking_turn_emits_thinking_delta() {
        let events = helios_core::testing::thinking_turn("reasoning...");
        let expected_len = events.len();
        let mock = MockModel::builder()
            .push_thinking_turn("reasoning...")
            .build();
        let stream = mock
            .stream(minimal_request(), CancellationToken::new())
            .await
            .expect("stream must succeed");
        let collected: Vec<_> = stream.collect().await;
        assert_eq!(collected.len(), expected_len);
        let has_thinking = collected
            .iter()
            .any(|e| matches!(e, StreamEvent::ThinkingDelta { .. }));
        assert!(has_thinking, "ThinkingDelta missing from thinking_turn");
    }

    #[tokio::test]
    async fn test_10_arc_of_mockmodel_composes_via_blanket_impl() {
        // D-05 blanket impl from Task 1 — `Arc<dyn Model>: Model`.
        let arc: Arc<dyn Model> = Arc::new(MockModel::builder().push_text_turn("x").build());
        let stream = arc
            .stream(minimal_request(), CancellationToken::new())
            .await
            .expect("Arc<dyn Model> must dispatch stream");
        let n = stream.count().await;
        assert!(n > 0);
    }

    #[tokio::test]
    async fn test_11_ten_parallel_tasks_no_deadlock_no_panic() {
        use futures::future::join_all;
        let mut builder = MockModel::builder();
        for i in 0..10 {
            builder = builder.push_text_turn(&format!("turn-{i}"));
        }
        let mock = Arc::new(builder.build());
        let handles: Vec<_> = (0..10)
            .map(|_| {
                let m = Arc::clone(&mock);
                tokio::spawn(async move {
                    let s = m
                        .stream(minimal_request(), CancellationToken::new())
                        .await
                        .expect("parallel stream must succeed");
                    let _ = s.count().await;
                })
            })
            .collect();
        tokio::time::timeout(std::time::Duration::from_secs(5), join_all(handles))
            .await
            .expect("10 parallel tasks must join within 5s (no deadlock)");
        // All 10 turns consumed.
        assert_eq!(mock.call_count().expect("call_count"), 10);
    }

    #[test]
    fn test_builder_default_produces_mock_builder() {
        // Pure compile-time smoke — validates `MockModelBuilder::default()`
        // returns the type we expect.
        let _b: MockModelBuilder = MockModelBuilder::default();
    }
}
