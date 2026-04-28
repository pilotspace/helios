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

/// Concrete provider + model name pair, OR a two-tier composition of those.
///
/// # Variants
///
/// - [`ModelSpec::Single`] — one provider-model pair. Pre-retrofit callers
///   previously constructed this as a plain struct `ModelSpec { provider,
///   name, version }`; post-Plan-03-00 they use `ModelSpec::Single { .. }`.
/// - [`ModelSpec::TwoTier`] — planner + executor composition used by
///   `TwoTierModel::spec()` (Plan 03-04). Boxed to keep the enum `Sized`.
///
/// # Wire format
///
/// Serialization emits an internally-tagged JSON object with a `kind` field
/// (`"single"` or `"two_tier"`), per CONTEXT.md D-05. Deserialization accepts
/// BOTH the new tagged shape AND the pre-retrofit flat `{provider, name,
/// version}` object (routed to [`ModelSpec::Single`]), so scorecards /
/// settings.json files written before Plan 03-00 continue to parse. See
/// `test_model_spec_legacy_wire_deserializes_into_single`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ModelSpec {
    /// Single provider-model pair.
    Single {
        /// Backing provider enum.
        provider: Provider,
        /// Provider-specific model name, e.g. `"claude-opus-4-7"`.
        name: String,
        /// Optional pinned version / snapshot id.
        version: Option<String>,
    },
    /// Planner + executor composition (used by `TwoTierModel` in Plan 03-04).
    TwoTier {
        /// Planner tier — runs `Phase::Plan` + `Phase::Reflect`.
        planner: Box<ModelSpec>,
        /// Executor tier — runs `Phase::Act`.
        executor: Box<ModelSpec>,
    },
}

/// Pre-retrofit legacy shape for [`ModelSpec`]. Lives as a separate struct
/// so we can apply `#[serde(deny_unknown_fields)]` at the struct level —
/// serde does not support that attribute on enum variants directly. Exists
/// only as the `Legacy` branch of [`ModelSpecDe`].
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LegacyModelSpec {
    provider: Provider,
    name: String,
    #[serde(default)]
    version: Option<String>,
}

/// Deserialize helper for [`ModelSpec`] — accepts BOTH the tagged post-Plan-
/// 03-00 shape (`{"kind":"single"|"two_tier", ...}`) AND the pre-retrofit
/// flat legacy shape (`{"provider":..., "name":..., "version":...}`). Legacy
/// objects are routed to [`ModelSpec::Single`]; tagged objects dispatch by
/// the `kind` discriminator.
///
/// # Variant ordering (load-bearing)
///
/// `Tagged` must come first so new-shape input cannot accidentally fall
/// through to `Legacy`.
///
/// # Variant-confusion mitigation (threat T-03-00-01)
///
/// `Legacy` uses [`LegacyModelSpec`], a struct with
/// `#[serde(deny_unknown_fields)]`, so a hostile payload mixing a new-shape
/// `kind` discriminator with legacy flat fields (e.g.
/// `{"kind":"two_tier","provider":"anthropic","name":"x"}`) fails BOTH
/// branches: Tagged fails on the missing `planner`/`executor` OR on an
/// unknown `kind` value, and Legacy fails on the extra `kind` field.
/// Without this attribute, serde's untagged fall-through silently
/// degrades such inputs to `ModelSpec::Single`.
#[derive(Deserialize)]
#[serde(untagged)]
enum ModelSpecDe {
    Tagged(ModelSpecTagged),
    Legacy(LegacyModelSpec),
}

/// Internally-tagged mirror of [`ModelSpec`] used only by [`ModelSpecDe`].
/// Kept in lock-step with the public enum's variant set.
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum ModelSpecTagged {
    Single {
        provider: Provider,
        name: String,
        #[serde(default)]
        version: Option<String>,
    },
    TwoTier {
        planner: Box<ModelSpec>,
        executor: Box<ModelSpec>,
    },
}

