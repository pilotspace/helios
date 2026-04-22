//! `MockModel` — deterministic scripted `Model` implementation (CONTEXT.md D-06).
//!
//! # Locking discipline
//!
//! Uses `std::sync::Mutex<MockState>`. Workspace
//! `#![deny(clippy::await_holding_lock)]` forbids `.await` inside the guard
//! scope. `stream()` pops the script inside a scope-bound block, drops the
//! guard, then returns a pre-built stream. Mirrors
//! `helios-memory/src/in_memory.rs`'s lock discipline.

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
struct MockState {
    scripts: VecDeque<Vec<StreamEvent>>,
    call_count: u32,
    last_request: Option<ModelRequest>,
}

/// Deterministic `Model` test double — scripts `Vec<StreamEvent>` turns
/// popped per `.stream()` call.
///
/// Thread-safe: internal state is `Arc<Mutex<MockState>>` so the same
/// `MockModel` (or `Arc<MockModel>`) can be shared across concurrent
/// `tokio::spawn` tasks.
pub struct MockModel {
    inner: Arc<Mutex<MockState>>,
    spec: ModelSpec,
    pricing: Pricing,
    context_window: u32,
}

/// Fluent builder for [`MockModel`].
pub struct MockModelBuilder {
    scripts: VecDeque<Vec<StreamEvent>>,
    spec: ModelSpec,
    pricing: Pricing,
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
    /// Override the `ModelSpec` returned by [`MockModel::spec`].
    #[must_use]
    pub fn spec(mut self, spec: ModelSpec) -> Self {
        self.spec = spec;
        self
    }

    /// Override the `Pricing` returned by [`MockModel::pricing`].
    #[must_use]
    pub fn pricing(mut self, pricing: Pricing) -> Self {
        self.pricing = pricing;
        self
    }

    /// Override the context-window advertised by
    /// [`MockModel::context_window`].
    #[must_use]
    pub const fn context_window(mut self, n: u32) -> Self {
        self.context_window = n;
        self
    }

    /// Push a raw `Vec<StreamEvent>` turn onto the script queue. Each
    /// subsequent `.stream()` call pops the front-most turn.
    #[must_use]
    pub fn push_events(mut self, events: Vec<StreamEvent>) -> Self {
        self.scripts.push_back(events);
        self
    }

    /// Push a text-only turn built via `helios_core::testing::text_turn`.
    #[must_use]
    pub fn push_text_turn(self, text: &str) -> Self {
        self.push_events(helios_core::testing::text_turn(text))
    }

    /// Push a tool-use turn (D-10 compliant: `ContentBlockStart` +
    /// `ToolUseStart` pair) via `helios_core::testing::tool_use_turn`.
    #[must_use]
    pub fn push_tool_use_turn(self, id: ToolCallId, name: &str, json: &str) -> Self {
        self.push_events(helios_core::testing::tool_use_turn(id, name, json))
    }

    /// Push a thinking turn (extended thinking mode) via
    /// `helios_core::testing::thinking_turn`.
    #[must_use]
    pub fn push_thinking_turn(self, text: &str) -> Self {
        self.push_events(helios_core::testing::thinking_turn(text))
    }

    /// Finalize the builder into a [`MockModel`].
    #[must_use]
    pub fn build(self) -> MockModel {
        MockModel {
            inner: Arc::new(Mutex::new(MockState {
                scripts: self.scripts,
                call_count: 0,
                last_request: None,
            })),
            spec: self.spec,
            pricing: self.pricing,
            context_window: self.context_window,
        }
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
    /// guard; recovery is caller-driven).
    pub fn call_count(&self) -> HeliosResult<u32> {
        let g = self.inner.lock().map_err(|e| {
            HeliosError::Model(ModelError(format!("mutex poisoned (MockModel): {e}")))
        })?;
        Ok(g.call_count)
    }

    /// Test accessor — last `ModelRequest` passed to `.stream()`.
    ///
    /// # Errors
    ///
    /// Returns `HeliosError::Model` if the internal mutex is poisoned.
    pub fn last_request(&self) -> HeliosResult<Option<ModelRequest>> {
        let g = self.inner.lock().map_err(|e| {
            HeliosError::Model(ModelError(format!("mutex poisoned (MockModel): {e}")))
        })?;
        Ok(g.last_request.clone())
    }
}

#[async_trait]
impl Model for MockModel {
    async fn stream(
        &self,
        req: ModelRequest,
        _cancel: CancellationToken,
    ) -> HeliosResult<BoxStream<'static, StreamEvent>> {
        // Scope-bound lock — drop BEFORE any .await. std::sync::Mutex keeps
        // the guard-scope syntactically explicit; the `events` binding holds
        // the popped turn AFTER the guard drops on block exit.
        let events = {
            let mut g = self.inner.lock().map_err(|e| {
                HeliosError::Model(ModelError(format!("mutex poisoned (MockModel): {e}")))
            })?;
            g.call_count += 1;
            g.last_request = Some(req);
            let count = g.call_count;
            g.scripts.pop_front().ok_or_else(|| {
                HeliosError::Model(ModelError(format!(
                    "NoScriptedResponse: MockModel script is exhausted (call_count={count})"
                )))
            })?
        };
        Ok(Box::pin(stream::iter(events)))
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
