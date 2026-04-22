//! Test doubles exported behind the `test-util` feature.
//!
//! - [`MockSandbox`] — `VecDeque`-scripted `Sandbox` trait impl (PATTERNS §P4,
//!   mirrors `MockModel` / `MockScratchpadPort`). Each call pops the next
//!   scripted `Vec<SandboxEvent>` and streams it. Scope-bound
//!   `std::sync::Mutex` — never held across `.await` (S4).
//! - Re-exports [`MockScratchpadPort`] + [`ScriptedScratchpadReply`] from
//!   `helios_core::testing` so Phase 4/5 tests have a single import path.
//!
//! Gated via the crate-level `#[cfg(any(test, feature = "test-util"))]` on
//! the module in `lib.rs`. The `test-util` feature forwards
//! `helios-core/testing` so the re-exports resolve for external consumers
//! (Phase 5 engine tests).

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use futures::stream::{self, BoxStream};
use helios_core::error::{HeliosError, HeliosResult, ToolError};
use helios_core::traits::{Sandbox, SandboxCommand, SandboxEvent, SandboxLimits, SnapshotHandle};

// Re-exports so Phase 4 tools + Phase 5 engine consume `MockScratchpadPort`
// from a single crate path. The trait `ScratchpadPort` itself stays in
// helios-core (layering); only test doubles migrate here.
pub use helios_core::testing::{MockScratchpadPort, ScriptedScratchpadReply};

// --- MockSandbox -----------------------------------------------------------

/// Internal mutable state for [`MockSandbox`]. Held behind
/// `Arc<std::sync::Mutex<_>>` so the builder + the trait impl share a single
/// FIFO queue. Never held across `.await` per S4.
struct MockSandboxState {
    /// FIFO of scripted `exec` responses. Each entry is the full sequence of
    /// [`SandboxEvent`]s for one call.
    scripts: VecDeque<Vec<SandboxEvent>>,
    /// Number of times the Sandbox trait method has been invoked — lets
    /// tests assert no-call / single-call / N-call invariants.
    call_count: u32,
    /// The most recent command passed to the Sandbox trait method. `None`
    /// until the first call.
    last_cmd: Option<SandboxCommand>,
    /// The most recent limits struct passed to the Sandbox trait method.
    last_limits: Option<SandboxLimits>,
}

/// `VecDeque`-scripted `Sandbox` test double.
///
/// Construct via [`MockSandbox::builder`] + [`MockSandboxBuilder::push_exec`].
/// Each invocation consumes one scripted turn and streams it back. An empty
/// script queue yields
/// `HeliosError::Tool(ToolError::MemoryError("no scripted response for MockSandbox::exec"))`
/// — same `"no scripted response"` phrase the `MockScratchpadPort` mock uses
/// (`helios-core::testing`), so tests that assert the script-exhausted branch
/// match by substring without caring which mock fired. `ToolError::MemoryError`
/// is an imperfect variant fit but matches the established `MockScratchpadPort`
/// convention; the message is the contract.
#[derive(Clone)]
pub struct MockSandbox {
    inner: Arc<Mutex<MockSandboxState>>,
}

impl std::fmt::Debug for MockSandbox {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let g = self.inner.lock();
        let (scripts_len, calls) = match g {
            Ok(s) => (s.scripts.len(), s.call_count),
            Err(_) => (0, 0),
        };
        f.debug_struct("MockSandbox")
            .field("scripts_remaining", &scripts_len)
            .field("call_count", &calls)
            .finish()
    }
}

impl MockSandbox {
    /// Builder entry.
    #[must_use]
    pub fn builder() -> MockSandboxBuilder {
        MockSandboxBuilder::default()
    }

    /// Number of invocations observed so far.
    ///
    /// # Panics
    ///
    /// Panics if the internal mutex is poisoned — only possible when a prior
    /// call panicked while holding the guard, which is itself a test bug
    /// worth surfacing.
    #[must_use]
    pub fn call_count(&self) -> u32 {
        self.inner
            .lock()
            .expect("MockSandbox mutex poisoned")
            .call_count
    }

    /// Last `SandboxCommand` passed to the Sandbox trait method, if any.
    ///
    /// # Panics
    ///
    /// Panics if the internal mutex is poisoned.
    #[must_use]
    pub fn last_cmd(&self) -> Option<SandboxCommand> {
        self.inner
            .lock()
            .expect("MockSandbox mutex poisoned")
            .last_cmd
            .clone()
    }

    /// Last `SandboxLimits` passed to the Sandbox trait method, if any.
    ///
    /// # Panics
    ///
    /// Panics if the internal mutex is poisoned.
    #[must_use]
    pub fn last_limits(&self) -> Option<SandboxLimits> {
        self.inner
            .lock()
            .expect("MockSandbox mutex poisoned")
            .last_limits
    }
}

/// Builder for [`MockSandbox`]. Push scripted responses in call order.
#[derive(Default)]
pub struct MockSandboxBuilder {
    scripts: VecDeque<Vec<SandboxEvent>>,
}

impl MockSandboxBuilder {
    /// Push one full event sequence for the next invocation.
    #[must_use]
    pub fn push_exec(mut self, events: Vec<SandboxEvent>) -> Self {
        self.scripts.push_back(events);
        self
    }

