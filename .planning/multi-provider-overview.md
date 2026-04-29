# Multi-Provider Support — How It Works

Source: `Helios_blueprint_v1.0_unified.md` §8. Implementation crate: `crates/helios-provider`. Reference for abstraction shape: `forgecode/crates/forge_provider`.

## 1. Unified `Model` trait — one shape, six impls in v1.0

```rust
#[async_trait]
pub trait Model: Send + Sync + 'static {
    fn id(&self) -> ModelId;
    fn capabilities(&self) -> ModelCapabilities;  // streaming, tool_use, vision, json_mode, max_tokens
    async fn stream(
        &self,
        request: ModelRequest,
        cancel: CancellationToken,
    ) -> HeliosResult<BoxStream<'static, HeliosResult<ModelChunk>>>;
}
```

Concrete impls in v1.0:

| Provider | Module | Auth | Notes |
|----------|--------|------|-------|
| Anthropic | `provider::anthropic::AnthropicModel` | API key (x-api-key) | claude-opus-4-7, sonnet-4-6, haiku-4-5 |
| OpenAI | `provider::openai::OpenAIModel` | API key (Bearer) | GPT-4.x, GPT-5 family |
| Gemini | `provider::gemini::GeminiModel` | API key | Gemini 2.x family |
| Ollama | `provider::ollama::OllamaModel` | none (local) | default `http://localhost:11434`; capability discovery via `/api/tags`. Partially shipped (`crates/helios-provider/src/ollama/mod.rs`). |
| vLLM / OpenAI-compat | `provider::openai_compat::OpenAICompatModel` | optional API key, configurable base URL | LM Studio, llama.cpp, custom self-hosted, anything OpenAI-compatible |
| Mock | `provider::mock::MockModel` | n/a | Test-only, gated by `#[cfg(test)]` re-export |

## 2. `ModelRouter` composes them

```rust
pub struct ModelRouter {
    default_two_tier: TwoTierModel<Arc<dyn Model>, Arc<dyn Model>>,
    overrides: PhaseOverrides,
    fallback_chain: Vec<Arc<dyn Model>>,
    rate_limiter: Arc<ProviderRateLimiter>,
}

pub struct PhaseOverrides {
    plan: Option<Arc<dyn Model>>,
    act: Option<Arc<dyn Model>>,
    verify: Option<Arc<dyn Model>>,    // rare; default is no-model verifier
    reflect: Option<Arc<dyn Model>>,
}
```

- **Default:** TwoTierModel<Opus 4.7, Haiku 4.5>. Plan/Reflect → Planner; Act → Executor.
- **Per-phase override:** any phase can pin its own Model in `<project>/.helios/settings.toml` or per-Session via the chat composer's model picker.
- **Capability gate:** a Model that doesn't advertise `tool_use` cannot be assigned to Act — engine refuses configuration at startup.

## 3. Failure handling

- **429 / 5xx →** router walks `fallback_chain` in order, respecting capability requirements.
- **Quota exceeded** on the user's primary key → fallback can degrade to a local Ollama model if configured.
- **Circuit breaker:** 3 consecutive failures open the breaker for 30 s.
- **All exhausted →** engine emits `ModelExhausted`; UI shows actionable toast with retry-now / change-model / cancel.
- **No `.await` while holding rate-limiter lock** (clippy `await_holding_lock = "deny"`).
- `MockModel` is never in production fallback chains.

## 4. Keys & secrets (BYOK)

- All keys live in the OS keychain via `tauri-plugin-keychain`. `settings.toml` stores only a keychain reference, never the secret.
- First-run wizard: pick provider → system keychain prompt → key never touches disk in plaintext.
- Per-project key override (project keychain entry) falls back to user-scope key.

## 5. Cost & streaming

- `ModelChunk::usage` carries token counts; `CostTracker` aggregates per-Session and per-day.
- Surfaced in chat header (`$0.42 today · $0.08 this session`).
- `cost_warn_threshold` → non-blocking toast; `cost_hard_cap` → cancels active run with `CostExceeded`.
- Streaming smoothness: **≥ 40 fps** chunk-to-UI; chunks below 1 frame coalesced.
- Backpressure: bounded broadcast channel (1024 events); on overflow only `TokenChunk` may drop — never plan/verify/artifact events.

## 6. User-facing surfaces

| Where | What |
|-------|------|
| Settings → Providers | Add Anthropic/OpenAI/Gemini API key; set Ollama base URL; set OpenAI-compat custom endpoint |
| Chat composer model picker | Per-Session model override |
| `<project>/.helios/settings.toml` | Sticky per-phase overrides, fallback chain, rate-limit knobs |
| `~/.helios/settings.json` | User-default provider preference |

## Status (v1.0)

- Trait + Anthropic + OpenAI: **shipped** (engine v0.1.0-alpha).
- Ollama: **partial** (`crates/helios-provider/src/ollama/mod.rs`).
- Gemini, OpenAI-compat (vLLM/LM Studio/llama.cpp): **v1.0 work items**.
- ModelRouter, PhaseOverrides, fallback chain, ProviderRateLimiter, CostTracker, keychain plumbing: **v1.0 work items**.
- Forgecode's `forge_provider` is the reference for the abstraction shape and routing patterns.
