---
phase: 05-model-providers-byok
plan: 02
subsystem: model
tags: [byok, keychain, provider-registry, keyring, specta, tauri]

# Dependency graph
requires: []
provides:
  - "Extended Provider enum with 10 variants (Anthropic, OpenAI, Gemini, AzureOpenAI, Bedrock, Ollama, VLLM, LMStudio, Mock, Custom)"
  - "KeychainService for OS-native secure API key storage via keyring crate"
  - "ProviderConfigStore with 8 default provider entries and model catalogs"
  - "StudioProvider specta-bridging newtype for TypeScript bindings"
affects: [05-03, 05-04, 05-07, model-picker-ui]

# Tech tracking
tech-stack:
  added: [keyring 3.6, secrecy 0.10 (studio)]
  patterns: [StudioProvider newtype for specta bridging, ProviderConfigStore separate from ProviderRegistry]

key-files:
  created:
    - studio/src-tauri/src/services/mod.rs
    - studio/src-tauri/src/services/keychain.rs
    - studio/src-tauri/src/services/model_config.rs
  modified:
    - crates/helios-core/src/model.rs
    - crates/helios-provider/src/registry.rs
    - crates/helios-provider/src/pricing.rs
    - studio/src-tauri/Cargo.toml
    - studio/src-tauri/src/lib.rs
    - studio/src-tauri/src/app_state.rs

key-decisions:
  - "Used keyring crate (v3.6) instead of tauri-plugin-keychain for Rust-side OS keychain access (tauri-plugin-keychain only exposes JS-side API)"
  - "StudioProvider newtype wraps Provider for specta::Type bridging (helios-core stays pure, no specta dep)"
  - "ProviderConfigStore is intentionally separate from ProviderRegistry (user-facing BYOK config vs engine-level factory lookup)"
  - "azure_openai serde rename with explicit #[serde(rename)] for underscore separator"

patterns-established:
  - "StudioProvider newtype pattern: wrap helios-core types for specta TypeScript binding generation"
  - "Services module: studio/src-tauri/src/services/ for backend service implementations"
  - "KeychainService: OS keychain access with has_key boolean flag (never expose key material via IPC)"

requirements-completed: [MDL-01, MDL-02]

# Metrics
duration: 13min
completed: 2026-04-25
---

# Phase 5 Plan 02: BYOK Backend Domain Types Summary

**Extended Provider enum to 10 variants, KeychainService for OS keychain via keyring crate, ProviderConfigStore with 8 default providers and model catalogs**

## Performance

- **Duration:** 13 min
- **Started:** 2026-04-25T14:17:12Z
- **Completed:** 2026-04-25T14:29:54Z
- **Tasks:** 2 (Task 2 followed TDD RED/GREEN cycle = 3 commits)
- **Files modified:** 9

## Accomplishments
- Extended Provider enum with 6 new variants (Gemini, AzureOpenAI, Bedrock, Ollama, VLLM, LMStudio) for 10 total
- Created KeychainService wrapping keyring crate for cross-platform OS keychain access (macOS Keychain, Windows Credential Manager, Linux Secret Service)
- Implemented ProviderConfigStore with 8 default providers: 5 cloud with pre-populated model catalogs + 3 local with empty models
- Replaced ModelService stub in AppState with ProviderConfigStore
- StudioProvider newtype bridges helios-core Provider to specta TypeScript bindings without adding specta dep to helios-core

## Task Commits

Each task was committed atomically:

1. **Task 1: Extend Provider enum + add keychain dependency + create services module** - `3bf0ff2` (feat)
2. **Task 2 RED: Failing ProviderConfigStore tests** - `d0d583a` (test)
3. **Task 2 GREEN: Implement ProviderConfigStore with default providers** - `fece636` (feat)

