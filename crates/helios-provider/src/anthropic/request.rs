#![allow(clippy::collapsible_if, clippy::match_same_arms)]
//! D-02 + D-12 — build Anthropic Messages request body from a [`ModelRequest`].
//!
//! Maps the helios [`ModelRequest`] envelope to the Anthropic `/v1/messages`
//! JSON body:
//!
//! ```json
//! {
//!   "model": "claude-opus-4-7",
//!   "max_tokens": 4096,
//!   "stream": true,
//!   "system": [{ "type": "text", "text": "...", "cache_control": {"type":"ephemeral"} }],
//!   "messages": [ ... ],
//!   "tools":   [ ... ]
//! }
//! ```
//!
//! - **D-02 `cache_control`** — stamped on the terminal system block and the
//!   terminal tool block per [`CacheControlPolicy`]. The LAST element of each
//!   array gets the marker (Anthropic caches the prefix up to and including
//!   the marker).
//! - **D-12 `tools`** — direct passthrough via [`translate_tools`].

use helios_core::model::{ContentBlock, Message, ModelRequest, Role};
use serde_json::{Map, Value, json};

use crate::anthropic::config::CacheControlPolicy;
use crate::anthropic::tool_translate::translate_tools;

/// Default `max_tokens` when [`ModelRequest::max_tokens`] is `None`.
const DEFAULT_MAX_TOKENS: u32 = 4096;

/// Build the Anthropic Messages request JSON body from a [`ModelRequest`].
///
/// # D-02 `cache_control` stamping
///
/// | Policy | System block | Terminal tool block |
/// |--------|--------------|---------------------|
/// | [`CacheControlPolicy::Off`]              | none | none |
/// | [`CacheControlPolicy::OnSystem`]         | stamped | none |
/// | [`CacheControlPolicy::OnSystemAndTools`] | stamped | stamped |
///
/// An empty `system` string produces zero `system` blocks (no marker
/// emitted — prevents shipping an empty cache-prefix). An empty tools
/// array emits no `tools` field (matches Anthropic's "absent == no tools"
/// semantics).
#[must_use]
pub fn build_request_body(
    req: &ModelRequest,
    model_id: &str,
    cache_control: CacheControlPolicy,
) -> Value {
    let system = build_system_blocks(&req.system, cache_control);
    let messages = build_messages(&req.messages);
    let mut tools = translate_tools(&req.tools);
    stamp_tool_cache_control(&mut tools, cache_control);

    let mut body: Map<String, Value> = Map::new();
    body.insert("model".into(), Value::String(model_id.to_owned()));
    body.insert(
        "max_tokens".into(),
        Value::from(req.max_tokens.unwrap_or(DEFAULT_MAX_TOKENS)),
    );
    body.insert("stream".into(), Value::Bool(true));

    if !system.is_empty() {
        body.insert("system".into(), Value::Array(system));
    }
    body.insert("messages".into(), Value::Array(messages));

    // Only emit `tools` when the caller actually supplied any — Anthropic
    // rejects an empty array with a 400 on some model revisions.
    if let Some(arr) = tools.as_array() {
        if !arr.is_empty() {
            body.insert("tools".into(), tools);
        }
    }

    Value::Object(body)
}

/// Build the `system` array. Empty prompt → empty vec (no system block).
///
/// D-02: stamps `cache_control: {type: "ephemeral"}` on the terminal system
/// block when `policy` is `OnSystem` or `OnSystemAndTools`.
fn build_system_blocks(system_text: &str, policy: CacheControlPolicy) -> Vec<Value> {
    if system_text.is_empty() {
        return Vec::new();
    }
    let mut block = json!({ "type": "text", "text": system_text });
    if matches!(
        policy,
        CacheControlPolicy::OnSystem | CacheControlPolicy::OnSystemAndTools
    ) {
        if let Some(obj) = block.as_object_mut() {
            obj.insert("cache_control".into(), json!({ "type": "ephemeral" }));
        }
    }
    vec![block]
}

/// Stamp `cache_control` on the terminal tool block per D-02 when the policy
/// is `OnSystemAndTools`. All other policies leave tools untouched.
fn stamp_tool_cache_control(tools: &mut Value, policy: CacheControlPolicy) {
    if !matches!(policy, CacheControlPolicy::OnSystemAndTools) {
        return;
    }
    if let Some(arr) = tools.as_array_mut() {
        if let Some(last) = arr.last_mut() {
            if let Some(obj) = last.as_object_mut() {
                obj.insert("cache_control".into(), json!({ "type": "ephemeral" }));
            }
        }
    }
}

