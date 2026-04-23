//! `BufferedJsonSink` — collects every emitted [`AgentEvent`] and emits a
//! single final JSON object on [`BufferedJsonSink::finalize`]. Used for the
//! `--output-format json` mode (RESEARCH §4): callers that want the whole
//! session as one parse-once object, not a stream of lines.

use std::sync::Arc;

use async_trait::async_trait;
use helios_core::error::{HeliosError, HeliosResult, ModelError};
use helios_core::event::AgentEvent;
use helios_core::traits::{ApprovalPrompt, ApprovalResponse, EventSink};
use tokio::io::{AsyncWrite, AsyncWriteExt};
use tokio::sync::Mutex;

/// Buffered sink — collects events in memory; emits a single JSON object on
/// [`BufferedJsonSink::finalize`] via an arbitrary `AsyncWrite`.
#[derive(Default)]
pub struct BufferedJsonSink {
    events: Arc<Mutex<Vec<AgentEvent>>>,
}

impl BufferedJsonSink {
    /// Construct a fresh, empty sink.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Flush the collected events as `{"events":[…],"final":null}` via `w`.
    ///
    /// # Errors
    ///
    /// Returns [`HeliosError::Model`] when JSON serialization fails or the
    /// writer returns an error. (`HeliosError::Io` wraps `std::io::Error`;
    /// we deliberately carry the tokio io error's `Display` text to stay
    /// consistent with the Wave-1 figment-error mapping — see 08-00-SUMMARY
    /// D-figment-err-mapping.)
    pub async fn finalize<W>(&self, w: &mut W) -> HeliosResult<()>
    where
        W: AsyncWrite + Unpin + Send + ?Sized,
    {
        let g = self.events.lock().await;
        let payload = serde_json::json!({
            "events": &*g,
            "final": serde_json::Value::Null,
        });
        let bytes = serde_json::to_vec(&payload)
            .map_err(|e| HeliosError::Model(ModelError(format!("buffered finalize: {e}"))))?;
        drop(g);
        w.write_all(&bytes)
            .await
            .map_err(|e| HeliosError::Model(ModelError(format!("buffered write: {e}"))))?;
        w.write_all(b"\n")
            .await
            .map_err(|e| HeliosError::Model(ModelError(format!("buffered write: {e}"))))?;
        w.flush()
            .await
            .map_err(|e| HeliosError::Model(ModelError(format!("buffered flush: {e}"))))?;
        Ok(())
    }

    /// Test accessor: snapshot the currently-buffered event count.
    #[must_use]
    pub async fn len(&self) -> usize {
        self.events.lock().await.len()
    }

    /// Test accessor: `true` when no events have been buffered yet.
    #[must_use]
    pub async fn is_empty(&self) -> bool {
        self.events.lock().await.is_empty()
    }
}

#[async_trait]
impl EventSink for BufferedJsonSink {
    async fn emit(&self, ev: AgentEvent) {
        self.events.lock().await.push(ev);
    }

    async fn ask_user(&self, _prompt: ApprovalPrompt<'_>) -> ApprovalResponse {
        ApprovalResponse::Deny
    }
}

#[cfg(test)]
mod tests {
    use super::BufferedJsonSink;
    use helios_core::event::AgentEvent;
    use helios_core::traits::EventSink;

    #[tokio::test]
    async fn finalize_emits_events_array_in_order() {
        let sink = BufferedJsonSink::new();
        sink.emit(AgentEvent::UserPrompt { text: "a".into() }).await;
        sink.emit(AgentEvent::UserPrompt { text: "b".into() }).await;

        let mut out: Vec<u8> = Vec::new();
        sink.finalize(&mut out).await.expect("finalize");

        let s = String::from_utf8(out).expect("utf8");
        assert!(s.contains("\"events\""));
        assert!(s.contains("\"final\":null"));
        // Order preserved — `a` appears before `b`.
        let idx_a = s.find("\"a\"").expect("a present");
        let idx_b = s.find("\"b\"").expect("b present");
        assert!(idx_a < idx_b, "event order not preserved: {s}");
    }

    #[tokio::test]
    async fn is_empty_tracks_buffer() {
        let sink = BufferedJsonSink::new();
        assert!(sink.is_empty().await);
        sink.emit(AgentEvent::SessionCancelled).await;
        assert!(!sink.is_empty().await);
        assert_eq!(sink.len().await, 1);
    }
}
