# Deferred MCP follow-ups

Items out of scope for this w2 pass that the task spec requested or
implied. Each has a clear path forward; none block v0.1.0-alpha MCP as a
working client for stdio + plain HTTP servers.

## 1. OAuth 2.1 authorization-code + PKCE (invariant 5)

**Status:** connect path returns `McpError::OAuthRequired` (exit code 22)
when `oauth` is set on an HTTP server. No interactive flow yet.

**Path forward:** `rmcp 1.5` exposes `rmcp::transport::auth::{
AuthorizationManager, OAuthState, CredentialStore }` implementing the
RFC 6749 + RFC 7636 flow. The Forgecode reference at
`forgecode/crates/forge_infra/src/mcp_client.rs:262-407` is the blueprint:

1. Implement `CredentialStore` writing to
   `~/.config/helios/mcp-tokens.json` mode 0600, serializing tokens as
   `secrecy::SecretString` wrappers.
2. `AuthorizationManager::new + set_credential_store + initialize_from_store`
   for refresh-on-401.
3. For first-time auth, stand up a local callback HTTP listener
   (port derived from `redirect_uri`), open the browser via `open` crate,
   wait for the code+state, call `OAuthState::handle_callback`, persist.

The task spec names "device-code flow" — MCP 2025-03-26 mandates
**authorization_code** (see the MCP auth SEP); device code is not a
defined MCP transport. Switching to authorization_code when the time
comes is correct per the spec.

## 2. Custom HTTP header forwarding on the streamable-HTTP transport

**Status:** `HttpTransport::headers` are accepted by the config serde
surface but **not** forwarded to rmcp. A WARN logs on connect if any
headers are present.

**Root cause:** `rmcp 1.5` builds its own `reqwest::Client` internally
against `reqwest = 0.13`; the Helios workspace pins `reqwest = 0.12`.
Attempting to pass a workspace-constructed client tripped
`StreamableHttpClient` trait-not-implemented errors because there are
two distinct `reqwest` types in the dep tree.

**Path forward:** either bump the workspace `reqwest` to `0.13`, or add
a `reqwest = "0.13"` **direct** dep to `helios-mcp` and construct the
client there. The latter is lower-risk (leaves provider/eval reqwest
unchanged). `StreamableHttpClientTransport::with_client(&reqwest_013,
cfg.default_headers(map))` then works.

## 3. `tools/list_changed` hot-swap wiring (invariant 6)

**Status:** `McpRegistry` already implements atomic hot-swap
(`install`, `replace_server`, `drop_server`), and `snapshot`
is stable across a swap — the primitives are tested.

**Missing:** subscribing to the `notifications/tools/list_changed`
server-sent event and calling `McpRegistry::replace_server(...)` from
the subscriber. rmcp exposes `RunningService::peer().on_notification`
style handlers — the shortest path is a background task spawned in
`McpClient::connect` that re-runs `list_tools` on every
`tools/list_changed` and invokes the registry.

## 4. Integration tests (≥6)

**Status:** unit tests ≥20 land in this pass (27 passing across
`helios-mcp` + `helios-tools` `with_mcp` + `helios-cli` mcp subcommand).

**Missing:**

- wiremock-backed streamable-HTTP integration tests.
- Python subprocess stdio integration test (skip-if-no-python).

The unit suite exercises the non-rmcp surfaces (namespacing, registry
semantics, truncation, timeout/cancel, collision WARN, config
round-trip, CLI add/remove file semantics). rmcp's in-memory transport
needs the `server` feature plus a minimal server impl which expanded
scope beyond this session.

## 5. CLI exit-code mapping for McpError

**Status:** `McpError::exit_code()` is defined; `helios mcp test`
currently maps all `McpError` into `HeliosError::Model(ModelError(...))`,
so exit code is 1 rather than 21/22.

**Path forward:** thread `McpError` through a dedicated
`HeliosError::Mcp(McpError)` variant (requires a helios-core edit,
which is out of scope for this pass), or special-case the CLI dispatch
to inspect the inner error text. Either works.

## 6. Default timeout not yet wired through the tool dispatcher

`McpTool` uses the per-server timeout from config. What is still
deferred: a CLI-level `--mcp-timeout-ms` override and surfacing the
timeout in `helios mcp list` output.
# W1 TUI Redesign — Deferred Upstream Asks

This file tracks design-brief work that requires changes outside the
`helios-tui` / `helios-cli` scope boundary. Each entry lists the
affected upstream crate and the minimum API needed to unlock the
widget.

## 1. Checkpoint scrubber → `helios-memory::MemoryPort::as_of`

The `CheckpointSource` trait in `crates/helios-tui/src/panes/scrubber.rs`
is currently satisfied by an `InMemoryCheckpointSource` stub. Real
session-history navigation needs:

- A `helios-memory` adapter that maps `HlcStamp` → `Checkpoint { label,
  description }`.
- Wiring in `App` so `←` / `→` / `Space` / `0` keys route through
  `MemoryPort::as_of` and redraw the transcript at the selected frame.

Out of scope for W1 (scope boundary pinned `helios-memory` as read-only).

## 2. Sparkline cost source → engine event stream

`SparklineState::push` currently accepts arbitrary `f64` cost samples.
The production wire-up needs `helios-engine` to emit per-turn cost
events that the TUI sink can consume. Today the only cost signal in
`AgentEvent` is the session-end scorecard, which is too coarse. Upstream
ask: add `AgentEvent::CostDelta { usd: f64 }` or equivalent.

## 3. Sun prompt state machine → App wiring

The `SunPrompt` / `SunPromptPane` widgets ship in
`panes/sun_prompt.rs` but are not yet routed through the `App` draw
pipeline. Adding a `sun_prompt: SunPrompt` field to `App` and driving
its state from `AppState` transitions is a follow-up; this W1 landing
locks the widget API surface so that change is purely additive.

## 4. Gutter wiring in input pane

Same pattern as (3): `GutterPane` is the widget, but the input pane
does not yet reserve a left column for it. Because the current
five-pane layout was shipped and we are holding the scope boundary,
the gutter integration is a `render.rs` concern for a subsequent PR.

## 5. Theme threading through every pane

`Theme::default()` is consulted inside widgets that need colors today.
A future pass should thread a single `Theme` instance from `TuiConfig`
through `App` so `--contrast high` / `--colorblind` propagate uniformly.
The new widgets (`Gutter`, `SunPrompt`, `Sparkline`, `Scrubber`) accept
an explicit `Theme` argument; the legacy widgets read `Theme::default()`
which resolves off process env.

## 6. Scrubber keybindings

The brief calls for `←` / `→` / `Space` / `0` keys bound to the
scrubber. The state-machine methods (`step_back`, `step_forward`,
`toggle_play`, `jump_now`) exist; the keymap entries are deferred to
the same follow-up that adds the `sun_prompt` field to `App`.