fn build_messages(messages: &[Message]) -> Vec<Value> {
    messages.iter().map(translate_message).collect()
}

fn translate_message(m: &Message) -> Value {
    let role = match m.role {
        Role::User => "user",
        Role::Assistant => "assistant",
        // Anthropic lacks top-level System + Tool roles in `messages[]`
        // (system is a separate top-level field; tool-result rides inside
        // a user message as a `tool_result` content block, which the engine
        // assembles). We fall back to "user" here; engines produce already-
        // shaped `messages` so this branch only fires on misuse.
        Role::System | Role::Tool => "user",
    };
    let content: Vec<Value> = m.content.iter().map(translate_content_block).collect();
    json!({ "role": role, "content": content })
}

fn translate_content_block(b: &ContentBlock) -> Value {
    match b {
        ContentBlock::Text { text } => json!({ "type": "text", "text": text }),
        ContentBlock::ToolUse { id, name, input } => json!({
            "type": "tool_use",
            "id": id.to_string(),
            "name": name,
            "input": input,
        }),
        ContentBlock::Thinking { text } => json!({ "type": "thinking", "thinking": text }),
        // Anthropic has no `Reasoning` block; coerce to plain text so the
        // payload validates. Phase 5 engine keeps reasoning blocks out of
        // Anthropic requests, so this branch should rarely fire.
        ContentBlock::Reasoning { text } => json!({ "type": "text", "text": text }),
        ContentBlock::ToolResult {
            tool_use_id,
            content,
            is_error,
        } => json!({
            "type": "tool_result",
            "tool_use_id": tool_use_id.to_string(),
            "content": content,
            "is_error": is_error,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::{DEFAULT_MAX_TOKENS, build_request_body};
    use crate::anthropic::config::CacheControlPolicy;
    use helios_core::id::ToolCallId;
    use helios_core::model::{
        ContentBlock, Message, ModelRequest, ModelSpec, Phase, Provider, Role,
    };
    use helios_core::tool::ToolSchema;
    use serde_json::json;

    fn minimal_req(system: &str, tools: Vec<ToolSchema>) -> ModelRequest {
        ModelRequest {
            system: system.to_owned(),
            messages: vec![Message {
                role: Role::User,
                content: vec![ContentBlock::Text { text: "hi".into() }],
            }],
            tools,
            model_spec: ModelSpec::Single {
                provider: Provider::Anthropic,
                name: "claude-opus-4-7".into(),
                version: None,
            },
            phase: Phase::Act,
            max_tokens: None,
        }
    }

    fn tool(name: &str) -> ToolSchema {
        ToolSchema {
            name: name.into(),
            description: format!("desc of {name}"),
            input_schema: json!({ "type": "object" }),
        }
    }

    #[test]
    fn body_has_required_fields_and_stream_true() {
        let req = minimal_req("helper", vec![]);
        let body = build_request_body(&req, "claude-opus-4-7", CacheControlPolicy::Off);
        assert_eq!(body["model"], json!("claude-opus-4-7"));
        assert_eq!(body["stream"], json!(true));
        assert_eq!(body["max_tokens"], json!(DEFAULT_MAX_TOKENS));
        assert!(body.get("messages").is_some());
    }

    #[test]
    fn max_tokens_override_respected() {
        let mut req = minimal_req("sys", vec![]);
        req.max_tokens = Some(256);
        let body = build_request_body(&req, "claude-opus-4-7", CacheControlPolicy::Off);
        assert_eq!(body["max_tokens"], json!(256));
    }

    #[test]
    fn empty_system_prompt_omits_system_field() {
        let req = minimal_req("", vec![]);
        let body = build_request_body(
            &req,
            "claude-opus-4-7",
            CacheControlPolicy::OnSystemAndTools,
        );
        assert!(
            body.get("system").is_none(),
            "empty system text must NOT emit `system` key: {body}"
        );
    }

    #[test]
    fn cache_control_off_emits_no_markers_anywhere() {
        // Behavior 17: Off policy → zero cache_control markers.
        let req = minimal_req("helpful", vec![tool("Bash"), tool("Glob")]);
        let body = build_request_body(&req, "claude-opus-4-7", CacheControlPolicy::Off);
        let s = body.to_string();
        assert!(
            !s.contains("cache_control"),
            "Off policy must emit NO cache_control markers: {s}"
        );
    }

    #[test]
    fn cache_control_on_system_only_marks_system_not_tools() {
        let req = minimal_req("helpful", vec![tool("Bash"), tool("Glob")]);
        let body = build_request_body(&req, "claude-opus-4-7", CacheControlPolicy::OnSystem);
        let sys = body["system"].as_array().expect("system array");
        assert_eq!(sys.len(), 1);
        assert_eq!(sys[0]["cache_control"], json!({"type": "ephemeral"}));

        let tools = body["tools"].as_array().expect("tools array");
        assert_eq!(tools.len(), 2);
        for t in tools {
            assert!(
                t.get("cache_control").is_none(),
                "OnSystem must NOT stamp tool cache_control: {t}"
            );
        }
    }

    #[test]
    fn cache_control_on_system_and_tools_marks_system_and_last_tool() {
        // Behavior 16: LAST tool and LAST system block get the marker.
        let req = minimal_req("helpful", vec![tool("Bash"), tool("Glob"), tool("Read")]);
        let body = build_request_body(
            &req,
            "claude-opus-4-7",
            CacheControlPolicy::OnSystemAndTools,
        );

        let sys = body["system"].as_array().expect("system array");
        assert_eq!(sys.len(), 1);
        assert_eq!(sys[0]["cache_control"], json!({"type": "ephemeral"}));

        let tools = body["tools"].as_array().expect("tools array");
        assert_eq!(tools.len(), 3);
        // First two tools: no marker.
        assert!(
            tools[0].get("cache_control").is_none(),
            "first tool: {}",
            tools[0]
        );
        assert!(
            tools[1].get("cache_control").is_none(),
            "middle tool: {}",
            tools[1]
        );
        // Terminal (last) tool: marker present.
        assert_eq!(
            tools[2]["cache_control"],
            json!({"type": "ephemeral"}),
            "terminal tool must carry cache_control: {}",
            tools[2]
        );
    }

    #[test]
    fn empty_tools_omits_tools_field_entirely() {
        let req = minimal_req("sys", vec![]);
        let body = build_request_body(
            &req,
            "claude-opus-4-7",
            CacheControlPolicy::OnSystemAndTools,
        );
        assert!(
            body.get("tools").is_none(),
            "empty tools must omit `tools` key: {body}"
        );
    }

    #[test]
    fn role_mapping_user_and_assistant_are_passthrough() {
        let req = ModelRequest {
            system: "s".into(),
            messages: vec![
                Message {
                    role: Role::User,
                    content: vec![ContentBlock::Text { text: "u1".into() }],
                },
                Message {
                    role: Role::Assistant,
                    content: vec![ContentBlock::Text { text: "a1".into() }],
                },
            ],
            tools: vec![],
            model_spec: ModelSpec::Single {
                provider: Provider::Anthropic,
                name: "claude-opus-4-7".into(),
                version: None,
            },
            phase: Phase::Act,
            max_tokens: None,
        };
        let body = build_request_body(&req, "claude-opus-4-7", CacheControlPolicy::Off);
        let msgs = body["messages"].as_array().expect("messages");
        assert_eq!(msgs[0]["role"], json!("user"));
        assert_eq!(msgs[1]["role"], json!("assistant"));
    }

    #[test]
    fn content_block_tool_use_serializes_with_stringified_id() {
        let id = ToolCallId::new();
        let req = ModelRequest {
            system: String::new(),
            messages: vec![Message {
                role: Role::Assistant,
                content: vec![ContentBlock::ToolUse {
                    id,
                    name: "Bash".into(),
                    input: json!({ "cmd": "ls" }),
                }],
            }],
            tools: vec![],
            model_spec: ModelSpec::Single {
                provider: Provider::Anthropic,
                name: "claude-opus-4-7".into(),
                version: None,
            },
            phase: Phase::Act,
            max_tokens: None,
        };
        let body = build_request_body(&req, "claude-opus-4-7", CacheControlPolicy::Off);
        let blk = &body["messages"][0]["content"][0];
        assert_eq!(blk["type"], json!("tool_use"));
        assert_eq!(blk["name"], json!("Bash"));
        assert_eq!(blk["input"]["cmd"], json!("ls"));
        // id serializes as string (ToolCallId Display format `toolu_<uuid>`).
        assert!(blk["id"].is_string(), "id must be string: {blk}");
        let id_str = blk["id"].as_str().unwrap();
        assert!(
            id_str.starts_with("toolu_"),
            "id prefix must be toolu_: {id_str}"
        );
    }
}