impl From<ModelSpecDe> for ModelSpec {
    fn from(de: ModelSpecDe) -> Self {
        match de {
            ModelSpecDe::Tagged(ModelSpecTagged::Single {
                provider,
                name,
                version,
            })
            | ModelSpecDe::Legacy(LegacyModelSpec {
                provider,
                name,
                version,
            }) => ModelSpec::Single {
                provider,
                name,
                version,
            },
            ModelSpecDe::Tagged(ModelSpecTagged::TwoTier { planner, executor }) => {
                ModelSpec::TwoTier { planner, executor }
            },
        }
    }
}

impl<'de> Deserialize<'de> for ModelSpec {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        ModelSpecDe::deserialize(deserializer).map(Into::into)
    }
}

/// Model provider identity.
///
/// Covers the v1 cloud providers (Anthropic, `OpenAI`, Gemini, Azure `OpenAI`,
/// AWS Bedrock), local inference endpoints (Ollama, vLLM, LM Studio), the
/// in-process mock, and a catch-all custom variant for user-supplied `Model`
/// implementations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    /// Anthropic Messages API.
    Anthropic,
    /// `OpenAI` Chat Completions + Responses API.
    OpenAI,
    /// Google Gemini API.
    Gemini,
    /// Azure-hosted `OpenAI` endpoint.
    #[serde(rename = "azure_openai")]
    AzureOpenAI,
    /// AWS Bedrock runtime.
    Bedrock,
    /// Ollama local inference server.
    Ollama,
    /// vLLM inference server.
    #[serde(rename = "vllm")]
    #[allow(clippy::upper_case_acronyms)]
    VLLM,
    /// LM Studio local inference server.
    #[serde(rename = "lmstudio")]
    LMStudio,
    /// `OpenRouter` unified API gateway (`OpenAI`-compatible).
    #[serde(rename = "openrouter")]
    OpenRouter,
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

/// Provider price card, USD per million tokens — OR a two-tier composition.
///
/// # Variants
///
/// - [`Pricing::Single`] — one rate card. Pre-retrofit callers previously
///   constructed this as a plain struct `Pricing { prompt_per_million, .. }`;
///   post-Plan-03-00 they use `Pricing::Single { .. }`.
/// - [`Pricing::TwoTier`] — planner + executor rate cards consumed by
///   `TwoTierModel::pricing()` (Plan 03-04) so Phase 7 cost tracking and
///   Phase 9 TUI cost display can surface per-tier costs.
///
/// # `Copy` dropped
///
/// The pre-retrofit struct was `Copy`; [`Box<Pricing>`] in the [`TwoTier`]
/// variant makes the enum non-`Copy`. Survey at Plan-03-00 authoring time
/// showed zero callers in-tree depend on `Pricing: Copy` (only the by-value
/// `Model::pricing(&self) -> Pricing` trait method).
///
/// # Wire format
///
/// Serialization emits an internally-tagged JSON object with a `kind` field
/// (`"single"` or `"two_tier"`). Deserialization accepts BOTH the new tagged
/// shape AND the pre-retrofit flat `{prompt_per_million, completion_per_
/// million, cache_write_per_million, cache_read_per_million}` object (routed
/// to [`Pricing::Single`]).
///
/// [`TwoTier`]: Pricing::TwoTier
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Pricing {
    /// Single rate card.
    #[allow(clippy::struct_field_names)] // `_per_million` suffix documents the unit.
    Single {
        /// USD per million prompt tokens.
        prompt_per_million: f64,
        /// USD per million completion tokens.
        completion_per_million: f64,
        /// USD per million cache-write tokens (if provider exposes).
        cache_write_per_million: Option<f64>,
        /// USD per million cache-read tokens (if provider exposes).
        cache_read_per_million: Option<f64>,
    },
    /// Planner + executor rate cards (used by `TwoTierModel` in Plan 03-04).
    TwoTier {
        /// Planner tier rate card.
        planner: Box<Pricing>,
        /// Executor tier rate card.
        executor: Box<Pricing>,
    },
}

