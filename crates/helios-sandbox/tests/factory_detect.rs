//! SandboxFactory detection + consent flow tests (Plan 06-02-06..09).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

use tokio::sync::{Mutex, MutexGuard};

/// Serialize factory tests — `DETECT_CACHE` is a process-global `RwLock`,
/// so running the four factory tests in parallel would see each other's
/// cached state. Acquire this async mutex at the top of every test.
/// `tokio::sync::Mutex` is clippy-friendly across `.await` points.
async fn test_lock() -> MutexGuard<'static, ()> {
    static M: OnceLock<Mutex<()>> = OnceLock::new();
    M.get_or_init(|| Mutex::new(())).lock().await
}

use async_trait::async_trait;
use futures::StreamExt;
use futures::stream::BoxStream;
use helios_core::error::HeliosResult;
use helios_core::tool::OutputStream;
use helios_core::traits::{Sandbox, SandboxCommand, SandboxEvent, SandboxLimits, SnapshotHandle};
use helios_sandbox::{
    AlwaysAllow, AlwaysDeny, HostExecConfig, HostExecSandbox, SandboxError, SandboxFactory,
    SandboxUnavailable,
};
use tokio_stream::wrappers::ReceiverStream;

/// Test-only `impl Sandbox` that tags its stream with a sentinel string
/// so tests can observe which ctor the factory picked.
struct TaggedSandbox {
    tag: &'static str,
}

#[async_trait]
impl Sandbox for TaggedSandbox {
    async fn exec(
        &self,
        _cmd: SandboxCommand,
        _limits: SandboxLimits,
    ) -> HeliosResult<BoxStream<'static, SandboxEvent>> {
        let tag = self.tag.to_string();
        let (tx, rx) = tokio::sync::mpsc::channel::<SandboxEvent>(4);
        tokio::spawn(async move {
            let _ = tx.send(SandboxEvent::Started).await;
            let _ = tx
                .send(SandboxEvent::Line {
                    stream: OutputStream::Stdout,
                    text: tag,
                })
                .await;
            let _ = tx
                .send(SandboxEvent::Finished {
                    exit_code: 0,
                    wall_ms: 0,
                })
                .await;
        });
        Ok(Box::pin(ReceiverStream::new(rx)))
    }

    async fn snapshot(&self) -> HeliosResult<SnapshotHandle> {
        Ok(SnapshotHandle("noop".into()))
    }

    async fn restore(&self, _h: &SnapshotHandle) -> HeliosResult<()> {
        Ok(())
    }
}

fn default_cmd() -> SandboxCommand {
    SandboxCommand {
        cmd: "noop".into(),
        args: Vec::new(),
        env: Vec::new(),
        cwd: None,
    }
}

mod factory {
    use super::{
        Arc, AtomicUsize, HostExecConfig, HostExecSandbox, Ordering, OutputStream, Sandbox,
        SandboxError, SandboxEvent, SandboxFactory, SandboxUnavailable, StreamExt, TaggedSandbox,
        default_cmd,
    };

    async fn first_line(sb: Box<dyn Sandbox>) -> String {
        let stream = sb
            .exec(default_cmd(), helios_core::traits::SandboxLimits::default())
            .await
            .expect("exec");
        let mut s = stream;
        while let Some(ev) = s.next().await {
            if let SandboxEvent::Line { stream, text } = ev
                && stream == OutputStream::Stdout
            {
                return text;
            }
        }
        panic!("no line event emitted")
    }

    #[tokio::test]
    async fn detect_ok_returns_microsandbox() {
        let _g = super::test_lock().await;
        SandboxFactory::reset_detect_cache();
        let sb = SandboxFactory::detect_with_probe(
            &super::AlwaysDeny,
            || async { Ok(()) },
            || async {
                Ok(Box::new(TaggedSandbox {
                    tag: "microsandbox",
                }) as Box<dyn Sandbox>)
            },
            |_reason| async { unreachable!("hostexec ctor must not fire on Ok probe") },
        )
        .await
        .expect("factory ok");

        let line = first_line(sb).await;
        assert_eq!(line, "microsandbox");
    }

