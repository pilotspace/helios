//! Static const pricing table + `Pricing::unknown()` fallback + runtime
//! override hook per CONTEXT.md D-09.
//!
//! Operators override the static rates via [`PricingOverride`] (wired to
//! CLI config in Plan 03-04); the [`is_known`] predicate surfaces to the
//! Phase 9 TUI so unknown-model costs render with an asterisk rather than
//! lying with `$0.00`.
//!
//! # As-of date
//!
//! Rates documented below were gathered **2026-04-22** from the Anthropic
//! and `OpenAI` pricing pages at that date. They are immutable `const`
//! literals — operators who see a provider-side rate change before the
//! next Helios release plug `PricingOverride { spec_pattern, pricing }`
//! into the CLI config.

use helios_core::model::{ModelSpec, Pricing, Provider};

/// Lookup key — provider + model name. `&'static str` for the name keeps
/// the whole table in rodata (zero allocation).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProviderModelKey {
    /// Provider enum.
    pub provider: Provider,
    /// Model name, e.g. `"claude-opus-4-7"`.
    pub name: &'static str,
}

impl ProviderModelKey {
    /// Construct an Anthropic-provider key for a model name literal.
    #[must_use]
    pub const fn anthropic(name: &'static str) -> Self {
        Self {
            provider: Provider::Anthropic,
            name,
        }
    }

    /// Construct an `OpenAI`-provider key for a model name literal.
    #[must_use]
    pub const fn openai(name: &'static str) -> Self {
        Self {
            provider: Provider::OpenAI,
            name,
        }
    }
}

/// Runtime override — allows operators to plug fresh rates without a
/// release when a provider bumps prices between Helios versions.
///
/// Plan 03-04 wires a `Vec<PricingOverride>` into the CLI config.
#[derive(Clone, Debug)]
pub struct PricingOverride {
    /// Literal match on `ModelSpec::Single { name, .. }`.
    ///
    /// v1 is a literal match (glob support deferred to v0.2.0).
    pub spec_pattern: String,
    /// Pricing card to apply when `spec_pattern` matches.
    pub pricing: Pricing,
}

/// Static pricing table. Entries constructed via the D-09 model list with
/// rates as-of 2026-04-22 (see module docs).
///
/// Operators extend/override via [`PricingOverride`]; this table is the
/// ship-default baseline.
///
/// # Stable ordering
///
/// Entries are ordered by provider then by model name for reviewability;
/// lookup is linear (`KNOWN_PRICING.iter().find(...)`) which is fine at
/// N ≤ 16 — a `HashMap` would add a constructor cost to every
/// `ProviderRegistry::build` call without measurable lookup benefit.
pub const KNOWN_PRICING: &[(ProviderModelKey, Pricing)] = &[
    // --- Anthropic (as of 2026-04-22) ---
    // Source: https://docs.anthropic.com/en/docs/about-claude/pricing
    (
        ProviderModelKey::anthropic("claude-opus-4-7"),
        Pricing::Single {
            prompt_per_million: 15.00,
            completion_per_million: 75.00,
            cache_write_per_million: Some(18.75),
            cache_read_per_million: Some(1.50),
        },
    ),
    (
        ProviderModelKey::anthropic("claude-haiku-4-5-20251001"),
        Pricing::Single {
            prompt_per_million: 1.00,
            completion_per_million: 5.00,
            cache_write_per_million: Some(1.25),
            cache_read_per_million: Some(0.10),
        },
    ),
    (
        ProviderModelKey::anthropic("claude-sonnet-4-6"),
        Pricing::Single {
            prompt_per_million: 3.00,
            completion_per_million: 15.00,
            cache_write_per_million: Some(3.75),
            cache_read_per_million: Some(0.30),
        },
    ),
    // --- OpenAI (as of 2026-04-22) ---
    // Source: https://platform.openai.com/docs/pricing
    // Note: OpenAI does not publish a separate cache-write rate for v1 of
    // the prompt-caching feature; only cache-read is discounted. We
    // represent that as `cache_write_per_million: None`.
    (
        ProviderModelKey::openai("gpt-5"),
        Pricing::Single {
            prompt_per_million: 10.00,
            completion_per_million: 30.00,
            cache_write_per_million: None,
            cache_read_per_million: Some(2.50),
        },
    ),
    (
        ProviderModelKey::openai("gpt-5-mini"),
        Pricing::Single {
            prompt_per_million: 0.50,
            completion_per_million: 2.00,
            cache_write_per_million: None,
            cache_read_per_million: Some(0.125),
        },
    ),
    (
        ProviderModelKey::openai("o3"),
        Pricing::Single {
            prompt_per_million: 15.00,
            completion_per_million: 60.00,
            cache_write_per_million: None,
            cache_read_per_million: Some(3.75),
        },
    ),
    (
        ProviderModelKey::openai("o4-mini"),
        Pricing::Single {
            prompt_per_million: 1.10,
            completion_per_million: 4.40,
            cache_write_per_million: None,
            cache_read_per_million: Some(0.275),
        },
    ),
];

