//! `PrettyTextSink` — scrollback-safe inline sink aligned with the Helios
//! CLI Design Brief.
//!
//! Uses the brief's gutter / sun-prompt / tree vocabulary in plain text
//! (no cursor-positioning escapes — only color + newlines). When
//! `force_color = false`, ANSI is stripped and the output is pure text
//! (safe for pipes, logs, and `tee` consumers).
//!
//! Glyph palette (kept in sync with `helios-tui` Design Brief):
//! - `⊙` idle user event  - `⊕` streaming assistant
//! - `├─` / `└─` tool-call tree  - `│` continuation
//! - `✓` verify pass  - `✗` verify fail  - `⊘` skip
//! - `·` memory recall  - `◈` consolidated fact

use std::sync::Arc;

use async_trait::async_trait;
use helios_core::event::AgentEvent;
use helios_core::traits::{ApprovalPrompt, ApprovalResponse, EventSink};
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

    /// Render `ev` to a scrollback-safe line (newline-terminated).
    ///
    /// Glyph prefixes mirror the design brief's Radiance-Gutter / Sun-Prompt
    /// vocabulary so inline (`-p`) output reads as a text analogue of the
    /// full TUI. ANSI styling is applied only when `force_color` is true.
    fn render(&self, ev: &AgentEvent) -> String {
        // (glyph, color-tag, label) tuples. The color tag drives
        // owo-colors routing below — kept explicit for readability.
        let (glyph, body): (&str, String) = match ev {
            AgentEvent::UserPrompt { text } => ("⊙", format!("you: {text}")),
            AgentEvent::AssistantMessage(_) => ("⊕", "helios: (message)".to_string()),
            AgentEvent::Stream(_) => ("│ ", "…".to_string()),
            AgentEvent::ToolCall { call } => ("├─", format!("tool {}", call.name)),
            AgentEvent::ToolProgress { .. } => ("│ ", "tool progress".to_string()),
            AgentEvent::ToolResult(r) => {
                if r.is_error {
                    ("└─", "✗ tool error".to_string())
                } else {
                    ("└─", "✓ tool ok".to_string())
                }
            },
            AgentEvent::Recalled { hits, .. } => ("·", format!("recalled {hits} hits")),
            AgentEvent::Consolidated(_) => ("◈", "consolidated".to_string()),
            AgentEvent::AsOfRead { episode_count, .. } => {
                ("·", format!("as_of_read {episode_count} episodes"))
            },
            AgentEvent::PlanStep { summary, .. } => ("├─", format!("plan {summary}")),
            AgentEvent::VerifyResult(r) => {
                if r.passed {
                    ("└─", "✓ verify pass".to_string())
                } else {
                    ("└─", format!("✗ verify fail ({} failed)", r.failed_count))
                }
            },
            AgentEvent::HookFired { .. } => ("·", "hook fired".to_string()),
            AgentEvent::SessionFinished { .. } => ("⊙", "session finished".to_string()),
            AgentEvent::SessionCancelled => ("⊙", "session cancelled".to_string()),
            AgentEvent::SessionError { error } => ("⊙", format!("session error: {error}")),
            AgentEvent::CompactionStarted { trigger } => {
                ("⊙", format!("compacting ({trigger})"))
            },
            AgentEvent::CompactionResumed { lsn } => (
                "⊙",
                format!("resumed at lsn={}:{}", lsn.wall_ms, lsn.counter),
            ),
            AgentEvent::PromptComposed { sources, sizes } => (
                "·",
                format!(
                    "prompt composed: {} sources, {} bytes",
                    sources.len(),
                    sizes.iter().sum::<usize>()
                ),
            ),
        };

        if self.force_color {
            // Amber (truecolor brand #FFA03C) for the glyph, warm-white body.
            // Emit ANSI by hand — no cursor-moves, just SGR color/weight.
            const AMBER: &str = "\x1b[1;38;2;255;160;60m";
            const WARM: &str = "\x1b[0;38;2;236;228;215m";
            const RESET: &str = "\x1b[0m";
            format!("{AMBER}{glyph}{RESET} {WARM}{body}{RESET}\n")
        } else {
            format!("{glyph} {body}\n")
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
        assert!(s.contains("you: hi"), "design-brief vocabulary: {s:?}");
        assert!(s.starts_with('⊙'), "user line leads with sun glyph: {s:?}");
        // Scrollback-safe: no cursor-positioning escapes.
        assert!(
            !s.contains("\x1b[H") && !s.contains("\x1b[A") && !s.contains("\x1b[B"),
            "no cursor-move escapes: {s:?}"
        );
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
