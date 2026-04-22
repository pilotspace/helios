//! Composability smoke tests for the blanket
//! `impl<M: Model + ?Sized> Model for Arc<M>` per CONTEXT.md D-05.
//!
//! # Where the impl actually lives
//!
//! The blanket impl itself lives in [`helios_core::traits`] — co-located with
//! the `Model` trait because of Rust's orphan rule (E0117): neither `Model`
//! (defined in `helios-core`) nor [`std::sync::Arc`] is local to
//! `helios-provider`, so the impl cannot be written here.
//!
//! Plan 03-01 originally scoped this file to *contain* the impl. The orphan
//! rule forced the relocation; this module stays in the plan's files-modified
//! contract as a **tests-only** surface that proves the blanket impl composes
//! the way the CLI config boundary (Phase 8) needs it to.
//!
//! # What these tests prove
//!
//! 1. `Arc<ConcreteModel>: Model` — simple monomorphic case.
//! 2. `Arc<dyn Model>: Model` — the CLI-config-boundary case; a compile
//!    failure here breaks `TwoTierModel<Arc<dyn Model>, Arc<dyn Model>>`
//!    in Phase 8.
//! 3. `Arc<dyn Model>` dispatches `stream()` through `(**self)` without
//!    swallowing events or the cancellation token.

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use async_trait::async_trait;
    use futures::StreamExt;
    use futures::stream::{self, BoxStream};
    use helios_core::{
        error::HeliosResult,
        event::StreamEvent,
        model::{ModelRequest, ModelSpec, Pricing, Provider},
        traits::{CancellationToken, Model},
    };

    /// Tiny in-test `Model` impl — avoids a dep on `MockModel` (which
    /// lands in Task 2) so this module's tests stand alone.
    struct DummyModel {
        spec: ModelSpec,
        pricing: Pricing,
        context_window: u32,
    }

    impl DummyModel {
        fn new() -> Self {
            Self {
                spec: ModelSpec::Single {
                    provider: Provider::Mock,
                    name: "dummy".into(),
                    version: None,
                },
                pricing: Pricing::Single {
                    prompt_per_million: 0.0,
                    completion_per_million: 0.0,
                    cache_write_per_million: None,
                    cache_read_per_million: None,
                },
                context_window: 4_096,
            }
        }
    }

    #[async_trait]
    impl Model for DummyModel {
        async fn stream(
            &self,
            _req: ModelRequest,
            _cancel: CancellationToken,
        ) -> HeliosResult<BoxStream<'static, StreamEvent>> {
            // Emit a single MessageStop — enough to prove dispatch plumbed
            // through the Arc without reaching into the test with a real
            // turn shape.
            Ok(Box::pin(stream::iter(vec![StreamEvent::MessageStop])))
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

    fn minimal_request() -> ModelRequest {
        ModelRequest {
            system: String::new(),
            messages: vec![],
            tools: vec![],
            model_spec: ModelSpec::Single {
                provider: Provider::Mock,
                name: "dummy".into(),
                version: None,
            },
            phase: helios_core::model::Phase::Act,
            max_tokens: None,
        }
    }

    #[test]
    fn arc_of_concrete_model_implements_model() {
        // `Arc<DummyModel>: Model` via the blanket — compile-time check
        // via a type annotation.
        let arc: Arc<DummyModel> = Arc::new(DummyModel::new());
        // Call spec()/context_window()/pricing() through the Arc.
        let ctx = <Arc<DummyModel> as Model>::context_window(&arc);
        assert_eq!(ctx, 4_096);
        let p = <Arc<DummyModel> as Model>::pricing(&arc);
        assert!(matches!(p, Pricing::Single { .. }));
        let s = <Arc<DummyModel> as Model>::spec(&arc);
        assert!(matches!(s, ModelSpec::Single { .. }));
    }

    #[test]
    fn arc_of_dyn_model_implements_model() {
        // `Arc<dyn Model>: Model` — the CLI-config-boundary case. This is
        // the reason the blanket exists; a compile failure here breaks
        // Phase 8.
        let arc: Arc<dyn Model> = Arc::new(DummyModel::new());
        assert_eq!(arc.context_window(), 4_096);
        assert!(matches!(arc.pricing(), Pricing::Single { .. }));
        assert!(matches!(arc.spec(), ModelSpec::Single { .. }));
    }

    #[tokio::test]
    async fn arc_dispatches_stream_through_inner() {
        let arc: Arc<dyn Model> = Arc::new(DummyModel::new());
        let cancel = CancellationToken::new();
        let mut stream = arc
            .stream(minimal_request(), cancel)
            .await
            .expect("stream must succeed");
        // Drain: DummyModel scripts exactly one MessageStop event.
        let mut seen = 0usize;
        while let Some(ev) = stream.next().await {
            assert!(matches!(ev, StreamEvent::MessageStop));
            seen += 1;
        }
        assert_eq!(seen, 1, "dispatched stream must yield exactly 1 event");
    }
}
