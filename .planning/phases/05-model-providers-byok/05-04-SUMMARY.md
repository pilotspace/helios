---
phase: 05-model-providers-byok
plan: 04
subsystem: ipc
tags: [tauri-ipc, specta, keychain, byok, model-provider, validation, reqwest]

# Dependency graph
requires:
  - phase: 05-02
    provides: "ProviderConfigStore, KeychainService, ProviderEntry types"
provides:
  - "6 IPC commands: list_providers, add_provider, remove_provider, validate_provider, list_models, set_default_model"
  - "validate_key_format with provider-specific prefix checks"
  - "validate_endpoint_url for local provider endpoints"
  - "ValidationResult type for Specta TypeScript bindings"
  - "default_model_id field on ProviderConfigStore"
affects: [05-05, 05-06, 05-07]

# Tech tracking
tech-stack:
  added: [reqwest]
  patterns: [ipc-validation-pattern, key-format-validation, provider-auth-headers]

key-files:
  created:
    - studio/src-tauri/src/ipc/model.rs
  modified:
    - studio/src-tauri/src/ipc/mod.rs
    - studio/src-tauri/src/services/model_config.rs
    - studio/src-tauri/src/app_state.rs
    - studio/src-tauri/src/lib.rs
    - studio/src-tauri/Cargo.toml

key-decisions:
  - "KeychainService is sync (keyring crate), not async with AppHandle as plan interfaces suggested"
  - "Added keychain field to AppState as Arc<KeychainService> rather than constructing per-call"
  - "set_default_model stores globally on ProviderConfigStore (plan says per-session but IPC has no session_id)"
  - "validate_provider returns ValidationResult in Ok variant; only internal errors use Err"
  - "Bedrock/Azure skip HTTP validation (no simple model-list endpoint); format validation suffices"

patterns-established:
  - "IPC validation pattern: format check before network call (T-05-08)"
  - "Provider auth header mapping: provider_auth_header() for per-provider auth schemes"
  - "Validation timeout: 10s constant for all provider HTTP calls (T-05-10)"

requirements-completed: [MDL-01, MDL-02, MDL-08]

# Metrics
duration: 7min
completed: 2026-04-25
---

# Phase 5 Plan 04: IPC Command Layer Summary

**6 Tauri IPC commands for provider CRUD with key format validation, keychain integration, and HTTP provider verification via reqwest**

## Performance

- **Duration:** 7 min
- **Started:** 2026-04-25T14:38:18Z
- **Completed:** 2026-04-25T14:45:11Z
- **Tasks:** 1 (TDD: RED + GREEN)
- **Files modified:** 6

## Accomplishments
- 6 IPC commands registered in Specta builder: list_providers, add_provider, remove_provider, validate_provider, list_models, set_default_model
- Key format validation with provider-specific hints (Anthropic sk-ant-, OpenAI sk-, Gemini length, Bedrock colon format)
- HTTP provider validation with 10s timeout, 401/403/429 handling, and local endpoint reachability checks
- 25 tests pass, clippy clean

## TDD Gate Compliance

- RED gate: `17741f8` -- `test(05-04): add failing tests for provider IPC + key format validation`
- GREEN gate: `bbefe36` -- `feat(05-04): implement provider IPC commands and key format validation`

Both gates present in correct order. Two tests intentionally failed in RED (validate_key_format_anthropic_invalid, validate_endpoint_url_invalid), all passed in GREEN.

## Task Commits

Each task was committed atomically (TDD pattern: test then feat):

1. **Task 1 RED: Failing tests for IPC + validation** - `17741f8` (test)
2. **Task 1 GREEN: Implement IPC commands + validation** - `bbefe36` (feat)

## Files Created/Modified
- `studio/src-tauri/src/ipc/model.rs` - 6 IPC commands + ValidationResult type + provider URL/auth helpers
- `studio/src-tauri/src/ipc/mod.rs` - Added `pub mod model` declaration
- `studio/src-tauri/src/services/model_config.rs` - validate_key_format, validate_endpoint_url, default_model_id field + set_default_model
- `studio/src-tauri/src/app_state.rs` - Added `keychain: Arc<KeychainService>` field
- `studio/src-tauri/src/lib.rs` - Registered 6 model IPC commands in specta builder
- `studio/src-tauri/Cargo.toml` - Added reqwest workspace dependency

## Decisions Made
- **KeychainService is sync**: Plan interfaces showed `async fn set_key(&self, app: &AppHandle, ...)` but real Wave 1 code uses sync `fn set_key(&self, provider_id, key)` (keyring crate is sync). Followed real code.
- **AppState.keychain field**: Added `Arc<KeychainService>` to AppState rather than constructing per-call. Cleaner, matches existing Arc pattern.
- **Global default model**: `set_default_model` stores globally on ProviderConfigStore. Plan says "per-session" but IPC signature has no session_id; global is the only coherent reading.
- **Bedrock/Azure skip HTTP validation**: No simple model-list endpoint exists. Format validation is sufficient; real API calls happen at provider usage time.
- **ValidationResult in Ok variant**: Validation failures are business logic, not errors. Only internal failures (HTTP client construction, unknown provider) use Err.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Added reqwest dependency to studio crate**
- **Found during:** Task 1 (validate_provider needs HTTP calls)
- **Issue:** reqwest was in workspace Cargo.toml but not in studio/src-tauri/Cargo.toml
- **Fix:** Added `reqwest = { workspace = true }` to studio Cargo.toml
- **Files modified:** studio/src-tauri/Cargo.toml, Cargo.lock
- **Verification:** cargo build succeeds
- **Committed in:** 17741f8 (RED commit)

**2. [Rule 3 - Blocking] Added keychain field to AppState**
- **Found during:** Task 1 (IPC commands need KeychainService access)
- **Issue:** AppState had no keychain field; IPC commands need keychain for add/remove provider
- **Fix:** Added `pub keychain: Arc<KeychainService>` to AppState, initialized in AppState::new()
- **Files modified:** studio/src-tauri/src/app_state.rs
- **Verification:** All existing + new tests pass
- **Committed in:** 17741f8 (RED commit)

**3. [Rule 2 - Missing Critical] Added default_model_id to ProviderConfigStore**
- **Found during:** Task 1 (set_default_model needs storage)
- **Issue:** ProviderConfigStore had no field to persist default model selection
- **Fix:** Added `default_model_id: Option<String>` with get/set methods and model existence validation
- **Files modified:** studio/src-tauri/src/services/model_config.rs
- **Verification:** test_set_default_model_valid and test_set_default_model_invalid pass
- **Committed in:** 17741f8 (RED commit)

---

**Total deviations:** 3 auto-fixed (2 blocking, 1 missing critical)
**Impact on plan:** All auto-fixes necessary for correctness and basic operation. No scope creep.

## Threat Surface Scan

No new threat surfaces introduced beyond what the plan's threat model covers:
- T-05-07: Key never logged, error messages redact key material
- T-05-08: validate_key_format called before any network call
- T-05-09: Keys stored in OS keychain via KeychainService, never in config
- T-05-10: 10s timeout on all validation HTTP calls

## Issues Encountered
None.

## User Setup Required
None - no external service configuration required.

## Next Phase Readiness
- IPC commands ready for Plan 05 (Model Picker UI) and Plan 06 (Settings UI) consumption
- Specta will auto-generate TypeScript bindings on next `cargo tauri dev` or `cargo test -p helios-studio`
- validate_provider HTTP calls work for Anthropic, OpenAI, Gemini; Bedrock/Azure use format-only validation

---
*Phase: 05-model-providers-byok*
*Completed: 2026-04-25*