/// D-33 — zero-rate [`Pricing::Single`] override for any slug ending in
/// `":free"`. Returns `None` for slugs lacking the suffix so callers can
/// fall through to [`lookup`].
///
/// The returned `Pricing::Single` carries `cache_*_per_million: None`
/// (`OpenRouter` free-tier models do not expose cache pricing; the cost sink
/// treats `None` as "unsupported" rather than "zero").
///
/// This helper is consumed by `helios_eval::cost::CostTrackerSink`
/// **before** falling back to `lookup(&ModelSpec)` so the `helios_core`
/// `Pricing` enum stays closed over `Single | TwoTier` (no `Free` variant).
///
/// # Example
///
/// ```
/// # use helios_provider::pricing::free_override;
/// # use helios_core::model::Pricing;
/// assert!(matches!(
///     free_override("google/gemma-4-26b-a4b-it:free"),
///     Some(Pricing::Single { prompt_per_million, .. }) if prompt_per_million == 0.0
/// ));
/// assert!(free_override("google/gemma-4-26b-a4b-it").is_none());
/// ```
#[must_use]
pub fn free_override(slug: &str) -> Option<Pricing> {
    if slug.ends_with(":free") {
        Some(Pricing::Single {
            prompt_per_million: 0.0,
            completion_per_million: 0.0,
            cache_write_per_million: None,
            cache_read_per_million: None,
        })
    } else {
        None
    }
}

/// Zero-rate [`Pricing::Single`] fallback. Phase 7 cost-tracking surfaces
/// this as "pricing-unavailable" (not as "free model"); Phase 9 TUI
/// renders an asterisk suffix via [`is_known`].
#[must_use]
pub fn unknown() -> Pricing {
    Pricing::Single {
        prompt_per_million: 0.0,
        completion_per_million: 0.0,
        cache_write_per_million: None,
        cache_read_per_million: None,
    }
}

/// Look up `spec` in [`KNOWN_PRICING`]. Falls back to [`unknown`] on miss.
///
/// For [`ModelSpec::TwoTier`] recursively looks up each tier and wraps the
/// result in [`Pricing::TwoTier`].
#[must_use]
pub fn lookup(spec: &ModelSpec) -> Pricing {
    match spec {
        ModelSpec::Single { provider, name, .. } => KNOWN_PRICING
            .iter()
            .find(|(k, _)| k.provider == *provider && k.name == name.as_str())
            .map_or_else(unknown, |(_, p)| p.clone()),
        ModelSpec::TwoTier { planner, executor } => Pricing::TwoTier {
            planner: Box::new(lookup(planner)),
            executor: Box::new(lookup(executor)),
        },
    }
}

/// Predicate: does `spec` resolve to a known entry in [`KNOWN_PRICING`]?
///
/// For [`ModelSpec::TwoTier`] both tiers must be known for the composite
/// to be known. Consumed by Phase 9 TUI to pick between `$X.XX` and
/// `$X.XX*` rendering.
#[must_use]
pub fn is_known(spec: &ModelSpec) -> bool {
    match spec {
        ModelSpec::Single { provider, name, .. } => KNOWN_PRICING
            .iter()
            .any(|(k, _)| k.provider == *provider && k.name == name.as_str()),
        ModelSpec::TwoTier { planner, executor } => is_known(planner) && is_known(executor),
    }
}

#[cfg(test)]
mod tests {
    use super::{KNOWN_PRICING, ProviderModelKey, free_override, is_known, lookup, unknown};
    use helios_core::model::{ModelSpec, Pricing, Provider};

    /// Construct a `ModelSpec::Single` for Anthropic with the given name.
    fn anth(name: &str) -> ModelSpec {
        ModelSpec::Single {
            provider: Provider::Anthropic,
            name: name.to_owned(),
            version: None,
        }
    }

    /// Construct a `ModelSpec::Single` for `OpenAI` with the given name.
    fn oai(name: &str) -> ModelSpec {
        ModelSpec::Single {
            provider: Provider::OpenAI,
            name: name.to_owned(),
            version: None,
        }
    }

