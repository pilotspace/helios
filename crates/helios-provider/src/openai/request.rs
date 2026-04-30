//! D-03 + D-12 — build `OpenAI` Chat Completions request body with
//! mandatory `stream_options`.
//!
//! # Load-bearing invariant (D-03)
//!
//! Every streaming request MUST include
//! `stream_options: { include_usage: true, include_obfuscation: false }`.
//! Forgetting `include_usage` silently zeros Phase 7 cost tracking + Phase
//! 9 TUI cost display — the terminal chunk's `usage` field arrives as
//! `null` without this flag. These values are hard-coded as constants in
//! [`build_request_body`], NOT config knobs.

use helios_core::model::{ContentBlock, Message, ModelRequest, Role};
use serde_json::{Map, Value, json};

use crate::openai::tool_translate::translate_tools;

/// Build an `OpenAI` Chat Completions JSON request body from a
/// [`ModelRequest`] and a model id.
///
/// Always includes `stream: true` + `stream_options.include_usage: true`
/// (D-03). Tools are wrapped per D-12; message content is serialized as
/// a flat string when possible and an array of content blocks otherwise.
#[must_use]
pub fn build_request_body(req: &ModelRequest, model_id: &str) -> Value {
    let mut body: Map<String, Value> = Map::new();
    body.insert("model".into(), Value::String(model_id.to_owned()));
    body.insert("stream".into(), Value::Bool(true));
    // D-03 — MANDATORY. Forgetting this silently zeroes Phase 7 cost.
    body.insert(
        "stream_options".into(),
        json!({
            "include_usage": true,
            "include_obfuscation": false,
        }),
    );
    body.insert(
        "max_completion_tokens".into(),
        Value::from(req.max_tokens.unwrap_or(4096)),
    );

    let mut messages: Vec<Value> = Vec::with_capacity(1 + req.messages.len());
    if !req.system.is_empty() {
        messages.push(json!({ "role": "system", "content": req.system }));
    }
    for m in &req.messages {
        messages.push(translate_message(m));
    }
    body.insert("messages".into(), Value::Array(messages));

    let tools = translate_tools(&req.tools);
    let is_empty = tools.as_array().is_none_or(Vec::is_empty);
    if !is_empty {
        body.insert("tools".into(), tools);
        // Ollama's OpenAI-compat shim does NOT honor OpenAI's documented
        // default of `tool_choice="auto"` when tools are present under
        // `stream=true`; without it, models like minimax-m2.7:cloud reply
        // with text and never tool_call. Set explicitly. OpenAI itself
        // accepts the redundant "auto" without complaint, so the same
        // body works for both providers.
        body.insert("tool_choice".into(), Value::String("auto".into()));
    }

    let out = Value::Object(body);
    // Permanent debug hook: set HELIOS_TRACE_PROVIDER=1 to dump every
    // outbound OpenAI/Ollama/OpenRouter request body to stderr. Useful
    // for diagnosing tool-use silence and provider-specific quirks.
    if std::env::var("HELIOS_TRACE_PROVIDER").is_ok() {
        eprintln!(
            "[helios-provider/openai] outbound body: {}",
            serde_json::to_string(&out).unwrap_or_default()
        );
    }
    out
}

/// Translate a [`Message`] into an `OpenAI` message envelope.
///
/// Simple case (single text block) → flat string content. Complex case
/// (multiple blocks or a non-text block) → array of typed content
/// entries.
fn translate_message(m: &Message) -> Value {
    let role = role_as_str(m.role);
    if let [ContentBlock::Text { text }] = m.content.as_slice() {
        return json!({ "role": role, "content": text });
    }
    let content: Vec<Value> = m.content.iter().map(translate_content_block).collect();
    json!({ "role": role, "content": content })
}

/// Map [`Role`] to the `OpenAI` wire role string.
fn role_as_str(r: Role) -> &'static str {
    match r {
        Role::User => "user",
        Role::Assistant => "assistant",
        Role::System => "system",
        Role::Tool => "tool",
    }
}

