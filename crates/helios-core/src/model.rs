//! Model / provider / token accounting / phase-routing types.
//!
//! [`ModelSpec`] names a concrete provider model. [`ModelRequest`] is the
//! provider-agnostic request envelope; `TwoTierModel` routes by inspecting its
//! [`Phase`] field.
//!
//! [`Message`] + [`Role`] + [`ContentBlock`] are the canonical content shapes
//! that mirror the Anthropic / `OpenAI` message wire-format closely enough for
//! Phase 3 providers to serialize with zero adapter code.

use serde::{Deserialize, Serialize};

use crate::tool::ToolSchema;

/// Concrete provider + model name pair.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ModelSpec {
    /// Backing provider enum.
    pub provider: Provider,
    /// Provider-specific model name, e.g. `"claude-opus-4-7"`.
    pub name: String,
    /// Optional pinned version / snapshot id.
    pub version: Option<String>,
}

/// Model provider identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    /// Anthropic Messages API.
    Anthropic,
    /// `OpenAI` Chat Completions + Responses API.
    OpenAI,
    /// In-process mock (used by tests).
    Mock,
    /// Plug-in provider driven by a user-supplied `Model` impl.
    Custom,
}

/// Provider-reported stop reason. The engine treats this as advisory — the
/// loop keys on `saw_tool_use_block` at stream end instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StopReason {
    /// Natural end of assistant turn.
    EndTurn,
    /// Stream ended with `tool_use` blocks pending.
    ToolUse,
    /// Provider truncated at the token budget.
    MaxTokens,
    /// A stop-sequence matched.
    StopSequence,
    /// Provider refused the request.
    Refusal,
    /// Provider surfaced a terminal error.
    Error,
}

/// Per-request token accounting (provider-reported).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[allow(clippy::struct_field_names)] // Names mirror provider schemas; the `_tokens` suffix is load-bearing.
pub struct TokenUsage {
    /// Input (prompt) tokens.
    pub prompt_tokens: u32,
    /// Output (completion) tokens.
    pub completion_tokens: u32,
    /// Tokens read from the provider's prompt-cache (Anthropic / `OpenAI`).
    pub cache_read_tokens: u32,
    /// Tokens written to the provider's prompt-cache.
    pub cache_creation_tokens: u32,
}

/// Provider price card, USD per million tokens.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[allow(clippy::struct_field_names)] // `_per_million` suffix documents the unit; removing it muddies the shape.
pub struct Pricing {
    /// USD per million prompt tokens.
    pub prompt_per_million: f64,
    /// USD per million completion tokens.
    pub completion_per_million: f64,
    /// USD per million cache-write tokens (if provider exposes).
    pub cache_write_per_million: Option<f64>,
    /// USD per million cache-read tokens (if provider exposes).
    pub cache_read_per_million: Option<f64>,
}

/// Loop phase — carried inside [`ModelRequest`] so `TwoTierModel` can route
/// planner vs. executor without coupling to the typestate generic.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    /// Plan phase — runs on the planner model.
    #[default]
    Plan,
    /// Act phase — runs on the executor model.
    Act,
    /// Reflect phase — runs on the planner model.
    Reflect,
}

/// Provider-agnostic model request envelope.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModelRequest {
    /// System prompt / preamble.
    pub system: String,
    /// Chronological message history.
    pub messages: Vec<Message>,
    /// Registered tool schemas exposed to the model.
    pub tools: Vec<ToolSchema>,
    /// Target model.
    pub model_spec: ModelSpec,
    /// Loop phase — used by `TwoTierModel` to route planner-vs-executor.
    pub phase: Phase,
    /// Optional max-output-tokens override.
    pub max_tokens: Option<u32>,
}

/// Single message in the conversation history.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Message {
    /// Author role.
    pub role: Role,
    /// Ordered list of content blocks.
    pub content: Vec<ContentBlock>,
}

/// Message author role. Mirrors the claude-code / `OpenAI` role enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// End-user prompt.
    User,
    /// Assistant (model) response.
    Assistant,
    /// Tool response (OpenAI-flavored tool-call result).
    Tool,
    /// System preamble (Anthropic top-level; some providers inline here).
    System,
}

/// Content block inside a [`Message`].
///
/// Tagged as `#[serde(tag = "type", rename_all = "snake_case")]` so the JSON
/// wire format matches Anthropic's Messages content-blocks exactly.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ContentBlock {
    /// Plain text.
    Text {
        /// Text payload.
        text: String,
    },
    /// Tool-use block (model is requesting to call a tool).
    ToolUse {
        /// Tool-use identifier — mirrors `ToolCallId`.
        id: crate::id::ToolCallId,
        /// Tool name.
        name: String,
        /// Tool input (free-form JSON).
        input: serde_json::Value,
    },
    /// Anthropic extended thinking block.
    Thinking {
        /// Thinking text.
        text: String,
    },
    /// `OpenAI` o-series reasoning block.
    Reasoning {
        /// Reasoning text.
        text: String,
    },
}

#[cfg(test)]
mod tests {
    use super::{ContentBlock, Message, Phase, Role, StopReason, TokenUsage};

    #[test]
    fn test_phase_enum_serde_lowercase() {
        assert_eq!(serde_json::to_string(&Phase::Plan).unwrap(), "\"plan\"");
        assert_eq!(serde_json::to_string(&Phase::Act).unwrap(), "\"act\"");
        assert_eq!(
            serde_json::to_string(&Phase::Reflect).unwrap(),
            "\"reflect\""
        );
    }

    #[test]
    fn test_stop_reason_all_variants_roundtrip() {
        for r in [
            StopReason::EndTurn,
            StopReason::ToolUse,
            StopReason::MaxTokens,
            StopReason::StopSequence,
            StopReason::Refusal,
            StopReason::Error,
        ] {
            let j = serde_json::to_string(&r).expect("serialize StopReason");
            let back: StopReason = serde_json::from_str(&j).expect("deserialize StopReason");
            assert_eq!(r, back);
        }
    }

    #[test]
    fn test_message_with_text_and_tool_use_roundtrip() {
        let msg = Message {
            role: Role::Assistant,
            content: vec![
                ContentBlock::Text { text: "ok".into() },
                ContentBlock::ToolUse {
                    id: crate::id::ToolCallId::new(),
                    name: "Bash".into(),
                    input: serde_json::json!({ "cmd": "ls" }),
                },
            ],
        };
        let j = serde_json::to_string(&msg).expect("serialize Message");
        let back: Message = serde_json::from_str(&j).expect("deserialize Message");
        assert_eq!(msg, back);
        // Wire-format sanity: ContentBlock is tagged with `"type"`.
        assert!(j.contains("\"type\":\"text\""));
        assert!(j.contains("\"type\":\"tool_use\""));
    }

    #[test]
    fn test_token_usage_default_is_zero() {
        let u = TokenUsage::default();
        assert_eq!(u.prompt_tokens, 0);
        assert_eq!(u.completion_tokens, 0);
        assert_eq!(u.cache_read_tokens, 0);
        assert_eq!(u.cache_creation_tokens, 0);
    }
}
