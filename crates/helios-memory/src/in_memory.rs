//! `InMemoryPort` placeholder — Plan 02-03 RED phase.
//!
//! The struct surface is the Plan 02-01 placeholder (`{ _private: () }`).
//! The `#[cfg(test)] mod tests` block below contains the ≥ 6 MEM-05 unit
//! tests that MUST fail to compile against the placeholder (no `new()`, no
//! `MemoryPort` impl). The GREEN phase overwrites the entire file with the
//! production body.

#![cfg(feature = "dev-no-lunaris")]

/// Placeholder — the real `#[async_trait] impl MemoryPort for InMemoryPort`
/// lands in Plan 02-03 alongside the `BTreeMap`-backed storage, WARN-log
/// constructor, and the MEM-05 test suite.
#[derive(Debug)]
pub struct InMemoryPort {
    _private: (),
}

#[cfg(test)]
mod tests {
    //! RED-phase tests — these reference `InMemoryPort::new()`, `.project()`,
    //! `.recall()`, `.compact()`, `.as_of()`, and `.build_context()`, none of
    //! which exist on the placeholder. Compilation fails until GREEN lands.
    //!
    //! Per CLAUDE.md test carve-out, `.expect()` is permitted inside this
    //! module (only library code is `.expect()`-free).

    use super::InMemoryPort;
    use helios_core::{
        event::AgentEvent,
        id::{HlcStamp, PlanNodeId, SessionId},
        memory::RecallQuery,
        traits::MemoryPort,
    };
    use std::sync::{Arc, Mutex as StdMutex};
    use tracing::Level;
    use tracing_subscriber::layer::SubscriberExt;

    fn plan_event() -> AgentEvent {
        AgentEvent::PlanStep {
            node_id: PlanNodeId::new(),
            summary: "dev-fallback test event".into(),
            parent: None,
        }
    }

    #[tokio::test]
    async fn round_trip_project_then_recall() {
        let port = InMemoryPort::new();
        let sid = SessionId::new();
        let _lsn = port.project(sid, &plan_event()).await.expect("project");
        let hits = port
            .recall(RecallQuery {
                session_id: sid,
                query: String::new(),
                top_k: 10,
                filter: None,
                as_of: None,
            })
            .await
            .expect("recall");
        assert_eq!(hits.len(), 1, "expected one episode round-trip");
    }

    #[tokio::test]
    async fn session_scope_is_respected() {
        // D-02 invariant — advisor insisted this hold in InMemoryPort too.
        let port = InMemoryPort::new();
        let s1 = SessionId::new();
        let s2 = SessionId::new();
        port.project(s1, &plan_event()).await.expect("project s1");
        // S2 must see NOTHING of S1.
        let hits_s2 = port
            .recall(RecallQuery {
                session_id: s2,
                query: String::new(),
                top_k: 10,
                filter: None,
                as_of: None,
            })
            .await
            .expect("recall s2");
        assert!(hits_s2.is_empty(), "S2 leaked S1 episodes: {hits_s2:?}");
        // S1 sees its own.
        let hits_s1 = port
            .recall(RecallQuery {
                session_id: s1,
                query: String::new(),
                top_k: 10,
                filter: None,
                as_of: None,
            })
            .await
            .expect("recall s1");
        assert_eq!(hits_s1.len(), 1);
    }

    #[tokio::test]
    async fn budget_truncation_fits_under_limit() {
        let port = InMemoryPort::new();
        let sid = SessionId::new();
        for _ in 0..5 {
            port.project(sid, &plan_event()).await.expect("project");
        }
        let bounded = port.build_context(sid, 20).await.expect("build_context");
        // Each plan_event JSON serializes to ~80+ bytes (~20+ tokens). Budget 20
        // fits at most 1 episode.
        assert!(
            bounded.len() <= 1,
            "expected ≤1 at budget=20, got {}",
            bounded.len()
        );
    }

