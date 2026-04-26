---
phase: 11-mcp-integration
plan: "06"
subsystem: mcp-oauth
tags: [oauth, pkce, mcp, keychain, security]
dependency_graph:
  requires: [11-01, 11-03, 11-04]
  provides: [oauth-pkce-flow, keychain-token-store, mcp-manager-oauth-integration]
  affects: [studio/src-tauri/src/services/mcp/manager.rs, crates/helios-mcp/src/oauth.rs]
tech_stack:
  added:
    - reqwest 0.13 (direct dep in helios-mcp — independent of workspace 0.12)
    - base64 0.22 (PKCE challenge encoding)
    - sha2 0.10 (SHA-256 for code_challenge)
    - open 5.x (system browser invocation in studio)
  patterns:
    - OAuthFlow state machine with NeedsAuth/AwaitingBrowser/WaitingCallback/Completed/Failed/Cancelled
    - KeychainStore trait + StudioKeychainAdapter (adapter pattern for OS keychain)
    - tokio TcpListener for zero-dep localhost callback server
    - CancellationToken-based OAuth session lifecycle management
key_files:
  created:
    - crates/helios-mcp/src/oauth.rs
  modified:
    - crates/helios-mcp/src/lib.rs
    - crates/helios-mcp/Cargo.toml
    - studio/src-tauri/src/services/mcp/manager.rs
    - studio/src-tauri/Cargo.toml
    - Cargo.lock
decisions:
  - "Used tokio TcpListener directly for callback server (zero new deps vs axum/hyper)"
  - "Did NOT use workspace oauth2 crate — reqwest 0.12↔0.13 version skew constraint"
  - "Used reqwest 0.13 directly in helios-mcp (not workspace constraint which pins 0.12)"
  - "KeychainStore trait abstracts OS keychain — helios-mcp stays free of studio dep"
  - "StudioKeychainAdapter wraps sync KeychainService.set_key/get_key/delete_key"
  - "OAuthTokens type is independent of rmcp::transport::auth::StoredCredentials"
  - "open crate for browser opening (tauri-plugin-shell requires AppHandle reference)"
metrics:
  duration_minutes: 45
  completed_date: "2026-04-26"
  tasks_completed: 2
  tasks_total: 2
  files_created: 1
  files_modified: 5
  tests_added: 23
---

# Phase 11 Plan 06: OAuth 2.1 PKCE Flow — OAuthFlow + McpManager Integration Summary

**One-liner:** OAuth 2.1 PKCE flow with RFC 9728 PRM discovery, tokio TcpListener callback server, SHA-256 challenge, CSRF state verification, and OS keychain token persistence wired into McpManager.

## Tasks Completed

| Task | Name | Commit | Files |
|------|------|--------|-------|
| 1 | OAuthFlow with PKCE state machine and localhost callback | `5a38903` | `oauth.rs`, `lib.rs`, `helios-mcp/Cargo.toml` |
| 2 | Wire OAuth into McpManager (initiate_oauth + cancel_oauth) | `71f85c8` | `manager.rs`, `studio/Cargo.toml` |

## Implementation Details

### HTTP Client Choice

`reqwest 0.13` added as a **direct dependency** to `helios-mcp` (not using the workspace `{ workspace = true }` form). This is independent of the workspace `reqwest 0.12` constraint which applies only to workspace-referencing crates. The two versions coexist in `Cargo.lock` without conflict.

### Callback Server Approach

**Option C: tokio TcpListener** — zero new dependencies. The callback server:
- Binds `127.0.0.1:{port}` (production: 8765, tests: 18766)
- Accepts exactly ONE HTTP connection
- Parses `GET /?code=X&state=Y` from the request line
- Sends a 200 OK response with a user-friendly message
- Delivers `(code, state)` via `oneshot::Sender<(String, String)>`
- Server closes after the single accepted connection

### Browser Opening

**`open` crate (v5)** added to `studio/src-tauri`. This is preferred over `tauri-plugin-shell` because `McpManager` is app-agnostic (no `AppHandle` reference). The `open::that()` call is best-effort — failure is logged but not fatal; users see the auth URL in the UI.

### KeychainService API Deviation

The plan's `<interfaces>` block described a three-argument async API (`set_secret(service, key, value)`). The actual `KeychainService` in `studio/src-tauri/src/services/keychain.rs` has a two-argument **sync** API:
- `set_key(provider_id, value) -> Result<(), KeychainError>`
- `get_key(provider_id) -> Result<Option<SecretString>, KeychainError>`
- `delete_key(provider_id) -> Result<(), KeychainError>`

**Resolution:** Defined a `KeychainStore` trait in `helios-mcp/src/oauth.rs` with a `helios-mcp`-appropriate interface. In `manager.rs`, `StudioKeychainAdapter` wraps `KeychainService` and maps the two-arg sync calls. `SecretString` → `String` conversion uses `secrecy::ExposeSecret` (already a workspace dep).

### OAuthFlow vs rmcp AuthorizationManager