/// Translate a [`ContentBlock`] into an `OpenAI`-flavored content entry.
///
/// `OpenAI`'s assistant messages use a top-level `tool_calls` array
/// (not content blocks), but Plan 03-03 only builds OUTBOUND requests
/// from conversation history — tool-use blocks in history are echoed
/// as-is. Phase 5 ENG-02 will hoist history `tool_use` blocks into
/// `tool_calls` when it wires engine → provider request assembly. See
/// the Plan 03-03 SUMMARY § Forward references.
fn translate_content_block(b: &ContentBlock) -> Value {
    match b {
        ContentBlock::Text { text } => json!({ "type": "text", "text": text }),
        ContentBlock::ToolUse { id, name, input } => json!({
            "type": "tool_use",
            "id": id.to_string(),
            "name": name,
            "input": input,
        }),
        // `OpenAI` has no first-class thinking/reasoning block type on
        // assistant echoes — coerce to text so the model can still see
        // the prior reasoning without rejecting the request.
        ContentBlock::Thinking { text } | ContentBlock::Reasoning { text } => {
            json!({ "type": "text", "text": text })
        },
        // OpenAI tool results are sent as separate messages with role "tool"
        // and a `tool_call_id` field. When encountered as a content block
        // inside a message, coerce to text so the payload still validates.
        // Phase 5 ENG-02 will hoist these into proper OpenAI tool messages.
        ContentBlock::ToolResult {
            tool_use_id,
            content,
            is_error,
        } => {
            let prefix = if *is_error { "[error] " } else { "" };
            json!({ "type": "text", "text": format!("{prefix}{content} (tool_use_id: {tool_use_id})") })
        },
    }
}

#[cfg(test)]
mod tests {
    use super::build_request_body;
    use helios_core::{
        id::ToolCallId,
        model::{ContentBlock, Message, ModelRequest, ModelSpec, Phase, Provider, Role},
        tool::ToolSchema,
    };
    use serde_json::json;

    fn sample_request() -> ModelRequest {
        ModelRequest {
            system: "you are helpful".into(),
            messages: vec![Message {
                role: Role::User,
                content: vec![ContentBlock::Text {
                    text: "hello".into(),
                }],
            }],
            tools: vec![],
            model_spec: ModelSpec::Single {
                provider: Provider::OpenAI,
                name: "gpt-5".into(),
                version: None,
            },
            phase: Phase::Act,
            max_tokens: None,
        }
    }

    // -- Test 14 (load-bearing D-03): stream_options with include_usage=true --

    #[test]
    fn test_request_body_has_mandatory_stream_options_d03() {
        let req = sample_request();
        let body = build_request_body(&req, "gpt-5");
        assert_eq!(
            body.get("stream").and_then(serde_json::Value::as_bool),
            Some(true)
        );
        let so = body
            .get("stream_options")
            .expect("stream_options required D-03");
        assert_eq!(
            so.get("include_usage").and_then(serde_json::Value::as_bool),
            Some(true),
            "D-03 MANDATORY: include_usage=true (missing zeroes Phase 7 cost tracking)"
        );
        assert_eq!(
            so.get("include_obfuscation")
                .and_then(serde_json::Value::as_bool),
            Some(false),
            "D-03: include_obfuscation=false disables o-series padding tokens"
        );
    }

    // -- Test 15: role mapping --

    #[test]
    fn test_request_body_role_mapping_preserves_all_four_roles() {
        let req = ModelRequest {
            system: String::new(),
            messages: vec![
                Message {
                    role: Role::User,
                    content: vec![ContentBlock::Text { text: "u".into() }],
                },
                Message {
                    role: Role::Assistant,
                    content: vec![ContentBlock::Text { text: "a".into() }],
                },
                Message {
                    role: Role::Tool,
                    content: vec![ContentBlock::Text { text: "t".into() }],
                },
                Message {
                    role: Role::System,
                    content: vec![ContentBlock::Text { text: "s".into() }],
                },
            ],
            tools: vec![],
            model_spec: ModelSpec::Single {
                provider: Provider::OpenAI,
                name: "gpt-5".into(),
                version: None,
            },
            phase: Phase::Act,
            max_tokens: None,
        };
        let body = build_request_body(&req, "gpt-5");
        let messages = body
            .get("messages")
            .and_then(serde_json::Value::as_array)
            .expect("messages");
        assert_eq!(messages.len(), 4, "no system prefix when req.system empty");
        let roles: Vec<&str> = messages
            .iter()
            .filter_map(|m| m.get("role").and_then(|r| r.as_str()))
            .collect();
        assert_eq!(roles, vec!["user", "assistant", "tool", "system"]);
    }

    // -- Test: system prompt injection --