    #[tokio::test]
    #[tracing_test::traced_test]
    async fn detect_fail_allow_returns_hostexec() {
        let _g = super::test_lock().await;
        SandboxFactory::reset_detect_cache();
        let sb = SandboxFactory::detect_with_probe(
            &super::AlwaysAllow,
            || async {
                Err(SandboxUnavailable::new(
                    "not-linux-or-apple-silicon",
                    "windows",
                    None,
                ))
            },
            || async { unreachable!("microsandbox ctor must not fire on Err probe") },
            |reason| async move {
                let hs = HostExecSandbox::new(HostExecConfig::default(), reason.reason)?;
                Ok(Box::new(hs) as Box<dyn Sandbox>)
            },
        )
        .await
        .expect("factory ok");

        drop(sb);
        assert!(
            logs_contain("HostExecSandbox active"),
            "WARN template not captured"
        );
        assert!(
            logs_contain("not-linux-or-apple-silicon"),
            "reason not propagated into WARN"
        );
    }

    #[tokio::test]
    async fn detect_fail_deny_returns_error() {
        let _g = super::test_lock().await;
        SandboxFactory::reset_detect_cache();
        let hostexec_calls = Arc::new(AtomicUsize::new(0));
        let hostexec_calls_c = Arc::clone(&hostexec_calls);

        let res = SandboxFactory::detect_with_probe(
            &super::AlwaysDeny,
            || async {
                Err(SandboxUnavailable::new(
                    "kvm-unavailable",
                    "linux-x86_64",
                    Some(false),
                ))
            },
            || async { unreachable!("microsandbox ctor must not fire on Err probe") },
            move |_reason| {
                let c = Arc::clone(&hostexec_calls_c);
                async move {
                    c.fetch_add(1, Ordering::SeqCst);
                    Err(SandboxError::UserDeniedBypass)
                }
            },
        )
        .await;

        assert!(matches!(res, Err(SandboxError::UserDeniedBypass)));
        assert_eq!(
            hostexec_calls.load(Ordering::SeqCst),
            0,
            "hostexec ctor fired on denial"
        );
    }

    #[tokio::test]
    async fn detect_cache_short_circuits() {
        let _g = super::test_lock().await;
        SandboxFactory::reset_detect_cache();
        let probe_count = Arc::new(AtomicUsize::new(0));

        let pc1 = Arc::clone(&probe_count);
        let _ = SandboxFactory::detect_with_probe(
            &super::AlwaysDeny,
            move || {
                let pc = Arc::clone(&pc1);
                async move {
                    pc.fetch_add(1, Ordering::SeqCst);
                    Ok(())
                }
            },
            || async {
                Ok(Box::new(TaggedSandbox {
                    tag: "microsandbox",
                }) as Box<dyn Sandbox>)
            },
            |_r| async { unreachable!() },
        )
        .await
        .expect("first call");

        let t0 = std::time::Instant::now();
        let pc2 = Arc::clone(&probe_count);
        let _ = SandboxFactory::detect_with_probe(
            &super::AlwaysDeny,
            move || {
                let pc = Arc::clone(&pc2);
                async move {
                    pc.fetch_add(1, Ordering::SeqCst);
                    Ok(())
                }
            },
            || async {
                Ok(Box::new(TaggedSandbox {
                    tag: "microsandbox",
                }) as Box<dyn Sandbox>)
            },
            |_r| async { unreachable!() },
        )
        .await
        .expect("second call");
        let warm_elapsed = t0.elapsed();

        assert_eq!(
            probe_count.load(Ordering::SeqCst),
            1,
            "probe polled twice — cache missed"
        );
        assert!(
            warm_elapsed < std::time::Duration::from_millis(50),
            "warm call too slow: {warm_elapsed:?}"
        );
    }
}