/// Pre-retrofit legacy shape for [`Pricing`]. Hoisted to a struct for the
/// same reason as [`LegacyModelSpec`] — `#[serde(deny_unknown_fields)]` is
/// only supported at the struct level.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(clippy::struct_field_names)] // `_per_million` suffix documents the unit.
struct LegacyPricing {
    prompt_per_million: f64,
    completion_per_million: f64,
    #[serde(default)]
    cache_write_per_million: Option<f64>,
    #[serde(default)]
    cache_read_per_million: Option<f64>,
}

/// Deserialize helper for [`Pricing`] — see [`ModelSpecDe`] for the pattern,
/// including the `deny_unknown_fields` variant-confusion mitigation on the
/// `Legacy` branch (threat T-03-00-01).
///
/// Accepts both the tagged post-retrofit shape and the pre-retrofit flat
/// `{prompt_per_million, ...}` shape. Legacy flat objects route to
/// [`Pricing::Single`]; tagged objects dispatch by `kind`.
#[derive(Deserialize)]
#[serde(untagged)]
enum PricingDe {
    Tagged(PricingTagged),
    Legacy(LegacyPricing),
}

/// Internally-tagged mirror of [`Pricing`] used only by [`PricingDe`].
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum PricingTagged {
    Single {
        prompt_per_million: f64,
        completion_per_million: f64,
        #[serde(default)]
        cache_write_per_million: Option<f64>,
        #[serde(default)]
        cache_read_per_million: Option<f64>,
    },
    TwoTier {
        planner: Box<Pricing>,
        executor: Box<Pricing>,
    },
}

impl From<PricingDe> for Pricing {
    fn from(de: PricingDe) -> Self {
        match de {
            PricingDe::Tagged(PricingTagged::Single {
                prompt_per_million,
                completion_per_million,
                cache_write_per_million,
                cache_read_per_million,
            })
            | PricingDe::Legacy(LegacyPricing {
                prompt_per_million,
                completion_per_million,
                cache_write_per_million,
                cache_read_per_million,
            }) => Pricing::Single {
                prompt_per_million,
                completion_per_million,
                cache_write_per_million,
                cache_read_per_million,
            },
            PricingDe::Tagged(PricingTagged::TwoTier { planner, executor }) => {
                Pricing::TwoTier { planner, executor }
            },
        }
    }
}

impl<'de> Deserialize<'de> for Pricing {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        PricingDe::deserialize(deserializer).map(Into::into)
    }
}

impl Pricing {
    /// Zero-cost pricing for local inference (Ollama, vLLM, LM Studio).
    #[must_use]
    pub const fn free() -> Self {
        Self::Single {
            prompt_per_million: 0.0,
            completion_per_million: 0.0,
            cache_write_per_million: None,
            cache_read_per_million: None,
        }
    }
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
    /// Tool-result block — carries the output of a tool execution back to
    /// the model. Anthropic wire format requires a `tool_result` content block
    /// inside a `user`-role message matching a prior `tool_use` block's `id`.
    ToolResult {
        /// Tool-use identifier — must match the `id` of the originating
        /// `ContentBlock::ToolUse` / `ToolCall.id`.
        tool_use_id: crate::id::ToolCallId,
        /// Stringified tool output. Anthropic accepts a `content` string or
        /// array; we normalise to a single text string for simplicity.
        content: String,
        /// Whether the tool reported an error.
        is_error: bool,
    },
}

#[cfg(test)]
mod tests {
    use super::{
        ContentBlock, Message, ModelSpec, Phase, Pricing, Provider, Role, StopReason, TokenUsage,
    };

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

    // --- Plan 03-00: ModelSpec + Pricing enum-promotion coverage ---