    /// Finalize into a [`MockSandbox`].
    #[must_use]
    pub fn build(self) -> MockSandbox {
        MockSandbox {
            inner: Arc::new(Mutex::new(MockSandboxState {
                scripts: self.scripts,
                call_count: 0,
                last_cmd: None,
                last_limits: None,
            })),
        }
    }
}

#[async_trait]
impl Sandbox for MockSandbox {
    async fn exec(
        &self,
        cmd: SandboxCommand,
        limits: SandboxLimits,
    ) -> HeliosResult<BoxStream<'static, SandboxEvent>> {
        // S4: scope-bound guard — drop BEFORE returning a Future that awaits.
        let events = {
            let mut g = self.inner.lock().map_err(|e| {
                HeliosError::Tool(ToolError::MemoryError(format!(
                    "MockSandbox mutex poisoned: {e}"
                )))
            })?;
            g.call_count += 1;
            g.last_cmd = Some(cmd);
            g.last_limits = Some(limits);
            g.scripts.pop_front().ok_or_else(|| {
                HeliosError::Tool(ToolError::MemoryError(
                    "no scripted response for MockSandbox::exec".into(),
                ))
            })?
        };
        Ok(Box::pin(stream::iter(events)))
    }

    async fn snapshot(&self) -> HeliosResult<SnapshotHandle> {
        unimplemented!("MockSandbox::snapshot is not needed for Phase 4 tests")
    }

    async fn restore(&self, _handle: &SnapshotHandle) -> HeliosResult<()> {
        unimplemented!("MockSandbox::restore is not needed for Phase 4 tests")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::StreamExt;
    use helios_core::permission::PermissionMode;
    use helios_core::tool::{OutputStream, SessionSnapshot, ToolCtx};
    use helios_core::traits::CancellationToken;

    fn sample_cmd() -> SandboxCommand {
        SandboxCommand {
            cmd: "/bin/sh".into(),
            args: vec!["-c".into(), "echo hi".into()],
            env: vec![],
            cwd: None,
        }
    }

    #[tokio::test]
    async fn test_mock_sandbox_scripts_stream() {
        let mock = MockSandbox::builder()
            .push_exec(vec![
                SandboxEvent::Started,
                SandboxEvent::Line {
                    stream: OutputStream::Stdout,
                    text: "hi".into(),
                },
                SandboxEvent::Finished {
                    exit_code: 0,
                    wall_ms: 42,
                },
            ])
            .build();

        let mut stream = mock
            .exec(sample_cmd(), SandboxLimits::default())
            .await
            .expect("exec ok");

        let mut events = Vec::new();
        while let Some(e) = stream.next().await {
            events.push(e);
        }
        assert_eq!(events.len(), 3, "must see 3 events");
        assert!(matches!(events[0], SandboxEvent::Started));
        assert!(
            matches!(&events[1], SandboxEvent::Line { text, .. } if text == "hi"),
            "expected Line hi, got {:?}",
            events[1]
        );
        assert!(matches!(
            events[2],
            SandboxEvent::Finished {
                exit_code: 0,
                wall_ms: 42
            }
        ));
    }

    #[tokio::test]
    async fn test_mock_sandbox_scripts_exhausted_errors() {
        let mock = MockSandbox::builder().build();
        // BoxStream has no Debug impl so use let-else rather than expect_err.
        let Err(err) = mock.exec(sample_cmd(), SandboxLimits::default()).await else {
            panic!("empty script must error, got Ok");
        };
        match err {
            HeliosError::Tool(ToolError::MemoryError(m)) => {
                assert!(
                    m.contains("no scripted response"),
                    "message must match mock convention, got: {m}"
                );
            },
            other => panic!("expected MemoryError, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn test_mock_sandbox_records_last_cmd() {
        let mock = MockSandbox::builder()
            .push_exec(vec![SandboxEvent::Finished {
                exit_code: 0,
                wall_ms: 0,
            }])
            .build();

        assert_eq!(mock.call_count(), 0, "no calls yet");
        assert!(mock.last_cmd().is_none());

        let cmd = sample_cmd();
        let _ = mock.exec(cmd.clone(), SandboxLimits::default()).await;

        assert_eq!(mock.call_count(), 1, "one call recorded");
        let last = mock.last_cmd().expect("cmd recorded");
        assert_eq!(last.cmd, cmd.cmd);
        assert_eq!(last.args, cmd.args);
    }

    #[tokio::test]
    async fn test_for_test_helper_exports() {
        // Proves `ToolCtx::for_test` is reachable via helios_core directly
        // (it lives in helios_core::tool). Phase 4 tool tests construct
        // test contexts through this path without depending on helios-engine.
        let session = SessionSnapshot {
            id: helios_core::id::SessionId::new(),
            cwd: "/tmp/helios-test".into(),
            permission_mode: PermissionMode::Default,
            depth: 0,
        };
        let ctx = ToolCtx::for_test(session, CancellationToken::new());
        assert!(
            ctx.scratchpad.is_none(),
            "for_test defaults scratchpad=None"
        );
        assert!(ctx.sandbox.is_none(), "for_test defaults sandbox=None");
        assert!(ctx.sink.is_none(), "for_test defaults sink=None");
    }

    #[test]
    fn test_mock_scratchpad_reexport() {
        // Proves the test-util feature's `helios-core/testing` forward
        // actually exposes `MockScratchpadPort` through this module.
        let _: MockScratchpadPort = MockScratchpadPort::builder().build();
    }
}