    #[test]
    fn known_pricing_has_at_least_seven_entries() {
        assert!(
            KNOWN_PRICING.len() >= 7,
            "D-09 locks >=7 entries; got {}",
            KNOWN_PRICING.len()
        );
    }

    #[test]
    fn known_pricing_covers_d09_required_models() {
        let required = [
            ("claude-opus-4-7", Provider::Anthropic),
            ("claude-haiku-4-5-20251001", Provider::Anthropic),
            ("claude-sonnet-4-6", Provider::Anthropic),
            ("gpt-5", Provider::OpenAI),
            ("gpt-5-mini", Provider::OpenAI),
            ("o3", Provider::OpenAI),
            ("o4-mini", Provider::OpenAI),
        ];
        for (name, provider) in required {
            let found = KNOWN_PRICING
                .iter()
                .any(|(k, _)| k.provider == provider && k.name == name);
            assert!(found, "D-09 requires {provider:?}:{name} in KNOWN_PRICING");
        }
    }

    #[test]
    fn every_known_entry_has_positive_prompt_rate() {
        // Defends against accidentally-zeroed rows (threat T-03-01-03).
        for (key, pricing) in KNOWN_PRICING {
            match pricing {
                Pricing::Single {
                    prompt_per_million, ..
                } => assert!(
                    *prompt_per_million > 0.0,
                    "{}:{} has zero prompt rate",
                    match key.provider {
                        Provider::Anthropic => "anthropic",
                        Provider::OpenAI => "openai",
                        Provider::Gemini => "gemini",
                        Provider::AzureOpenAI => "azure_openai",
                        Provider::Bedrock => "bedrock",
                        Provider::Ollama => "ollama",
                        Provider::VLLM => "vllm",
                        Provider::LMStudio => "lmstudio",
                        Provider::OpenRouter => "openrouter",
                        Provider::Mock => "mock",
                        Provider::Custom => "custom",
                    },
                    key.name
                ),
                Pricing::TwoTier { .. } => panic!(
                    "KNOWN_PRICING must not contain TwoTier entries; found for {}",
                    key.name
                ),
            }
        }
    }

    #[test]
    fn lookup_returns_known_pricing_for_claude_opus_4_7() {
        let spec = anth("claude-opus-4-7");
        match lookup(&spec) {
            Pricing::Single {
                prompt_per_million,
                completion_per_million,
                cache_write_per_million,
                cache_read_per_million,
            } => {
                assert!((prompt_per_million - 15.00).abs() < f64::EPSILON);
                assert!((completion_per_million - 75.00).abs() < f64::EPSILON);
                assert_eq!(cache_write_per_million, Some(18.75));
                assert_eq!(cache_read_per_million, Some(1.50));
            },
            other @ Pricing::TwoTier { .. } => panic!("expected Single, got {other:?}"),
        }
    }

    #[test]
    fn lookup_unknown_model_returns_unknown() {
        let spec = anth("claude-unknown-99");
        let p = lookup(&spec);
        match p {
            Pricing::Single {
                prompt_per_million,
                completion_per_million,
                cache_write_per_million,
                cache_read_per_million,
            } => {
                assert!((prompt_per_million - 0.0).abs() < f64::EPSILON);
                assert!((completion_per_million - 0.0).abs() < f64::EPSILON);
                assert!(cache_write_per_million.is_none());
                assert!(cache_read_per_million.is_none());
            },
            other @ Pricing::TwoTier { .. } => panic!("expected Single (unknown), got {other:?}"),
        }
    }

    #[test]
    fn lookup_two_tier_composes_per_tier() {
        let spec = ModelSpec::TwoTier {
            planner: Box::new(anth("claude-opus-4-7")),
            executor: Box::new(anth("claude-haiku-4-5-20251001")),
        };
        match lookup(&spec) {
            Pricing::TwoTier { planner, executor } => {
                match *planner {
                    Pricing::Single {
                        prompt_per_million, ..
                    } => assert!((prompt_per_million - 15.00).abs() < f64::EPSILON),
                    other @ Pricing::TwoTier { .. } => {
                        panic!("planner: expected Single, got {other:?}")
                    },
                }
                match *executor {
                    Pricing::Single {
                        prompt_per_million, ..
                    } => assert!((prompt_per_million - 1.00).abs() < f64::EPSILON),
                    other @ Pricing::TwoTier { .. } => {
                        panic!("executor: expected Single, got {other:?}")
                    },
                }
            },
            other @ Pricing::Single { .. } => panic!("expected TwoTier, got {other:?}"),
        }
    }