    #[test]
    fn test_model_spec_single_variant_roundtrip() {
        let spec = ModelSpec::Single {
            provider: Provider::Anthropic,
            name: "claude-opus-4-7".into(),
            version: None,
        };
        let j = serde_json::to_string(&spec).expect("serialize ModelSpec::Single");
        // Tagged with `"kind":"single"` per D-05 locked discriminator.
        assert!(
            j.contains("\"kind\":\"single\""),
            "missing kind discriminator: {j}"
        );
        let back: ModelSpec = serde_json::from_str(&j).expect("deserialize ModelSpec::Single");
        assert_eq!(spec, back);
    }

    #[test]
    fn test_model_spec_two_tier_variant_roundtrip() {
        let spec = ModelSpec::TwoTier {
            planner: Box::new(ModelSpec::Single {
                provider: Provider::Anthropic,
                name: "claude-opus-4-7".into(),
                version: None,
            }),
            executor: Box::new(ModelSpec::Single {
                provider: Provider::Anthropic,
                name: "claude-haiku-4-5-20251001".into(),
                version: None,
            }),
        };
        let j = serde_json::to_string(&spec).expect("serialize ModelSpec::TwoTier");
        assert!(
            j.contains("\"kind\":\"two_tier\""),
            "missing kind discriminator: {j}"
        );
        let back: ModelSpec = serde_json::from_str(&j).expect("deserialize ModelSpec::TwoTier");
        assert_eq!(spec, back);
    }

    #[test]
    fn test_model_spec_legacy_wire_deserializes_into_single() {
        // Back-compat: pre-retrofit wire JSON (no `kind` field, flat shape)
        // MUST still deserialize into `ModelSpec::Single { ... }`.
        // Any external scorecard / settings.json snapshot written before
        // Plan 03-00 carries this shape. Breaking it would silently invalidate
        // Phase 7 evaluation scorecards + Phase 8 config files on upgrade.
        let legacy = r#"{"provider":"anthropic","name":"claude-opus-4-7","version":null}"#;
        let back: ModelSpec =
            serde_json::from_str(legacy).expect("legacy wire JSON must deserialize");
        match back {
            ModelSpec::Single {
                provider,
                name,
                version,
            } => {
                assert_eq!(provider, Provider::Anthropic);
                assert_eq!(name, "claude-opus-4-7");
                assert!(version.is_none(), "legacy null version → None");
            },
            other @ ModelSpec::TwoTier { .. } => panic!("expected Single, got {other:?}"),
        }
    }

    #[test]
    fn test_model_spec_legacy_wire_with_version_deserializes() {
        // Same back-compat check but exercising the populated `version` field,
        // so we don't overfit the deserializer to the null branch.
        let legacy = r#"{"provider":"openai","name":"gpt-5","version":"2026-01-01-snapshot"}"#;
        let back: ModelSpec =
            serde_json::from_str(legacy).expect("legacy wire JSON with version must deserialize");
        match back {
            ModelSpec::Single {
                provider,
                name,
                version,
            } => {
                assert_eq!(provider, Provider::OpenAI);
                assert_eq!(name, "gpt-5");
                assert_eq!(version.as_deref(), Some("2026-01-01-snapshot"));
            },
            other @ ModelSpec::TwoTier { .. } => panic!("expected Single, got {other:?}"),
        }
    }

    #[test]
    fn test_pricing_single_variant_roundtrip() {
        let pricing = Pricing::Single {
            prompt_per_million: 15.0,
            completion_per_million: 75.0,
            cache_write_per_million: Some(18.75),
            cache_read_per_million: Some(1.5),
        };
        let j = serde_json::to_string(&pricing).expect("serialize Pricing::Single");
        assert!(
            j.contains("\"kind\":\"single\""),
            "missing kind discriminator: {j}"
        );
        let back: Pricing = serde_json::from_str(&j).expect("deserialize Pricing::Single");
        assert_eq!(pricing, back);
    }

