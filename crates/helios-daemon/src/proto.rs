//! Wire protocol for the helios-daemon Unix-socket IPC.
//!
//! Messages are framed as newline-delimited JSON (NDJSON / JSON-lines).
//! Each line is a complete [`DaemonMessage`] serialized with `serde_json`.
//!
//! ## Framing
//!
//! ```text
//! <json-object>\n
//! <json-object>\n
//! ```
//!
//! Both directions use the same [`DaemonMessage`] envelope; the inner
//! payload discriminates via `#[serde(tag = "type")]`.

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Core message envelope
// ---------------------------------------------------------------------------

/// Top-level wire message exchanged over the daemon socket.
///
/// Both client→daemon and daemon→client directions use this type.
/// The `"type"` discriminant is used for routing on both ends.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DaemonMessage {
    // ---- Connectivity ---------------------------------------------------------
    /// Liveness probe from client.
    Ping {
        /// Echo token returned unchanged in [`DaemonMessage::Pong`].
        nonce: u64,
    },
    /// Liveness acknowledgement from daemon.
    Pong {
        /// Echoed nonce from the originating `Ping`.
        nonce: u64,
    },

    // ---- Lifecycle ------------------------------------------------------------
    /// Client requests daemon to shut down gracefully.
    Shutdown,
    /// Daemon reports its current status.
    StatusReport {
        /// Daemon operational status.
        status: DaemonStatus,
        /// Daemon version string (semver).
        version: String,
    },

    // ---- Schedule events ------------------------------------------------------
    /// A scheduled task fired.
    ScheduleEvent {
        /// Task identifier.
        task_id: String,
        /// Prompt that was executed.
        prompt: String,
        /// Unix ms timestamp of fire.
        fired_at: i64,
    },
    /// Result from a schedule task execution.
    ScheduleResult {
        /// Task identifier.
        task_id: String,
        /// Outcome of the run.
        outcome: TaskOutcome,
        /// Optional result summary.
        summary: Option<String>,
    },

    // ---- Telegram events ------------------------------------------------------
    /// Inbound Telegram message forwarded to the client.
    TelegramEvent {
        /// Telegram message ID.
        message_id: i64,
        /// Sender's Telegram user ID.
        from_user_id: i64,
        /// Message text.
        text: String,
        /// Unix ms timestamp.
        received_at: i64,
    },
    /// Outbound notification to send via Telegram.
    TelegramNotify {
        /// Markdown-formatted message body.
        text: String,
        /// Optional inline keyboard (Approve/Deny).
        keyboard: Option<Vec<InlineButton>>,
    },

    // ---- Sync events ----------------------------------------------------------
    /// Cloud sync operation started.
    SyncEvent {
        /// Sync operation kind.
        kind: SyncKind,
        /// Unix ms when started.
        started_at: i64,
    },
    /// Sync operation result.
    SyncResult {
        /// Sync operation kind.
        kind: SyncKind,
        /// Whether the operation succeeded.
        success: bool,
        /// Optional error description.
        error: Option<String>,
    },

    // ---- Error ----------------------------------------------------------------
    /// Protocol-level error (e.g., unknown message type, parse failure).
    ProtocolError {
        /// Human-readable description.
        message: String,
    },
}

// ---------------------------------------------------------------------------
// Supporting types
// ---------------------------------------------------------------------------

/// Daemon operational status.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DaemonStatus {
    /// Daemon is running and healthy.
    Online,
    /// Daemon is performing startup operations.
    Starting,
    /// Daemon is unreachable or not running.
    Offline,
}

/// Outcome of a scheduled task execution.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TaskOutcome {
    /// Task completed successfully.
    Success,
    /// Task failed.
    Failed,
    /// Task was cancelled before completing.
    Cancelled,
}

/// Inline keyboard button for Telegram approval flows.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct InlineButton {
    /// Button label text.
    pub text: String,
    /// Callback data sent to `answerCallbackQuery`.
    pub callback_data: String,
}

/// Cloud sync operation kinds.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SyncKind {
    /// Pushing local commits to remote.
    Push,
    /// Pulling remote commits to local.
    Pull,
    /// Initial repository initialization.
    Init,
}