    #[test]
    fn is_known_returns_true_for_all_d09_required_models() {
        for name in [
            "claude-opus-4-7",
            "claude-haiku-4-5-20251001",
            "claude-sonnet-4-6",
        ] {
            assert!(
                is_known(&anth(name)),
                "is_known must return true for Anthropic:{name}"
            );
        }
        for name in ["gpt-5", "gpt-5-mini", "o3", "o4-mini"] {
            assert!(
                is_known(&oai(name)),
                "is_known must return true for OpenAI:{name}"
            );
        }
    }

    #[test]
    fn is_known_false_for_unregistered_name() {
        assert!(!is_known(&anth("claude-unknown-99")));
        assert!(!is_known(&oai("gpt-unknown-99")));
    }

    #[test]
    fn is_known_two_tier_requires_both_tiers_known() {
        let both_known = ModelSpec::TwoTier {
            planner: Box::new(anth("claude-opus-4-7")),
            executor: Box::new(anth("claude-haiku-4-5-20251001")),
        };
        assert!(is_known(&both_known));

        let executor_unknown = ModelSpec::TwoTier {
            planner: Box::new(anth("claude-opus-4-7")),
            executor: Box::new(anth("claude-unknown-99")),
        };
        assert!(!is_known(&executor_unknown));

        let planner_unknown = ModelSpec::TwoTier {
            planner: Box::new(anth("claude-unknown-99")),
            executor: Box::new(anth("claude-haiku-4-5-20251001")),
        };
        assert!(!is_known(&planner_unknown));
    }

    #[test]
    fn unknown_is_single_variant_with_zero_rates() {
        match unknown() {
            Pricing::Single {
                prompt_per_million,
                completion_per_million,
                cache_write_per_million,
                cache_read_per_million,
            } => {
                assert!((prompt_per_million - 0.0).abs() < f64::EPSILON);
                assert!((completion_per_million - 0.0).abs() < f64::EPSILON);
                assert!(cache_write_per_million.is_none());
                assert!(cache_read_per_million.is_none());
            },
            other @ Pricing::TwoTier { .. } => panic!("expected Single, got {other:?}"),
        }
    }

    #[test]
    fn free_override_matches_free_suffix_slugs() {
        // Three distinct slugs with `:free` suffix all resolve to zero-rate Single.
        for slug in [
            "google/gemma-4-26b-a4b-it:free",
            "meta-llama/llama-3-70b-instruct:free",
            "mistralai/mistral-7b:free",
        ] {
            match free_override(slug) {
                Some(Pricing::Single {
                    prompt_per_million,
                    completion_per_million,
                    cache_write_per_million,
                    cache_read_per_million,
                }) => {
                    assert!((prompt_per_million - 0.0).abs() < f64::EPSILON, "{slug}");
                    assert!(
                        (completion_per_million - 0.0).abs() < f64::EPSILON,
                        "{slug}"
                    );
                    assert!(cache_write_per_million.is_none(), "{slug}");
                    assert!(cache_read_per_million.is_none(), "{slug}");
                },
                Some(Pricing::TwoTier { .. }) => panic!("{slug}: expected Single, got TwoTier"),
                None => panic!("{slug}: expected Some(zero-rate Single), got None"),
            }
        }
    }

    #[test]
    fn free_override_returns_none_for_non_free_slugs() {
        // Plain slugs fall through to `lookup(&ModelSpec)` at the caller.
        for slug in [
            "google/gemma-4-26b-a4b-it", // no suffix
            "claude-opus-4-7",           // Anthropic known-pricing slug
            "gpt-5",                     // OpenAI known-pricing slug
            ":free",                     // degenerate — ends with :free but empty body
        ] {
            if slug == ":free" {
                // Even the degenerate case short-circuits — `:free` suffix is
                // the only signal the helper needs. Documenting the behavior.
                assert!(free_override(slug).is_some(), "degenerate :free");
            } else {
                assert!(free_override(slug).is_none(), "{slug} must return None");
            }
        }
    }

    #[test]
    fn provider_model_key_helpers() {
        let a = ProviderModelKey::anthropic("x");
        assert_eq!(a.provider, Provider::Anthropic);
        assert_eq!(a.name, "x");

        let o = ProviderModelKey::openai("y");
        assert_eq!(o.provider, Provider::OpenAI);
        assert_eq!(o.name, "y");
    }
}