    #[test]
    fn test_request_body_nonempty_system_prepends_system_message() {
        let req = sample_request();
        let body = build_request_body(&req, "gpt-5");
        let messages = body
            .get("messages")
            .and_then(serde_json::Value::as_array)
            .expect("messages");
        assert_eq!(
            messages[0].get("role").and_then(serde_json::Value::as_str),
            Some("system")
        );
        assert_eq!(
            messages[0]
                .get("content")
                .and_then(serde_json::Value::as_str),
            Some("you are helpful")
        );
    }

    // -- Test: empty tools array omitted --

    #[test]
    fn test_request_body_omits_tools_when_empty() {
        let req = sample_request();
        let body = build_request_body(&req, "gpt-5");
        assert!(body.get("tools").is_none(), "empty tools → field omitted");
    }

    // -- Test: tools wrapped per D-12 --

    #[test]
    fn test_request_body_tools_wrapped_with_function_envelope_d12() {
        let mut req = sample_request();
        req.tools = vec![ToolSchema {
            name: "Bash".into(),
            description: "Run shell".into(),
            input_schema: json!({"type":"object"}),
        }];
        let body = build_request_body(&req, "gpt-5");
        let tools = body
            .get("tools")
            .and_then(serde_json::Value::as_array)
            .expect("tools");
        assert_eq!(tools.len(), 1);
        assert_eq!(
            tools[0].get("type").and_then(serde_json::Value::as_str),
            Some("function"),
            "D-12: tools wrapped in function envelope"
        );
    }

    // -- Test: single text block → flat string content --

    #[test]
    fn test_request_body_single_text_block_uses_flat_string_content() {
        let req = sample_request();
        let body = build_request_body(&req, "gpt-5");
        let messages = body
            .get("messages")
            .and_then(serde_json::Value::as_array)
            .expect("messages");
        let user_msg = messages
            .iter()
            .find(|m| m.get("role").and_then(|r| r.as_str()) == Some("user"))
            .expect("user message");
        assert_eq!(
            user_msg.get("content").and_then(serde_json::Value::as_str),
            Some("hello"),
            "single-text-block messages use flat-string content shape"
        );
    }

    // -- Test: multi-block message uses array content --

    #[test]
    fn test_request_body_multi_block_message_uses_array_content() {
        let id = ToolCallId::new();
        let mut req = sample_request();
        req.messages = vec![Message {
            role: Role::Assistant,
            content: vec![
                ContentBlock::Text { text: "ok".into() },
                ContentBlock::ToolUse {
                    id,
                    name: "Bash".into(),
                    input: json!({"cmd":"ls"}),
                },
            ],
        }];
        req.system = String::new();
        let body = build_request_body(&req, "gpt-5");
        let messages = body
            .get("messages")
            .and_then(serde_json::Value::as_array)
            .expect("messages");
        assert_eq!(messages.len(), 1);
        let content = messages[0]
            .get("content")
            .and_then(serde_json::Value::as_array)
            .expect("array content");
        assert_eq!(content.len(), 2);
        assert_eq!(
            content[0].get("type").and_then(serde_json::Value::as_str),
            Some("text")
        );
        assert_eq!(
            content[1].get("type").and_then(serde_json::Value::as_str),
            Some("tool_use")
        );
    }

    // -- Test: max_completion_tokens defaults --

    #[test]
    fn test_request_body_max_completion_tokens_defaults_4096() {
        let req = sample_request();
        let body = build_request_body(&req, "gpt-5");
        assert_eq!(
            body.get("max_completion_tokens")
                .and_then(serde_json::Value::as_u64),
            Some(4096),
            "defaults to 4096 when ModelRequest::max_tokens is None"
        );
    }

    #[test]
    fn test_request_body_max_completion_tokens_uses_override() {
        let mut req = sample_request();
        req.max_tokens = Some(8192);
        let body = build_request_body(&req, "gpt-5");
        assert_eq!(
            body.get("max_completion_tokens")
                .and_then(serde_json::Value::as_u64),
            Some(8192)
        );
    }

    #[test]
    fn test_request_body_uses_max_completion_tokens_not_max_tokens() {
        // Forward-compat: o-series models only accept max_completion_tokens.
        let req = sample_request();
        let body = build_request_body(&req, "gpt-5");
        assert!(
            body.get("max_tokens").is_none(),
            "must use max_completion_tokens, not deprecated max_tokens"
        );
    }
}
