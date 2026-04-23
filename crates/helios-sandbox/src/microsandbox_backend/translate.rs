//! `ExecEvent` → `SandboxEvent` translator.
//!
//! This module bridges the upstream `microsandbox::ExecEvent` stream (the
//! output of `Sandbox::exec_stream[_with]`) into our canonical
//! [`helios_core::traits::SandboxEvent`] shape consumed by the agent loop.
//!
//! # Responsibilities
//!
//! - Split `Stdout` / `Stderr` byte chunks on `\n` boundaries, emitting one
//!   [`SandboxEvent::Line`] per complete line.
//! - Buffer partial trailing bytes across chunks; flush any residual buffer
//!   when `Exited { code }` arrives, BEFORE emitting the terminator.
//! - Translate `Exited { code }` to [`SandboxEvent::Finished`] with the
//!   wall-clock elapsed since `start` (tracked by the caller).
//! - Silently ignore unknown / non-data `ExecEvent` variants via the
//!   `_ => {}` default arm (the SDK's own `Started { pid }` falls here —
//!   we synthesize our own [`SandboxEvent::Started`] outside the drain).
//!
//! # Seam design
//!
//! [`HandleRx`] is a trait over `&mut self async fn recv() -> Option<ExecEvent>`
//! so unit tests can feed a queued sequence without booting a real microVM.
//! The upstream [`microsandbox::ExecHandle`] satisfies this shape (its own
//! `recv` signature matches) via the blanket `impl` below.
//!
//! TODO(microsandbox-upstream-beta: 0.3): enumerate `ExecEvent` variants once
//! upstream stabilizes. Current variants (0.3.14): `Started { pid }`,
//! `Stdout(Bytes)`, `Stderr(Bytes)`, `Exited { code }`.

use async_trait::async_trait;
use helios_core::tool::OutputStream;
use helios_core::traits::SandboxEvent;
use microsandbox::ExecEvent;
use tokio::sync::mpsc;
use tokio::time::Instant;

/// Async-recv seam over an `ExecHandle`-like object.
///
/// Implemented for the real upstream [`microsandbox::ExecHandle`] via the
/// blanket `impl` below; unit tests in `tests/microsandbox_unit.rs` supply a
/// `FakeHandle` backed by a `VecDeque<ExecEvent>`.
#[async_trait]
pub trait HandleRx: Send {
    /// Receive the next exec event, or `None` when the stream has ended.
    async fn recv(&mut self) -> Option<ExecEvent>;
}

#[async_trait]
impl HandleRx for microsandbox::ExecHandle {
    async fn recv(&mut self) -> Option<ExecEvent> {
        microsandbox::ExecHandle::recv(self).await
    }
}

/// Outcome of a [`drain_handle`] run — used by the `Sandbox::exec` trait
/// impl (06-01-03) to decide whether to synthesize a `Finished { exit=-1 }`
/// terminator or trust the one already emitted by this function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrainOutcome {
    /// `ExecEvent::Exited` was observed — `SandboxEvent::Finished` was emitted.
    Exited,
    /// Handle's `recv` returned `None` without ever yielding `Exited`.
    /// Caller should emit a synthetic `Finished { -1, .. }` terminator.
    StreamEnded,
    /// mpsc channel closed mid-drain (receiver dropped). Caller gives up.
    ChannelClosed,
}

