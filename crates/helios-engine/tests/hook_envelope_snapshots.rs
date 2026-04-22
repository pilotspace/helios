//! Round-trip the 5 hook envelope fixtures through `helios_core::hook::HookEnvelope`
//! serde to ensure field names match the canonical snake_case wire shape.
//!
//! Option A (05-04 deviation): envelope shape is authoritative from
//! `helios-core` — fixtures use snake_case. Literal bit-for-bit claude-code
//! camelCase (original D-14 wording) is relaxed to "shape-compatible,
//! serialized in core's snake_case" per CONTEXT <domain> line 37 ("Not a
//! Claude Code clone"). Drop-in interop deferred to v0.2.0.

use helios_core::hook::HookEnvelope;

#[test]
fn snapshot_pre_tool_use_rewrite() {
    snapshot_file("pre_tool_use_rewrite");
}
#[test]
fn snapshot_post_tool_use_pass_through() {
    snapshot_file("post_tool_use_pass_through");
}
#[test]
fn snapshot_stop_veto() {
    snapshot_file("stop_veto");
}
#[test]
fn snapshot_permission_request() {
    snapshot_file("permission_request");
}
#[test]
fn snapshot_session_start() {
    snapshot_file("session_start");
}

fn snapshot_file(name: &str) {
    let path = format!("tests/fixtures/hooks/{name}.json");
    let raw = std::fs::read_to_string(&path).expect("fixture exists");
    let env: HookEnvelope = serde_json::from_str(&raw).expect("parse envelope");
    insta::assert_json_snapshot!(name, env);
}
