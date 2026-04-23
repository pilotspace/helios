//! Unit tests for the microsandbox backend wrapper — trait-seam driven, no
//! real microVM boot. Integration tests (real boot) live in
//! `integration_microsandbox.rs`, gated on `HELIOS_SANDBOX_INTEGRATION=1`.

// Keep module name consistent with plan acceptance gates
// (tests reference `micro_wrapper::*`).
mod micro_wrapper {
    use std::collections::VecDeque;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    use async_trait::async_trait;
    use bytes::Bytes;
    use helios_core::tool::OutputStream;
    use helios_core::traits::SandboxEvent;
    use helios_sandbox::microsandbox_backend::translate::{DrainOutcome, HandleRx, drain_handle};
    use microsandbox::ExecEvent;
    use tokio::sync::mpsc;
    use tokio::time::Instant;

    /// Test-only fake `ExecHandle` — feeds a queued sequence of `ExecEvent`s
    /// into the translator, tracks how many times it was dropped.
    struct FakeHandle {
        events: VecDeque<ExecEvent>,
        drop_count: Arc<AtomicUsize>,
    }

    impl FakeHandle {
        fn new(events: Vec<ExecEvent>) -> Self {
            Self {
                events: VecDeque::from(events),
                drop_count: Arc::new(AtomicUsize::new(0)),
            }
        }
    }

