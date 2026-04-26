# Phase 5: Model Providers (BYOK) - Context

**Gathered:** 2026-04-25
**Status:** Ready for planning
**Mode:** Auto-generated (autonomous)

<domain>
## Phase Boundary

Bring-your-own-key model provider management: secure keychain storage for API keys, provider registry with validation, model picker in composer, auto model selection, and resilient error handling with rate limiting, circuit breakers, and graceful fallback. Makes Helios Studio work with the user's own API accounts.

</domain>

<decisions>
## Implementation Decisions

### API Key Storage
- OS keychain via tauri-plugin-keychain (macOS Keychain, Windows Credential Manager, Linux Secret Service)
- Supported providers: Anthropic, OpenAI, Gemini, Azure OpenAI, AWS Bedrock
- Local provider endpoints: Ollama, vLLM, LM Studio (no key needed, just endpoint URL)
- Key validation: test API call on save, show success/failure inline
- Keys never stored in plaintext files or local storage

### Provider Registry (Rust Backend)
- `ProviderRegistry` in AppState manages registered providers
- Each provider entry: `{ id, name, kind: cloud | local, api_key_ref, endpoint, models: Vec<ModelInfo>, status: active | error | disabled }`
- `ModelInfo`: `{ id, name, descriptor, cost_tier: free | low | medium | high | premium, context_window, supports_vision, supports_tools }`
- IPC commands: add_provider, remove_provider, list_providers, validate_provider, list_models, set_default_model
- Provider kinds map to existing helios-provider Model trait implementations

### Model Picker (Composer UI)
- Pill button in composer right side (next to send button)
- Shows: model name + descriptor + cost tier badge
- Click opens dropdown with all available models grouped by provider
- "Auto" option at top (default) — selects Sonnet for most, Haiku for light, Opus for heavy
- Per-session default model stored in session-store
- Per-message override via dropdown (shown as badge under response)

### Resilient Error Handling (Rust Backend)
- Rate limit detection: parse HTTP 429 + Retry-After header
- Exponential backoff retry: 1s, 2s, 4s, 8s, max 3 retries
- Circuit breaker: opens after 3 consecutive failures, 30s pause, then probe with single request
- Graceful fallback: on persistent failure, try secondary model from same provider or different provider
- All retry/fallback logic in a `ResilientModelWrapper` that wraps any `Model` implementation

### Settings UI
- Provider settings accessible from sidebar gear icon or Cmd+,
- Card-based layout: one card per provider with key status, model list, endpoint
- Add provider flow: select provider type → enter key → validate → save
- Remove provider: confirmation dialog

### Claude's Discretion
- Specific keychain service name format
- Model descriptor text (e.g., "Fast", "Balanced", "Powerful")
- Cost tier thresholds and visual indicators
- Auto-selection heuristics beyond the basic Sonnet/Haiku/Opus mapping
- Settings panel exact layout within the existing Shell

</decisions>

<code_context>
## Existing Code Insights

### Reusable Assets
- `crates/helios-provider/` — existing Model trait + Anthropic/OpenAI/MockModel implementations
- `studio/src-tauri/src/app_state.rs` — AppState with ModelService stub
- `studio/src-ui/src/components/chat/Composer.tsx` — right side has send/stop, model picker goes here
- `studio/src-ui/src/stores/session-store.ts` — can store per-session default model
- `studio/src-ui/src/ipc/bindings.ts` — Specta-generated typed IPC

### Integration Points
- AppState.model_service → replace stub with ProviderRegistry
- Composer.tsx → add ModelPicker pill next to send button
- session.rs send_message → use selected model from ProviderRegistry instead of MockModel
- Shell.tsx → add settings panel route/overlay

</code_context>

<specifics>
## Specific Ideas

- Use tauri-plugin-keychain for cross-platform secure storage
- ResilientModelWrapper follows the same pattern as StreamWatchdog in helios-engine
- Model picker uses cmdk (already installed) for fuzzy search in the dropdown
- Cost tier badges use accent color gradients from design tokens

</specifics>

<deferred>
## Deferred Ideas

- OAuth-based provider auth (v1.1)
- Usage tracking and cost estimation dashboard (v1.1)
- Custom model fine-tune integration (v2.0)
- Provider health dashboard with latency metrics (v1.1)

</deferred>