/// Drain an `ExecHandle`-like into an `mpsc::Sender<SandboxEvent>`.
///
/// `start` is the [`Instant`] the caller captured just before spawning the
/// drain task — used to compute `wall_ms` on `Finished`.
///
/// # Errors / panics
///
/// Never panics. Returns `DrainOutcome::ChannelClosed` if the mpsc send path
/// errors; returns `DrainOutcome::StreamEnded` if the handle returns `None`
/// before an `Exited` event; otherwise `DrainOutcome::Exited`.
pub async fn drain_handle<H: HandleRx + ?Sized>(
    handle: &mut H,
    tx: &mpsc::Sender<SandboxEvent>,
    start: Instant,
) -> DrainOutcome {
    let mut stdout_tail: Vec<u8> = Vec::new();
    let mut stderr_tail: Vec<u8> = Vec::new();

    while let Some(ev) = handle.recv().await {
        // Wildcard arm (at end) is intentional: upstream `ExecEvent` is
        // non-exhaustive and the translator must silently ignore any future
        // non-data variants (D-33 forward-compat; RESEARCH §3.5 gotcha #5).
        #[allow(
            clippy::wildcard_enum_match_arm,
            clippy::match_wildcard_for_single_variants
        )]
        match ev {
            ExecEvent::Stdout(bytes) => {
                for line in split_lines(&bytes, &mut stdout_tail) {
                    if tx
                        .send(SandboxEvent::Line {
                            stream: OutputStream::Stdout,
                            text: line,
                        })
                        .await
                        .is_err()
                    {
                        return DrainOutcome::ChannelClosed;
                    }
                }
            },
            ExecEvent::Stderr(bytes) => {
                for line in split_lines(&bytes, &mut stderr_tail) {
                    if tx
                        .send(SandboxEvent::Line {
                            stream: OutputStream::Stderr,
                            text: line,
                        })
                        .await
                        .is_err()
                    {
                        return DrainOutcome::ChannelClosed;
                    }
                }
            },
            ExecEvent::Exited { code } => {
                // Flush residual partial lines before terminator.
                if !stdout_tail.is_empty() {
                    let text = String::from_utf8_lossy(&stdout_tail).into_owned();
                    if tx
                        .send(SandboxEvent::Line {
                            stream: OutputStream::Stdout,
                            text,
                        })
                        .await
                        .is_err()
                    {
                        return DrainOutcome::ChannelClosed;
                    }
                    stdout_tail.clear();
                }
                if !stderr_tail.is_empty() {
                    let text = String::from_utf8_lossy(&stderr_tail).into_owned();
                    if tx
                        .send(SandboxEvent::Line {
                            stream: OutputStream::Stderr,
                            text,
                        })
                        .await
                        .is_err()
                    {
                        return DrainOutcome::ChannelClosed;
                    }
                    stderr_tail.clear();
                }
                let wall_ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
                if tx
                    .send(SandboxEvent::Finished {
                        exit_code: code,
                        wall_ms,
                    })
                    .await
                    .is_err()
                {
                    return DrainOutcome::ChannelClosed;
                }
                return DrainOutcome::Exited;
            },
            // TODO(microsandbox-upstream-beta: 0.3): enumerate ExecEvent
            // variants once upstream stabilizes. `Started { pid }` and any
            // future non-data variants fall here — drain continues.
            _ => {
                tracing::debug!("unknown or non-data ExecEvent variant — ignored");
            },
        }
    }

    DrainOutcome::StreamEnded
}

/// Append `buf` into `tail`, split on `\n`, return complete (lossy-UTF-8)
/// lines, keep any residual partial line in `tail`.
pub(crate) fn split_lines(buf: &[u8], tail: &mut Vec<u8>) -> Vec<String> {
    tail.extend_from_slice(buf);
    let mut out = Vec::new();
    // Split off complete lines — find each `\n` and take everything before it.
    loop {
        let Some(nl) = tail.iter().position(|b| *b == b'\n') else {
            break;
        };
        // Drain `[0..=nl]`, strip the trailing `\n`, push as a line.
        let line_bytes: Vec<u8> = tail.drain(..=nl).collect();
        // Strip optional `\r` before `\n` for Windows-style CRLF robustness.
        let stripped = match line_bytes.split_last() {
            Some((_nl, rest)) => match rest.split_last() {
                Some((&b'\r', body)) => body,
                _ => rest,
            },
            None => &line_bytes[..],
        };
        out.push(String::from_utf8_lossy(stripped).into_owned());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::split_lines;

    #[test]
    fn split_lines_multiple_newlines() {
        let mut tail = Vec::new();
        let lines = split_lines(b"a\nb\nc\n", &mut tail);
        assert_eq!(
            lines,
            vec!["a".to_string(), "b".to_string(), "c".to_string()]
        );
        assert!(tail.is_empty());
    }

    #[test]
    fn split_lines_retains_partial_line() {
        let mut tail = Vec::new();
        let lines = split_lines(b"hello", &mut tail);
        assert!(lines.is_empty());
        assert_eq!(tail, b"hello");
    }

    #[test]
    fn split_lines_crlf_stripped() {
        let mut tail = Vec::new();
        let lines = split_lines(b"ok\r\n", &mut tail);
        assert_eq!(lines, vec!["ok".to_string()]);
    }
}