    #[tokio::test]
    async fn as_of_returns_episodes_before_hlc() {
        let port = InMemoryPort::new();
        let sid = SessionId::new();
        let _a = port.project(sid, &plan_event()).await.expect("project a");
        let _b = port.project(sid, &plan_event()).await.expect("project b");
        let _c = port.project(sid, &plan_event()).await.expect("project c");
        let all = port
            .recall(RecallQuery {
                session_id: sid,
                query: String::new(),
                top_k: 10,
                filter: None,
                as_of: None,
            })
            .await
            .expect("recall all");
        // Sorted descending by HLC — all[0] is c, all[1] is b, all[2] is a.
        assert_eq!(all.len(), 3);
        let b_hlc = all[1].hlc;
        let prior = port.as_of(sid, b_hlc).await.expect("as_of b_hlc");
        // as_of is "<=", so it includes b and a (but not c).
        assert_eq!(
            prior.len(),
            2,
            "expected 2 episodes at/before b's hlc, got {prior:?}"
        );
    }

    #[tokio::test]
    async fn compact_is_noop_per_d06() {
        let port = InMemoryPort::new();
        let sid = SessionId::new();
        port.project(sid, &plan_event()).await.expect("project");
        let report = port.compact(sid).await.expect("compact");
        assert_eq!(
            report,
            helios_core::memory::CompactionReport::default(),
            "D-06 compact must be a no-op"
        );
        // Side-effect check: episode still present after compact.
        let after = port
            .recall(RecallQuery {
                session_id: sid,
                query: String::new(),
                top_k: 10,
                filter: None,
                as_of: None,
            })
            .await
            .expect("recall after compact");
        assert_eq!(after.len(), 1, "compact must not delete episodes");
    }

    #[tokio::test]
    async fn warn_log_emitted_on_construction() {
        // Capture tracing events via a test layer.
        #[derive(Default, Clone)]
        struct CaptureLayer {
            records: Arc<StdMutex<Vec<(Level, String, String)>>>,
        }

        impl<S> tracing_subscriber::Layer<S> for CaptureLayer
        where
            S: tracing::Subscriber,
        {
            fn on_event(
                &self,
                event: &tracing::Event<'_>,
                _ctx: tracing_subscriber::layer::Context<'_, S>,
            ) {
                let meta = event.metadata();
                let level = *meta.level();
                let target = meta.target().to_string();
                let mut visitor = MessageVisitor(String::new());
                event.record(&mut visitor);
                self.records
                    .lock()
                    .expect("poisoned records")
                    .push((level, target, visitor.0));
            }
        }

        struct MessageVisitor(String);
        impl tracing::field::Visit for MessageVisitor {
            fn record_debug(
                &mut self,
                field: &tracing::field::Field,
                value: &dyn std::fmt::Debug,
            ) {
                if field.name() == "message" {
                    self.0 = format!("{value:?}");
                }
            }
            fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
                if field.name() == "message" {
                    self.0 = value.to_string();
                }
            }
        }

        let layer = CaptureLayer::default();
        let records = layer.records.clone();
        let subscriber = tracing_subscriber::registry().with(layer);
        tracing::subscriber::with_default(subscriber, || {
            let _port = InMemoryPort::new();
        });
        let recs = records.lock().expect("poisoned");
        assert!(
            recs.iter().any(|(lvl, target, msg)| {
                *lvl == Level::WARN
                    && target == "helios-memory"
                    && msg.contains("InMemoryPort in use — degraded dev mode")
            }),
            "expected WARN with target=helios-memory and 'InMemoryPort in use' message; got: {recs:?}"
        );
    }

    #[tokio::test]
    async fn lsn_is_monotonic_across_projects() {
        let port = InMemoryPort::new();
        let sid = SessionId::new();
        let a = port.project(sid, &plan_event()).await.expect("project a");
        let b = port.project(sid, &plan_event()).await.expect("project b");
        let c = port.project(sid, &plan_event()).await.expect("project c");
        assert!(a < b, "a should be < b");
        assert!(b < c, "b should be < c");
    }

    // Pull HlcStamp into scope — silences `unused_imports` once the test
    // bodies that reference it (`as_of`) are reached. Kept at module-scope
    // for readability of the import block.
    #[allow(dead_code)]
    fn _hlc_zero() -> HlcStamp {
        HlcStamp::ZERO
    }
}