## Files Created/Modified
- `crates/helios-core/src/model.rs` - Extended Provider enum with Gemini, AzureOpenAI, Bedrock, Ollama, VLLM, LMStudio
- `crates/helios-provider/src/registry.rs` - Updated provider_wire_name() for new variants
- `crates/helios-provider/src/pricing.rs` - Fixed non-exhaustive match in test for new variants
- `studio/src-tauri/Cargo.toml` - Added keyring 3.6 + secrecy workspace dep
- `studio/src-tauri/src/lib.rs` - Added pub mod services
- `studio/src-tauri/src/app_state.rs` - Replaced ModelService stub with ProviderConfigStore
- `studio/src-tauri/src/services/mod.rs` - Services module root (keychain + model_config)
- `studio/src-tauri/src/services/keychain.rs` - KeychainService: set/get/delete/has_key with SecretString returns
- `studio/src-tauri/src/services/model_config.rs` - ProviderConfigStore, ProviderEntry, ModelInfo, CostTier, StudioProvider types + 8 unit tests

## Decisions Made
- **keyring crate over tauri-plugin-keychain:** tauri-plugin-keychain v2.0.2 only exposes a JavaScript-side API (the Rust Keychain struct has zero methods on desktop). Used keyring v3.6 for proper Rust-side OS keychain access. This is the standard Rust approach for cross-platform credential storage.
- **StudioProvider newtype:** helios-core is a pure crate (no specta dep). Created StudioProvider(Provider) with manual specta::Type impl that generates a string enum matching Provider's serde wire format. This keeps helios-core clean while enabling TypeScript binding generation.
- **Separate ProviderConfigStore from ProviderRegistry:** ProviderConfigStore is user-facing BYOK config (provider entries, model catalogs, status). ProviderRegistry is engine-level factory lookup. They serve different concerns and will be bridged in Plan 05-04.
- **Explicit serde renames:** AzureOpenAI uses `#[serde(rename = "azure_openai")]` for readable wire format. VLLM uses `#[serde(rename = "vllm")]`. LMStudio uses `#[serde(rename = "lmstudio")]`.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Replaced tauri-plugin-keychain with keyring crate**
- **Found during:** Task 1 (KeychainService implementation)
- **Issue:** tauri-plugin-keychain v2.0.2 only exposes a JavaScript-side API. The Rust `Keychain<R>` struct has zero methods -- no set/get/delete operations available from Rust code.
- **Fix:** Used keyring v3.6 crate instead, which provides cross-platform OS keychain access from Rust (macOS Keychain, Windows Credential Manager, Linux Secret Service).
- **Files modified:** studio/src-tauri/Cargo.toml, studio/src-tauri/src/services/keychain.rs
- **Verification:** Build passes, keychain entry construction tests pass
- **Committed in:** 3bf0ff2

**2. [Rule 1 - Bug] Fixed non-exhaustive match in pricing.rs test**
- **Found during:** Task 1 (after extending Provider enum)
- **Issue:** Test in `crates/helios-provider/src/pricing.rs:292` had a match on Provider that didn't cover the 6 new variants.
- **Fix:** Added match arms for Gemini, AzureOpenAI, Bedrock, Ollama, VLLM, LMStudio.
- **Files modified:** crates/helios-provider/src/pricing.rs
- **Verification:** cargo test -p helios-provider passes (292 tests)
- **Committed in:** 3bf0ff2

---

**Total deviations:** 2 auto-fixed (1 blocking, 1 bug)
**Impact on plan:** Both fixes necessary for correctness. The keyring substitution provides identical functionality to what tauri-plugin-keychain was supposed to provide. No scope creep.

## TDD Gate Compliance

- RED gate: `d0d583a` (test commit) - 8 tests written, all fail to compile (no impl)
- GREEN gate: `fece636` (feat commit) - all 8 tests pass after implementation
- REFACTOR gate: not needed (implementation is clean, no dead code)

## Issues Encountered
- specta v2.0.0-rc.24 API differs from common documentation (uses `definition()` not `inline()`, `Enum::new()` builder pattern). Resolved by reading the actual crate source.

## User Setup Required
None - no external service configuration required.

## Next Phase Readiness
- Provider enum, KeychainService, and ProviderConfigStore ready for Plan 05-03 (IPC commands) and Plan 05-04 (provider validation + wiring to ProviderRegistry)
- StudioProvider newtype pattern established for any future helios-core type that needs specta bindings

---
*Phase: 05-model-providers-byok*
*Completed: 2026-04-25*