    #[test]
    fn test_pricing_two_tier_variant_roundtrip() {
        let pricing = Pricing::TwoTier {
            planner: Box::new(Pricing::Single {
                prompt_per_million: 15.0,
                completion_per_million: 75.0,
                cache_write_per_million: Some(18.75),
                cache_read_per_million: Some(1.5),
            }),
            executor: Box::new(Pricing::Single {
                prompt_per_million: 1.0,
                completion_per_million: 5.0,
                cache_write_per_million: Some(1.25),
                cache_read_per_million: Some(0.1),
            }),
        };
        let j = serde_json::to_string(&pricing).expect("serialize Pricing::TwoTier");
        assert!(
            j.contains("\"kind\":\"two_tier\""),
            "missing kind discriminator: {j}"
        );
        let back: Pricing = serde_json::from_str(&j).expect("deserialize Pricing::TwoTier");
        assert_eq!(pricing, back);
    }

    #[test]
    fn test_pricing_legacy_wire_deserializes_into_single() {
        // Back-compat twin of the ModelSpec legacy test: flat pre-retrofit
        // shape must still parse into `Pricing::Single`.
        let legacy = r#"{"prompt_per_million":15.0,"completion_per_million":75.0,"cache_write_per_million":18.75,"cache_read_per_million":1.5}"#;
        let back: Pricing = serde_json::from_str(legacy).expect("legacy Pricing must deserialize");
        match back {
            Pricing::Single {
                prompt_per_million,
                completion_per_million,
                cache_write_per_million,
                cache_read_per_million,
            } => {
                assert!((prompt_per_million - 15.0).abs() < f64::EPSILON);
                assert!((completion_per_million - 75.0).abs() < f64::EPSILON);
                assert_eq!(cache_write_per_million, Some(18.75));
                assert_eq!(cache_read_per_million, Some(1.5));
            },
            other @ Pricing::TwoTier { .. } => panic!("expected Single, got {other:?}"),
        }
    }

    // --- Plan 03-00 threat T-03-00-01 hardening: reject variant-confusion. ---
    //
    // Without `deny_unknown_fields` on the Legacy deserialize branch, a hostile
    // or forward-compat payload like
    // `{"kind":"two_tier","provider":"anthropic","name":"x"}` silently parses
    // as `ModelSpec::Single { .. }` because the Tagged branch fails on missing
    // `planner`/`executor` and serde falls through to Legacy (which ignores
    // the `kind` field by default). These tests pin the mitigation.

    #[test]
    fn test_model_spec_rejects_unknown_kind_with_legacy_fields() {
        // Hostile: new-shape `kind` discriminator mixed with legacy fields.
        // Tagged branch must reject (`unknown_v2` is not a known variant);
        // Legacy branch must reject (`kind` is an unknown field).
        let hostile = r#"{"kind":"unknown_v2","provider":"anthropic","name":"x"}"#;
        let r: Result<ModelSpec, _> = serde_json::from_str(hostile);
        assert!(
            r.is_err(),
            "expected variant-confusion rejection, got {r:?}"
        );
    }

    #[test]
    fn test_model_spec_rejects_kind_two_tier_with_legacy_payload() {
        // Hostile: `kind=two_tier` but payload is the legacy flat shape
        // (no `planner`/`executor`). Must not degrade to `Single`.
        let hostile = r#"{"kind":"two_tier","provider":"anthropic","name":"x"}"#;
        let r: Result<ModelSpec, _> = serde_json::from_str(hostile);
        assert!(
            r.is_err(),
            "hostile `kind=two_tier` + legacy fields must be rejected, got {r:?}"
        );
    }

    #[test]
    fn test_pricing_rejects_unknown_kind_with_legacy_fields() {
        let hostile =
            r#"{"kind":"unknown_v2","prompt_per_million":1.0,"completion_per_million":2.0}"#;
        let r: Result<Pricing, _> = serde_json::from_str(hostile);
        assert!(
            r.is_err(),
            "expected variant-confusion rejection, got {r:?}"
        );
    }
}
