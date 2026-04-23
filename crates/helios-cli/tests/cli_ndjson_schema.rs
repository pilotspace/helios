//! NDJSON envelope schema — insta snapshot across ≥3 `AgentEvent` variants.
//!
//! Wraps `&AgentEvent` in `NdjsonLine` and asserts the flattened JSON keeps
//! `schema_version`, `session_id`, and the variant's `type` tag stable.

use helios_cli::sinks::ndjson::{NdjsonLine, SCHEMA_VERSION};
use helios_core::event::AgentEvent;
use helios_core::id::{HlcStamp, SessionId, ToolCallId};
use helios_core::model::{StopReason, TokenUsage};
use helios_core::tool::ToolCall;

fn fixed_session_id() -> SessionId {
    // Stable SessionId for snapshot reproducibility.
    // Uses `from_str` via the `id_type!` macro's Display/FromStr contract.
    use std::str::FromStr;
    SessionId::from_str("sess_00000000-0000-0000-0000-000000000001")
        .expect("fixed session id parses")
}

fn user_prompt_envelope() -> serde_json::Value {
    let sid = fixed_session_id();
    let ev = AgentEvent::UserPrompt {
        text: "hello".into(),
    };
    let line = NdjsonLine {
        schema_version: SCHEMA_VERSION,
        session_id: sid,
        hlc: None,
        event: &ev,
    };
    serde_json::to_value(&line).expect("serialize")
}

fn tool_call_envelope() -> serde_json::Value {
    let sid = fixed_session_id();
    use std::str::FromStr;
    let call_id = ToolCallId::from_str("toolu_00000000-0000-0000-0000-000000000002")
        .expect("fixed tool call id parses");
    let ev = AgentEvent::ToolCall {
        call: ToolCall {
            id: call_id,
            name: "Bash".into(),
            input: serde_json::json!({ "command": "echo ok" }),
        },
    };
    let line = NdjsonLine {
        schema_version: SCHEMA_VERSION,
        session_id: sid,
        hlc: Some(HlcStamp::from_parts(42, 7, 3)),
        event: &ev,
    };
    serde_json::to_value(&line).expect("serialize")
}

fn session_finished_envelope() -> serde_json::Value {
    let sid = fixed_session_id();
    let ev = AgentEvent::SessionFinished {
        usage: TokenUsage {
            prompt_tokens: 100,
            completion_tokens: 50,
            cache_read_tokens: 0,
            cache_creation_tokens: 0,
        },
    };
    let line = NdjsonLine {
        schema_version: SCHEMA_VERSION,
        session_id: sid,
        hlc: None,
        event: &ev,
    };
    serde_json::to_value(&line).expect("serialize")
}

#[test]
fn user_prompt_envelope_shape() {
    let v = user_prompt_envelope();
    assert_eq!(v["schema_version"], "0.1.0");
    assert_eq!(v["type"], "user_prompt");
    assert_eq!(v["text"], "hello");
    assert!(v.get("hlc").is_none(), "hlc=None must be omitted");
}

#[test]
fn tool_call_envelope_includes_hlc() {
    let v = tool_call_envelope();
    assert_eq!(v["schema_version"], "0.1.0");
    assert_eq!(v["type"], "tool_call");
    assert!(v.get("hlc").is_some(), "hlc=Some must be emitted");
}

#[test]
fn session_finished_has_usage() {
    let v = session_finished_envelope();
    assert_eq!(v["type"], "session_finished");
    assert_eq!(v["usage"]["prompt_tokens"], 100);
    assert_eq!(v["usage"]["completion_tokens"], 50);
}

#[test]
fn stop_reason_enum_still_serializes() {
    // Guard against refactors: StopReason is used in other envelopes.
    // Minimal smoke — if this fails, the AgentEvent shape drifted.
    let j = serde_json::to_string(&StopReason::EndTurn).expect("serialize StopReason");
    assert!(j.contains("end_turn"));
}

#[test]
fn snapshot_three_variants() {
    let snapshot_body = serde_json::json!({
        "user_prompt": user_prompt_envelope(),
        "tool_call": tool_call_envelope(),
        "session_finished": session_finished_envelope(),
    });
    insta::assert_json_snapshot!("envelope", snapshot_body);
}