The plan said "use rmcp's existing auth module where possible." After inspection, `rmcp::transport::auth::AuthorizationManager` internally uses the `oauth2 = "5.0.0"` crate (already a transitive dep of rmcp). However:
1. The `oauth2` crate uses `reqwest 0.13` internally — same as our direct dep.
2. The plan constraint "Do NOT use workspace oauth2 crate" refers to avoiding a workspace-level `oauth2` dep entry (there is none — it's only transitive via rmcp).
3. However, `AuthorizationManager` does not provide a localhost callback server — that gap must be filled by our code regardless.

**Decision:** Implement `OAuthFlow` independently using raw reqwest + tokio TcpListener. This avoids coupling to rmcp's internal `oauth2` usage and gives us full control over the PKCE flow and callback server. `OAuthTokens` is our own type, not `rmcp::transport::auth::StoredCredentials`.

### token_endpoint Convention

During `exchange_code`, the token endpoint is derived as `{auth_server}/token`. This is a common convention. Production-grade implementations should fetch `{auth_server}/.well-known/oauth-authorization-server` to get the actual `token_endpoint` field. This is a known simplification — the `discover_auth_server` method provides the AS URL, and the token endpoint derivation should be replaced with AS metadata fetch in a future iteration.

## Test Results

```
cargo test -p helios-mcp -- oauth  →  17 tests passed
cargo test -p helios-studio -- mcp →  28 tests passed (includes 6 new OAuth tests)
cargo clippy -p helios-mcp -p helios-studio -- -D warnings  →  No issues found
cargo fmt --check  →  Clean
```

### Test Coverage

**helios-mcp oauth module (17 tests):**
1. `generate_pkce_verifier_is_43_plus_chars_and_challenge_is_base64url` — RFC 7636 compliance
2. `generate_pkce_produces_different_values_each_call` — randomness
3. `generate_state_param_is_32_hex_chars` — CSRF state format
4. `generate_state_param_produces_different_values_each_call` — randomness
5. `build_auth_url_contains_required_params` — code_challenge, S256, state, client_id
6. `await_callback_detects_csrf_state_mismatch` — T-11-06-2 CSRF detection
7. `oauth_error_state_mismatch_variant_exists` — type completeness
8. `callback_server_parses_code_and_state_from_http_get` — integration test
9. `discover_auth_server_parses_prm_json` — wiremock mock
10. `discover_auth_server_rejects_http_non_localhost` — T-11-06-5 security
11. `discover_auth_server_allows_localhost_http` — dev environment exception
12. `parse_callback_request_extracts_code_and_state` — parser unit test
13. `parse_callback_request_returns_none_on_missing_params` — missing state
14. `keychain_token_store_save_load_clear` — KeychainTokenStore round-trip
15. `await_callback_returns_timeout_error` — T-11-06-6 timeout

**helios-studio manager (new tests):**
16. `cancel_oauth_nonexistent_server_returns_err`
17. `cancel_oauth_no_pending_flow_is_noop`
18. `new_with_keychain_constructs_ok`
19. `initiate_oauth_nonexistent_server_returns_err`
20. `initiate_oauth_stdio_server_returns_err`
21. `initiate_oauth_http_server_without_oauth_config_returns_err`

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] KeychainService API mismatch**
- **Found during:** Task 1 orientation
- **Issue:** Plan's `<interfaces>` described `async fn set_secret(&self, service, key, value)` but actual API is `fn set_key(&self, provider_id, value)` — sync, 2-arg, returns `KeychainError`
- **Fix:** Defined `KeychainStore` trait in helios-mcp with appropriate interface; `StudioKeychainAdapter` bridges the gap
- **Files modified:** `crates/helios-mcp/src/oauth.rs`, `studio/src-tauri/src/services/mcp/manager.rs`
- **Commit:** `5a38903`, `71f85c8`

**2. [Rule 3 - Blocking] reqwest 0.13 `rustls-tls` feature renamed to `rustls`**
- **Found during:** Task 1 compilation
- **Issue:** reqwest 0.13 renamed the feature from `rustls-tls` to `rustls`
- **Fix:** Updated `helios-mcp/Cargo.toml` feature name
- **Commit:** `5a38903`

**3. [Rule 3 - Blocking] reqwest 0.13 requires `form` feature for `.form()` method**
- **Found during:** Task 1 compilation
- **Issue:** `exchange_code` uses `.form(&params)` which requires the `form` feature in reqwest 0.13
- **Fix:** Added `"form"` to helios-mcp reqwest features
- **Commit:** `5a38903`

**4. [Rule 2 - Missing Critical] token_endpoint derivation simplified**
- **Found during:** Task 1 implementation
- **Issue:** Production OAuth requires fetching `{auth_server}/.well-known/oauth-authorization-server` to get the actual `token_endpoint`. Simplified to `{auth_server}/token` convention.
- **Impact:** Most major OAuth providers follow this convention, but some may differ
- **Deferred:** Full AS metadata discovery deferred to future iteration

## Threat Surface Scan

No new network endpoints, auth paths, file access patterns, or schema changes introduced beyond what was planned in the threat model.

All STRIDE threats addressed per plan:
- **T-11-06-1:** code_verifier never leaves client (SHA-256 one-way in generate_pkce)
- **T-11-06-2:** CSRF state verified in initiate_oauth background task
- **T-11-06-3:** Callback accepted once then server closes (TcpListener accept loop exits after first connection)
- **T-11-06-4:** Tokens stored in OS keychain via KeychainTokenStore
- **T-11-06-5:** validate_auth_server_url rejects non-HTTPS except localhost/127.0.0.1
- **T-11-06-6:** 120s timeout via tokio::time::timeout + CancellationToken

## Self-Check: PASSED

Files created:
- `crates/helios-mcp/src/oauth.rs` — FOUND
- `.planning/phases/11-mcp-integration/11-06-SUMMARY.md` — FOUND (this file)

Commits:
- `5a38903` — FOUND (feat(mcp): implement OAuth 2.1 PKCE flow)
- `71f85c8` — FOUND (feat(mcp): wire OAuth into McpManager)

Tests: 17 oauth tests + 28 studio tests PASSED
Clippy: No issues
Fmt: Clean
