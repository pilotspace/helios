//! `PrettyTextSink` — human-readable TTY output via `owo-colors`.
//!
//! When `force_color = false`, emits plain text (ANSI stripped). The
//! dispatcher (`CliRunnerBuilder::build_prompt_context`) decides the flag
//! by consulting `std::io::stdout().is_terminal()`.

use std::sync::Arc;

use async_trait::async_trait;
use helios_core::event::AgentEvent;
use helios_core::traits::{ApprovalPrompt, ApprovalResponse, EventSink};
use owo_colors::OwoColorize;
use tokio::io::{AsyncWrite, AsyncWriteExt, stdout};
use tokio::sync::Mutex;

/// Pretty-text sink. One-line summary per [`AgentEvent`] variant.
pub struct PrettyTextSink {
    force_color: bool,
    out: Arc<Mutex<Box<dyn AsyncWrite + Send + Unpin>>>,
}

impl PrettyTextSink {
    /// Construct a sink targeting `stdout` with `force_color` = whether
    /// the caller detected a TTY.
    #[must_use]
    pub fn new_stdout(force_color: bool) -> Self {
        Self::new_writer(force_color, Box::new(stdout()))
    }

    /// Construct from an arbitrary `AsyncWrite` (tests).
    #[must_use]
    pub fn new_writer(force_color: bool, w: Box<dyn AsyncWrite + Send + Unpin>) -> Self {
        Self {
            force_color,
            out: Arc::new(Mutex::new(w)),
        }
    }

    /// Render `ev` to a single text line (newline-terminated).
    fn render(&self, ev: &AgentEvent) -> String {
        let summary = match ev {
            AgentEvent::UserPrompt { text } => format!("user: {text}"),
            AgentEvent::AssistantMessage(_) => "assistant: (message)".to_string(),
            AgentEvent::Stream(_) => "stream: (delta)".to_string(),
            AgentEvent::ToolCall { call } => format!("tool_call: {}", call.name),
            AgentEvent::ToolProgress { .. } => "tool_progress".to_string(),
            AgentEvent::ToolResult(r) => {
                if r.is_error {
                    "tool_result: error".to_string()
                } else {
                    "tool_result: ok".to_string()
                }
            },
            AgentEvent::Recalled { hits, .. } => format!("recalled: {hits} hits"),
            AgentEvent::Consolidated(_) => "consolidated".to_string(),
            AgentEvent::AsOfRead { episode_count, .. } => {
                format!("as_of_read: {episode_count} episodes")
            },
            AgentEvent::PlanStep { summary, .. } => format!("plan: {summary}"),
            AgentEvent::VerifyResult(r) => {
                if r.passed {
                    "verify: pass".to_string()
                } else {
                    format!("verify: fail ({} failed)", r.failed_count)
                }
            },
            AgentEvent::HookFired { .. } => "hook_fired".to_string(),
            AgentEvent::SessionFinished { .. } => "session_finished".to_string(),
            AgentEvent::SessionCancelled => "session_cancelled".to_string(),
            AgentEvent::SessionError { error } => format!("session_error: {error}"),
            AgentEvent::CompactionStarted { trigger } => {
                format!("compaction_started: {trigger}")
            },
            AgentEvent::CompactionResumed { lsn } => {
                format!("compaction_resumed: lsn={}:{}", lsn.wall_ms, lsn.counter)
            },
        };
        if self.force_color {
            format!("{}\n", summary.cyan())
        } else {
            format!("{summary}\n")
        }
    }
}

#[async_trait]
impl EventSink for PrettyTextSink {
    async fn emit(&self, ev: AgentEvent) {
        let line = self.render(&ev);
        let mut w = self.out.lock().await;
        if let Err(e) = w.write_all(line.as_bytes()).await {
            tracing::warn!(err = %e, "PrettyTextSink: write failed");
            return;
        }
        if let Err(e) = w.flush().await {
            tracing::warn!(err = %e, "PrettyTextSink: flush failed");
        }
    }

    async fn ask_user(&self, _prompt: ApprovalPrompt<'_>) -> ApprovalResponse {
        ApprovalResponse::Deny
    }
}

#[cfg(test)]
mod tests {
    use super::PrettyTextSink;
    use helios_core::event::AgentEvent;
    use helios_core::traits::EventSink;
    use std::sync::Arc;
    use tokio::sync::Mutex;

    struct CaptureWriter {
        buf: Arc<Mutex<Vec<u8>>>,
    }

    impl tokio::io::AsyncWrite for CaptureWriter {
        fn poll_write(
            self: std::pin::Pin<&mut Self>,
            _cx: &mut std::task::Context<'_>,
            src: &[u8],
        ) -> std::task::Poll<std::io::Result<usize>> {
            if let Ok(mut g) = self.buf.try_lock() {
                g.extend_from_slice(src);
                std::task::Poll::Ready(Ok(src.len()))
            } else {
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
    async fn plain_text_when_force_color_false() {
        let buf = Arc::new(Mutex::new(Vec::<u8>::new()));
        let sink = PrettyTextSink::new_writer(
            false,
            Box::new(CaptureWriter {
                buf: Arc::clone(&buf),
            }),
        );
        sink.emit(AgentEvent::UserPrompt { text: "hi".into() })
            .await;
        let g = buf.lock().await;
        let s = String::from_utf8(g.clone()).expect("utf8");
        // No ANSI escape codes.
        assert!(!s.contains("\x1b["), "plain text expected, got: {s:?}");
        assert!(s.contains("user: hi"));
    }

    #[tokio::test]
    async fn ansi_when_force_color_true() {
        let buf = Arc::new(Mutex::new(Vec::<u8>::new()));
        let sink = PrettyTextSink::new_writer(
            true,
            Box::new(CaptureWriter {
                buf: Arc::clone(&buf),
            }),
        );
        sink.emit(AgentEvent::UserPrompt { text: "hi".into() })
            .await;
        let g = buf.lock().await;
        let s = String::from_utf8(g.clone()).expect("utf8");
        assert!(s.contains("\x1b["), "ANSI expected, got: {s:?}");
    }
}