// ---------------------------------------------------------------------------
// Framing helpers
// ---------------------------------------------------------------------------

/// Encode a [`DaemonMessage`] as a JSON-lines frame (JSON + `\n`).
///
/// # Errors
///
/// Returns [`serde_json::Error`] if serialization fails (practically
/// unreachable for well-formed types).
pub fn encode(msg: &DaemonMessage) -> Result<Vec<u8>, serde_json::Error> {
    let mut bytes = serde_json::to_vec(msg)?;
    bytes.push(b'\n');
    Ok(bytes)
}

/// Decode a single JSON-lines frame (one line of bytes, no trailing `\n`).
///
/// # Errors
///
/// Returns [`serde_json::Error`] on malformed JSON or unknown `type` tag.
pub fn decode(line: &[u8]) -> Result<DaemonMessage, serde_json::Error> {
    serde_json::from_slice(line)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// Ping/Pong round-trips through encode/decode correctly.
    #[test]
    fn test_ping_pong_roundtrip() {
        let msg = DaemonMessage::Ping { nonce: 42 };
        let encoded = encode(&msg).expect("encode should succeed");
        assert!(encoded.ends_with(b"\n"), "frame must end with newline");

        // Decode without the trailing newline.
        let decoded = decode(&encoded[..encoded.len() - 1]).expect("decode should succeed");
        assert_eq!(decoded, msg, "decoded must match original");

        let pong = DaemonMessage::Pong { nonce: 42 };
        let encoded_pong = encode(&pong).expect("encode pong");
        let decoded_pong = decode(&encoded_pong[..encoded_pong.len() - 1]).expect("decode pong");
        assert_eq!(decoded_pong, pong);
    }

    /// ScheduleEvent serializes with correct `type` discriminant.
    #[test]
    fn test_schedule_event_type_tag() {
        let msg = DaemonMessage::ScheduleEvent {
            task_id: "task-1".to_string(),
            prompt: "run tests".to_string(),
            fired_at: 1_000_000,
        };
        let json = serde_json::to_string(&msg).expect("serialize");
        assert!(
            json.contains("\"type\":\"schedule_event\""),
            "type discriminant must be 'schedule_event', got: {json}"
        );
        assert!(json.contains("task-1"));
    }

    /// ProtocolError decodes unknown type tag gracefully via decode().
    #[test]
    fn test_decode_invalid_type_returns_error() {
        let bad = br#"{"type":"unknown_future_type","field":"x"}"#;
        let result = decode(bad);
        assert!(
            result.is_err(),
            "unknown type tag should return a decode error"
        );
    }

    /// StatusReport with DaemonStatus::Online roundtrips.
    #[test]
    fn test_status_report_roundtrip() {
        let msg = DaemonMessage::StatusReport {
            status: DaemonStatus::Online,
            version: "0.1.0".to_string(),
        };
        let encoded = encode(&msg).expect("encode");
        let decoded = decode(&encoded[..encoded.len() - 1]).expect("decode");
        assert_eq!(decoded, msg);
    }

    /// All DaemonStatus variants serialize to snake_case strings.
    #[test]
    fn test_daemon_status_serialization() {
        let online = serde_json::to_string(&DaemonStatus::Online).expect("online");
        assert_eq!(online, "\"online\"");
        let starting = serde_json::to_string(&DaemonStatus::Starting).expect("starting");
        assert_eq!(starting, "\"starting\"");
        let offline = serde_json::to_string(&DaemonStatus::Offline).expect("offline");
        assert_eq!(offline, "\"offline\"");
    }

    /// InlineButton serializes fields correctly.
    #[test]
    fn test_inline_button_serde() {
        let btn = InlineButton {
            text: "Approve".to_string(),
            callback_data: "approve:task-1".to_string(),
        };
        let json = serde_json::to_string(&btn).expect("serialize");
        assert!(json.contains("\"text\":\"Approve\""));
        assert!(json.contains("\"callback_data\":\"approve:task-1\""));
    }
}