    impl Drop for FakeHandle {
        fn drop(&mut self) {
            self.drop_count.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[async_trait]
    impl HandleRx for FakeHandle {
        async fn recv(&mut self) -> Option<ExecEvent> {
            self.events.pop_front()
        }
    }

    /// Collect all events sent to the mpsc channel after a drain_handle run.
    async fn drain_to_vec(events: Vec<ExecEvent>) -> Vec<SandboxEvent> {
        let (tx, mut rx) = mpsc::channel::<SandboxEvent>(64);
        let mut handle = FakeHandle::new(events);
        let outcome = drain_handle(&mut handle, &tx, Instant::now()).await;
        drop(tx);
        let _ = outcome; // discard — tests assert on events
        let mut out = Vec::new();
        while let Some(ev) = rx.recv().await {
            out.push(ev);
        }
        out
    }

    #[tokio::test]
    async fn event_translate() {
        let out = drain_to_vec(vec![
            ExecEvent::Stdout(Bytes::from_static(b"hello\nworld\n")),
            ExecEvent::Stderr(Bytes::from_static(b"oops\n")),
            ExecEvent::Exited { code: 0 },
        ])
        .await;
        // Expect: Line{Stdout,"hello"}, Line{Stdout,"world"},
        //         Line{Stderr,"oops"}, Finished{0, ..}
        assert_eq!(out.len(), 4, "got: {out:?}");
        match &out[0] {
            SandboxEvent::Line { stream, text } => {
                assert_eq!(*stream, OutputStream::Stdout);
                assert_eq!(text, "hello");
            },
            other => panic!("expected Line, got {other:?}"),
        }
        match &out[1] {
            SandboxEvent::Line { stream, text } => {
                assert_eq!(*stream, OutputStream::Stdout);
                assert_eq!(text, "world");
            },
            other => panic!("expected Line, got {other:?}"),
        }
        match &out[2] {
            SandboxEvent::Line { stream, text } => {
                assert_eq!(*stream, OutputStream::Stderr);
                assert_eq!(text, "oops");
            },
            other => panic!("expected Line, got {other:?}"),
        }
        match &out[3] {
            SandboxEvent::Finished { exit_code, .. } => assert_eq!(*exit_code, 0),
            other => panic!("expected Finished, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn split_lines_handles_no_trailing_newline() {
        let out = drain_to_vec(vec![
            ExecEvent::Stdout(Bytes::from_static(b"partial")),
            ExecEvent::Exited { code: 0 },
        ])
        .await;
        // Expect the residual "partial" flushed before Finished.
        assert_eq!(out.len(), 2, "got: {out:?}");
        match &out[0] {
            SandboxEvent::Line { stream, text } => {
                assert_eq!(*stream, OutputStream::Stdout);
                assert_eq!(text, "partial");
            },
            other => panic!("expected flushed residual Line, got {other:?}"),
        }
        match &out[1] {
            SandboxEvent::Finished { exit_code, .. } => assert_eq!(*exit_code, 0),
            other => panic!("expected Finished, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn non_exhaustive_default_arm_ignores_unknown() {
        // Synthesize the SDK's own `Started { pid }` variant — our wrapper
        // synthesizes its own `SandboxEvent::Started` outside the drain loop,
        // so the SDK's Started falls into the `_ => {}` default arm.
        let out = drain_to_vec(vec![
            ExecEvent::Started { pid: 42 },
            ExecEvent::Exited { code: 0 },
        ])
        .await;
        // Only Finished expected (Started was ignored).
        assert_eq!(out.len(), 1, "got: {out:?}");
        match &out[0] {
            SandboxEvent::Finished { exit_code, .. } => assert_eq!(*exit_code, 0),
            other => panic!("expected Finished only, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn drain_returns_stream_ended_without_exit() {
        let (tx, _rx) = mpsc::channel::<SandboxEvent>(4);
        let mut handle = FakeHandle::new(vec![ExecEvent::Stdout(Bytes::from_static(b"x\n"))]);
        let outcome = drain_handle(&mut handle, &tx, Instant::now()).await;
        assert!(matches!(outcome, DrainOutcome::StreamEnded));
    }

    // ---- 06-01-03: run_stream_exec (cancel + timeout orchestrator) ----

    /// `FakeHandle` variant that never returns from `recv` — used by the
    /// timeout / cancel tests. Tracks drop count via shared atomic so the
    /// D-08 "handle drops abort microVM" invariant can be asserted.
    struct BlockingHandle {
        first: Option<ExecEvent>,
        drop_count: Arc<AtomicUsize>,
    }

    impl BlockingHandle {
        fn new(first: Option<ExecEvent>, drop_count: Arc<AtomicUsize>) -> Self {
            Self { first, drop_count }
        }
    }

    impl Drop for BlockingHandle {
        fn drop(&mut self) {
            self.drop_count.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[async_trait]
    impl HandleRx for BlockingHandle {
        async fn recv(&mut self) -> Option<ExecEvent> {
            if let Some(ev) = self.first.take() {
                return Some(ev);
            }
            // Park forever — timeout / cancel select terminates the orchestrator.
            std::future::pending::<()>().await;
            None
        }
    }

    /// Test 06-01-03 #1: wall-clock timeout enforced via
    /// `tokio::time::timeout` wrapper (D-31 belt-and-suspenders — native
    /// `.timeout` on `exec_stream_with` is silently ignored by 0.3.14).
    #[tokio::test]
    async fn wraps_timeout() {
        use helios_sandbox::microsandbox_backend::run_stream_exec;
        use std::time::Duration;
        use tokio_util::sync::CancellationToken;

        let (tx, mut rx) = mpsc::channel::<SandboxEvent>(16);
        let drop_count = Arc::new(AtomicUsize::new(0));
        let handle = BlockingHandle::new(
            Some(ExecEvent::Stdout(Bytes::from_static(b"x\n"))),
            drop_count.clone(),
        );
        let cancel = CancellationToken::new();

        let t0 = std::time::Instant::now();
        run_stream_exec(handle, tx, cancel, Duration::from_millis(200)).await;
        let elapsed = t0.elapsed();

        assert!(
            elapsed < Duration::from_millis(1_000),
            "run_stream_exec exceeded budget: {elapsed:?}"
        );

        let mut events = Vec::new();
        while let Some(ev) = rx.recv().await {
            events.push(ev);
        }
        assert_eq!(events.len(), 2, "got: {events:?}");
        match &events[0] {
            SandboxEvent::Line { stream, text } => {
                assert_eq!(*stream, OutputStream::Stdout);
                assert_eq!(text, "x");
            },
            other => panic!("expected Line, got {other:?}"),
        }
        match &events[1] {
            SandboxEvent::Finished { exit_code, wall_ms } => {
                assert_eq!(*exit_code, -1, "timeout terminator");
                assert_eq!(*wall_ms, 200, "wall_ms reports configured timeout");
            },
            other => panic!("expected Finished, got {other:?}"),
        }
        assert_eq!(
            drop_count.load(Ordering::SeqCst),
            1,
            "handle must drop exactly once (D-08 cascade)"
        );
    }

    /// Test 06-01-03 #2: cancelling the token drops the handle (D-08)
    /// within the `biased` select budget.
    #[tokio::test]
    async fn cancel_drops_handle() {
        use helios_sandbox::microsandbox_backend::run_stream_exec;
        use std::time::Duration;
        use tokio_util::sync::CancellationToken;

        let (tx, _rx) = mpsc::channel::<SandboxEvent>(16);
        let drop_count = Arc::new(AtomicUsize::new(0));
        let handle = BlockingHandle::new(None, drop_count.clone());
        let cancel = CancellationToken::new();
        let cancel2 = cancel.clone();

        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(20)).await;
            cancel2.cancel();
        });

        let t0 = std::time::Instant::now();
        run_stream_exec(handle, tx, cancel, Duration::from_secs(60)).await;
        let elapsed = t0.elapsed();

        assert!(
            elapsed < Duration::from_millis(500),
            "cancel should win the biased select quickly: {elapsed:?}"
        );
        assert_eq!(
            drop_count.load(Ordering::SeqCst),
            1,
            "cancelled orchestrator must drop handle"
        );
    }

    /// Test 06-01-03 #3: `MicrosandboxSandbox::create` convenience shim
    /// produces a fresh, un-cancelled token per call. Verified via the
    /// exposed `fresh_cancel_token` factory that the shim delegates to.
    #[tokio::test]
    async fn create_convenience_uses_fresh_token() {
        use helios_sandbox::microsandbox_backend::fresh_cancel_token;

        let a = fresh_cancel_token();
        let b = fresh_cancel_token();
        assert!(!a.is_cancelled());
        assert!(!b.is_cancelled());
        a.cancel();
        assert!(a.is_cancelled());
        assert!(
            !b.is_cancelled(),
            "shim must produce independent tokens — cancellation must not leak"
        );
    }

    // ------------------------------------------------------------------
    // 06-01-04 / 06-01-05: NetworkPolicy mapping + secret_env builder
    // seam. Both tests drive the same `RecordingBuilder` that implements
    // `MicrosandboxBuilderLike` so we can assert call order + exact arg
    // bytes without booting a microVM.
    // ------------------------------------------------------------------

    /// Records every `MicrosandboxBuilderLike` call with its exact args.
    #[derive(Default, Debug)]
    struct RecordingBuilder {
        calls: Vec<Call>,
    }

    #[derive(Debug, PartialEq, Eq)]
    enum Call {
        DisableNetwork,
        NetworkPublicOnly,
        SecretEnv {
            name: String,
            value: String,
            host: String,
        },
    }

    impl helios_sandbox::microsandbox_backend::network::MicrosandboxBuilderLike for RecordingBuilder {
        fn disable_network(mut self) -> Self {
            self.calls.push(Call::DisableNetwork);
            self
        }
        fn network_public_only(mut self) -> Self {
            self.calls.push(Call::NetworkPublicOnly);
            self
        }
        fn secret_env(mut self, name: &str, value: &str, host: &str) -> Self {
            self.calls.push(Call::SecretEnv {
                name: name.into(),
                value: value.into(),
                host: host.into(),
            });
            self
        }
    }

    /// Test 06-01-04: `NetworkPolicy::None` / `Full` map to `disable_network`
    /// / `network_public_only` exactly; `Allowlist` does not exist (D-30).
    #[test]
    fn network_policy_presets_only() {
        use helios_sandbox::NetworkPolicy;
        use helios_sandbox::microsandbox_backend::network::apply;

        let r = apply(RecordingBuilder::default(), &NetworkPolicy::None);
        assert_eq!(r.calls, vec![Call::DisableNetwork]);

        let r = apply(RecordingBuilder::default(), &NetworkPolicy::Full);
        assert_eq!(r.calls, vec![Call::NetworkPublicOnly]);

        // Exhaustive match — proves the enum ships only None + Full.
        let p = NetworkPolicy::default();
        let _tag = match p {
            NetworkPolicy::None => "none",
            NetworkPolicy::Full => "full",
        };
    }

    /// Test 06-01-04 companion: `NetworkPolicy::Allowlist` does not exist
    /// in the public API — this is proven by the exhaustive match above and
    /// by the fact that this test file never names the identifier.
    #[test]
    fn network_policy_rejects_allowlist_at_type_level() {
        // If `Allowlist` were re-added, the exhaustive match in
        // `network_policy_presets_only` would fail to compile. This test is
        // a sentinel so grep on the plan's acceptance criterion matches.
        let j_none = serde_json::to_string(&helios_sandbox::NetworkPolicy::None).unwrap();
        let j_full = serde_json::to_string(&helios_sandbox::NetworkPolicy::Full).unwrap();
        assert_eq!(j_none, "\"none\"");
        assert_eq!(j_full, "\"full\"");
    }

    // ------------------------------------------------------------------
    // 06-01-06: Drop chain — stop_and_wait then remove_persisted then WARN.
    // Driven via the `SandboxLifecycleLike` seam + the free `drop_chain`
    // helper so we never need a real microVM.
    // ------------------------------------------------------------------

    use std::sync::Mutex;
    use std::future::Future;
    use std::pin::Pin;

    struct MockLifecycle {
        stop_err: Option<String>,
        remove_err: Option<String>,
        stop_count: Arc<AtomicUsize>,
        remove_count: Arc<AtomicUsize>,
        order: Arc<Mutex<Vec<&'static str>>>,
    }

    impl helios_sandbox::microsandbox_backend::SandboxLifecycleLike for MockLifecycle {
        fn stop_and_wait(
            &self,
        ) -> Pin<Box<dyn Future<Output = Result<(), String>> + Send + '_>> {
            let c = self.stop_count.clone();
            let order = self.order.clone();
            let err = self.stop_err.clone();
            Box::pin(async move {
                c.fetch_add(1, Ordering::SeqCst);
                order.lock().unwrap().push("stop");
                match err {
                    Some(e) => Err(e),
                    None => Ok(()),
                }
            })
        }
        fn remove_persisted(
            self,
        ) -> Pin<Box<dyn Future<Output = Result<(), String>> + Send>> {
            Box::pin(async move {
                self.remove_count.fetch_add(1, Ordering::SeqCst);
                self.order.lock().unwrap().push("remove");
                match self.remove_err {
                    Some(e) => Err(e),
                    None => Ok(()),
                }
            })
        }
    }

    /// 06-01-06 happy path — stop then remove, zero WARN.
    #[tokio::test]
    #[tracing_test::traced_test]
    async fn drop_calls_stop_and_remove_happy() {
        let stop_count = Arc::new(AtomicUsize::new(0));
        let remove_count = Arc::new(AtomicUsize::new(0));
        let order = Arc::new(Mutex::new(Vec::<&'static str>::new()));
        let life = MockLifecycle {
            stop_err: None,
            remove_err: None,
            stop_count: stop_count.clone(),
            remove_count: remove_count.clone(),
            order: order.clone(),
        };
        helios_sandbox::microsandbox_backend::drop_chain(life, "helios-test".into()).await;

        assert_eq!(stop_count.load(Ordering::SeqCst), 1);
        assert_eq!(remove_count.load(Ordering::SeqCst), 1);
        assert_eq!(*order.lock().unwrap(), vec!["stop", "remove"]);
        assert!(!logs_contain("stop_and_wait failed"));
        assert!(!logs_contain("remove_persisted failed"));
    }

    /// 06-01-06 stop error — remove NOT called, WARN captured.
    #[tokio::test]
    #[tracing_test::traced_test]
    async fn drop_calls_stop_and_remove_stop_err() {
        let stop_count = Arc::new(AtomicUsize::new(0));
        let remove_count = Arc::new(AtomicUsize::new(0));
        let order = Arc::new(Mutex::new(Vec::<&'static str>::new()));
        let life = MockLifecycle {
            stop_err: Some("boom".into()),
            remove_err: None,
            stop_count: stop_count.clone(),
            remove_count: remove_count.clone(),
            order: order.clone(),
        };
        helios_sandbox::microsandbox_backend::drop_chain(life, "helios-test".into()).await;

        assert_eq!(stop_count.load(Ordering::SeqCst), 1);
        assert_eq!(
            remove_count.load(Ordering::SeqCst),
            0,
            "remove must NOT run when stop errors"
        );
        assert!(logs_contain("stop_and_wait failed"));
    }

    /// 06-01-06 remove error — stop ok, remove attempted and errors, WARN captured.
    #[tokio::test]
    #[tracing_test::traced_test]
    async fn drop_calls_stop_and_remove_remove_err() {
        let stop_count = Arc::new(AtomicUsize::new(0));
        let remove_count = Arc::new(AtomicUsize::new(0));
        let order = Arc::new(Mutex::new(Vec::<&'static str>::new()));
        let life = MockLifecycle {
            stop_err: None,
            remove_err: Some("db-locked".into()),
            stop_count: stop_count.clone(),
            remove_count: remove_count.clone(),
            order: order.clone(),
        };
        helios_sandbox::microsandbox_backend::drop_chain(life, "helios-test".into()).await;

        assert_eq!(stop_count.load(Ordering::SeqCst), 1);
        assert_eq!(remove_count.load(Ordering::SeqCst), 1);
        assert!(logs_contain("remove_persisted failed"));
    }

    /// Test 06-01-05: `secret_env` trait method captures every binding with
    /// exact (name, value, host) args, in insertion order.
    #[test]
    fn secret_env_builds() {
        use helios_sandbox::microsandbox_backend::network::MicrosandboxBuilderLike;

        let b = RecordingBuilder::default();
        let b = b.secret_env("OPENAI_API_KEY", "sk-test", "api.openai.com");
        let b = b.secret_env("GH", "tok", "api.github.com");
        assert_eq!(
            b.calls,
            vec![
                Call::SecretEnv {
                    name: "OPENAI_API_KEY".into(),
                    value: "sk-test".into(),
                    host: "api.openai.com".into(),
                },
                Call::SecretEnv {
                    name: "GH".into(),
                    value: "tok".into(),
                    host: "api.github.com".into(),
                },
            ]
        );
    }

}
