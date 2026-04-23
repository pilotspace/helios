//! `StreamJsonSink` — NDJSON-per-line stream sink serialized via
//! `tokio::sync::Mutex<Box<dyn AsyncWrite + Send + Unpin>>`.
//!
//! Per RESEARCH §4: the mutex prevents interleaved partial writes when the
//! engine emits events from multiple dispatch tasks (`dispatch_parallel`).
//! JSON serialization failures log at WARN and drop the line per R-6
//! (`EventSink::emit` returns `()` — there's no error channel to propagate on).

use std::sync::Arc;

use async_trait::async_trait;
use helios_core::event::AgentEvent;
use helios_core::id::SessionId;
use helios_core::traits::{ApprovalPrompt, ApprovalResponse, EventSink};
use tokio::io::{AsyncWrite, AsyncWriteExt, stdout};
use tokio::sync::Mutex;

use crate::sinks::ndjson::{NdjsonLine, SCHEMA_VERSION};

/// NDJSON sink that writes one [`NdjsonLine`] per emitted [`AgentEvent`].
///
/// Construction is either [`StreamJsonSink::new_stdout`] (production path)
/// or [`StreamJsonSink::new_writer`] (tests — injectable writer).
pub struct StreamJsonSink {
    sid: SessionId,
    out: Arc<Mutex<Box<dyn AsyncWrite + Send + Unpin>>>,
}

impl StreamJsonSink {
    /// Construct a sink writing to tokio's async stdout.
    #[must_use]
    pub fn new_stdout(sid: SessionId) -> Self {
        Self::new_writer(sid, Box::new(stdout()))
    }

    /// Construct from an arbitrary `AsyncWrite` (tests pipe `Vec<u8>`).
    #[must_use]
    pub fn new_writer(sid: SessionId, w: Box<dyn AsyncWrite + Send + Unpin>) -> Self {
        Self {
            sid,
            out: Arc::new(Mutex::new(w)),
        }
    }
}

#[async_trait]
impl EventSink for StreamJsonSink {
    async fn emit(&self, ev: AgentEvent) {
        let line = NdjsonLine {
            schema_version: SCHEMA_VERSION,
            session_id: self.sid,
            hlc: None,
            event: &ev,
        };
        let mut buf = match serde_json::to_vec(&line) {
            Ok(b) => b,
            Err(e) => {
                tracing::warn!(err = %e, "StreamJsonSink: JSON serialize failed, dropping line");
                return;
            },
        };
        buf.push(b'\n');
        let mut w = self.out.lock().await;
        if let Err(e) = w.write_all(&buf).await {
            tracing::warn!(err = %e, "StreamJsonSink: write_all failed");
            return;
        }
        if let Err(e) = w.flush().await {
            tracing::warn!(err = %e, "StreamJsonSink: flush failed");
        }
    }

    /// Non-interactive NDJSON sink — deny every approval prompt.
    async fn ask_user(&self, _prompt: ApprovalPrompt<'_>) -> ApprovalResponse {
        ApprovalResponse::Deny
    }
}

#[cfg(test)]
mod tests {
    use super::StreamJsonSink;
    use helios_core::event::AgentEvent;
    use helios_core::id::SessionId;
    use helios_core::traits::EventSink;
    use std::sync::Arc;
    use tokio::sync::Mutex;

    /// Test writer that captures bytes into a shared `Vec<u8>`.
    struct CaptureWriter {
        buf: Arc<Mutex<Vec<u8>>>,
    }

    impl tokio::io::AsyncWrite for CaptureWriter {
        fn poll_write(
            self: std::pin::Pin<&mut Self>,
            _cx: &mut std::task::Context<'_>,
            src: &[u8],
        ) -> std::task::Poll<std::io::Result<usize>> {
            // Best-effort capture — use try_lock to avoid blocking the poll.
            if let Ok(mut g) = self.buf.try_lock() {
                g.extend_from_slice(src);
                std::task::Poll::Ready(Ok(src.len()))
            } else {
                // Mutex contended — defer.
                std::task::Poll::Ready(Ok(0))
            }
        }

        fn poll_flush(
            self: std::pin::Pin<&mut Self>,
            _cx: &mut std::task::Context<'_>,
        ) -> std::task::Poll<std::io::Result<()>> {
            std::task::Poll::Ready(Ok(()))
        }

        fn poll_shutdown(
            self: std::pin::Pin<&mut Self>,
            _cx: &mut std::task::Context<'_>,
        ) -> std::task::Poll<std::io::Result<()>> {
            std::task::Poll::Ready(Ok(()))
        }
    }

    #[tokio::test]
    async fn writes_one_line_per_event() {
        let buf = Arc::new(Mutex::new(Vec::<u8>::new()));
        let writer = CaptureWriter {
            buf: Arc::clone(&buf),
        };
        let sink = StreamJsonSink::new_writer(SessionId::new(), Box::new(writer));
        sink.emit(AgentEvent::UserPrompt { text: "hi".into() })
            .await;
        sink.emit(AgentEvent::SessionCancelled).await;

        let g = buf.lock().await;
        let s = String::from_utf8(g.clone()).expect("utf8");
        let lines: Vec<&str> = s.lines().collect();
        assert_eq!(lines.len(), 2, "two lines expected, got: {s:?}");
        assert!(lines[0].contains("\"schema_version\":\"0.1.0\""));
        assert!(lines[0].contains("\"type\":\"user_prompt\""));
        assert!(lines[1].contains("\"type\":\"session_cancelled\""));
    }
}
