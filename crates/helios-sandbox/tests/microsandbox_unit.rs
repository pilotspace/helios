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
}
