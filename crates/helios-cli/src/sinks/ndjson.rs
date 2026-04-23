//! `NdjsonLine<'a>` envelope wrapper (no `AgentEvent` mutation — see R-5).
//!
//! `AgentEvent` is `#[serde(tag = "type", rename_all = "snake_case")]` without
//! a `schema_version` field (adding one would break every stored-event test in
//! Phase 2). The envelope wraps `&AgentEvent` by reference and uses
//! `#[serde(flatten)]` to merge the event's variant tag + payload into the
//! top-level NDJSON object.
//!
//! The `hlc` field defaults to `None` with `skip_serializing_if = Option::is_none`
//! per R-7 accept-verbatim: `MemoryPort` has no `hlc_now()` today, so adding
//! per-line HLC stamping would require a v0.2.0 trait extension. Envelope
//! callers that DO have an HLC (e.g. `AsOfRead`) can still pass `Some(hlc)`.

use helios_core::event::AgentEvent;
use helios_core::id::{HlcStamp, SessionId};
use serde::Serialize;

/// NDJSON envelope schema version. Every `NdjsonLine` emitted by
/// `helios-cli` carries this tag; consumers (SDKs, TUI, audit pipelines)
/// route on it.
pub const SCHEMA_VERSION: &str = "0.1.0";

/// Top-level NDJSON line wrapping a single [`AgentEvent`] by reference
/// with envelope metadata (`schema_version`, `session_id`, optional `hlc`).
///
/// `#[serde(flatten)]` merges the event's `{"type": "…", …}` into the
/// envelope; the envelope fields come first in the serialized order when the
/// serializer preserves insertion order (true for `serde_json::to_vec` via
/// `Serialize` derive on a struct).
///
/// # Example rendered line
///
/// ```json
/// {"schema_version":"0.1.0","session_id":"sess_…","type":"user_prompt","text":"hi"}
/// ```
#[derive(Debug, Serialize)]
pub struct NdjsonLine<'a> {
    /// Envelope schema version (see [`SCHEMA_VERSION`]).
    pub schema_version: &'static str,
    /// Session identifier the event belongs to.
    pub session_id: SessionId,
    /// Optional HLC stamp (only some `AgentEvent` variants carry their own
    /// HLC; this field is for callers that have a current HLC outside the
    /// event payload, e.g. future `MemoryPort::hlc_now()`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hlc: Option<HlcStamp>,
    /// Reference to the wrapped event. Flattened into the top-level JSON
    /// object — the event's `#[serde(tag = "type")]` discriminator lands as
    /// a sibling of `schema_version` / `session_id`.
    #[serde(flatten)]
    pub event: &'a AgentEvent,
}

#[cfg(test)]
mod tests {
    use super::{NdjsonLine, SCHEMA_VERSION};
    use helios_core::event::AgentEvent;
    use helios_core::id::SessionId;

    #[test]
    fn schema_version_is_stable() {
        assert_eq!(SCHEMA_VERSION, "0.1.0");
    }

    #[test]
    fn envelope_flattens_user_prompt() {
        let sid = SessionId::new();
        let ev = AgentEvent::UserPrompt {
            text: "hi".into(),
        };
        let line = NdjsonLine {
            schema_version: SCHEMA_VERSION,
            session_id: sid,
            hlc: None,
            event: &ev,
        };
        let json = serde_json::to_value(&line).expect("serialize");
        assert_eq!(json["schema_version"], "0.1.0");
        assert_eq!(json["type"], "user_prompt");
        assert_eq!(json["text"], "hi");
        // `hlc: None` must be skipped.
        assert!(json.get("hlc").is_none(), "hlc=None must be omitted");
    }

    #[test]
    fn envelope_omits_hlc_when_none() {
        let sid = SessionId::new();
        let ev = AgentEvent::SessionCancelled;
        let line = NdjsonLine {
            schema_version: SCHEMA_VERSION,
            session_id: sid,
            hlc: None,
            event: &ev,
        };
        let s = serde_json::to_string(&line).expect("to_string");
        assert!(!s.contains("\"hlc\""), "hlc key must be absent: {s}");
    }
}
