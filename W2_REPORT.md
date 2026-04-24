# W2 MCP Integration Report

Branch: `w2-mcp-fresh`  (worktree `/Users/tindang/workspaces/tind-repo/helios-w2`)
Base: `95d2d24 docs(planning): bump .planning pointer — 09-09 input cursor SUMMARY`

## 1. Crate structure

New crate: `crates/helios-mcp/`

```
helios-mcp/
├── Cargo.toml          # rmcp 1.5 + arc-swap + secrecy + tokio + ...
└── src/
    ├── lib.rs          # public re-exports
    ├── client.rs       # McpClient + McpClientHandle, stdio/http connect,
    │                   # call-tool with timeout+cancel+retry, shutdown 5s deadline
    ├── config.rs       # McpServerConfig, Transport {Stdio, Http, Ws-stub},
    │                   # StdioTransport, HttpTransport, OAuthConfig,
    │                   # McpServersBlock
    ├── error.rs        # McpError enum + exit_code() 21 / 22 / 1
    ├── registry.rs     # McpRegistry (ArcSwap<HashMap>) with install /
    │                   # replace_server / drop_server / snapshot
    ├── tool.rs         # McpTool impl of helios_core::traits::Tool
    │                   # + namespace_tool + parse_mcp_name + 256K truncation
    └── transport.rs    # build_client_info helper (rmcp `ClientInfo`)
```

Workspace `Cargo.toml` updated to include `crates/helios-mcp`.

`helios-tools` gains an **opt-in** `mcp` cargo feature forwarding to
`helios-mcp`. Default builds are unchanged and don't pay the `rmcp`
dep cost.

`helios-cli` now depends on `helios-tools` with `features = ["mcp"]`
and on `helios-mcp` directly for the new subcommand handler in
`crates/helios-cli/src/cli/mcp.rs`.

## 2. Public API surface

### helios-mcp

```rust
// Client
pub struct McpClient { /* owns rmcp service */ }
impl McpClient {
    pub fn new(config: McpServerConfig) -> Self;
    pub fn handle(&self) -> McpClientHandle;
    pub fn name(&self) -> &str;
    pub fn config(&self) -> &McpServerConfig;
    pub async fn connect(&self) -> McpResult<()>;
    pub async fn list_tools(&self) -> McpResult<Vec<McpToolAdvertisement>>;
    pub async fn shutdown(&self);
}

#[derive(Clone)]
pub struct McpClientHandle { /* cheap Arc clone */ }
impl McpClientHandle {
    pub fn server_name(&self) -> &str;
    pub fn default_timeout(&self) -> Duration;
    pub async fn call_tool(
        &self, tool: &str, input: Value, timeout: Duration,
        cancel: CancellationToken,
    ) -> McpResult<(Value, bool)>;

    // test helper — constructs a disconnected handle without touching rmcp
    pub fn disconnected_for_test(name: impl Into<String>) -> Self;
}

// Registry — ArcSwap-backed; hot-swap atomic.
pub struct McpRegistry { /* ... */ }
impl McpRegistry {
    pub fn install(&self, tools: impl IntoIterator<Item = Arc<McpTool>>);
    pub fn replace_server(&self, server: &str, ...);
    pub fn drop_server(&self, server: &str);
    pub fn snapshot(&self) -> Arc<HashMap<String, Arc<McpTool>>>;
    pub fn resolve(&self, namespaced: &str) -> Option<Arc<McpTool>>;
    pub fn all_schemas(&self) -> Vec<ToolSchema>;
    pub fn len(&self) -> usize;
    pub fn is_empty(&self) -> bool;
}

// Tool bridge
pub struct McpTool { /* wraps rmcp tool + handle */ }
impl McpTool { pub fn new(server, tool, description, schema, handle, timeout, concurrency_safe); ... }
impl helios_core::traits::Tool for McpTool { /* mcp__<server>__<tool> name */ }

pub fn namespace_tool(server: &str, tool: &str) -> String;   // mcp__<server>__<tool>
pub fn parse_mcp_name(name: &str) -> Option<(&str, &str)>;

// Config
pub struct McpServersBlock { pub mcp_servers: Vec<McpServerConfig> }
pub struct McpServerConfig { name, transport, disable, timeout_ms, concurrency_safe }
pub enum Transport { Stdio(StdioTransport), Http(HttpTransport), Ws /* serde skip */ }
pub struct StdioTransport { command, args, env, cwd }
pub struct HttpTransport { url, headers, oauth }
pub struct OAuthConfig { scopes, redirect_uri }
pub const DEFAULT_TIMEOUT_MS: u64 = 120_000;

// Error — CLI-04 friendly exit codes
pub enum McpError { Service, Connect, OAuthRequired, Timeout, Cancelled,
                    ToolNotFound, BuiltinShadow, Config, Io, Json, Unsupported }
impl McpError { pub fn exit_code(&self) -> i32; } // 21 | 22 | 1
```

### helios-tools (new, gated)

```rust
#[cfg(feature = "mcp")]
impl ToolRegistry {
    pub fn with_mcp(self, mcp: &helios_mcp::McpRegistry) -> (Self, usize);
    // Returns (merged registry, accepted count).
    // MCP tools whose namespaced name collides with a builtin are
    // REFUSED with a WARN log — the builtin wins.
}
```

### helios-cli

- `Commands::Mcp { action: McpCmd }` — new top-level variant.
- `McpCmd` enum: `List`, `Add { name, stdio?, http? }`,
  `Remove { name }`, `Test { name }`.
- `Settings::mcp_servers: Vec<McpServerConfig>` — new field.
- Loader: `concat_mcp_servers_across_layers` preserves layer order.

## 3. Transport coverage

| Transport | Status | Notes |
|-----------|--------|-------|
| stdio (TokioChildProcess) | **working** | `kill_on_drop(true)`, stderr drained in background task. |
| streamable-http (rmcp built-in client) | **working (no auth)** | Headers: deferred (reqwest 0.12 vs 0.13 skew). |
| HTTP + OAuth | **stub** — surfaces `McpError::OAuthRequired` (exit 22). | Full rmcp OAuth wiring deferred; see DEFERRED.md §1. |
| WebSocket | deferred (serde-skipped `Ws` variant placeholder) | Not in scope for v0.1.0-alpha. |

## 4. Test counts

```
helios-mcp (--all-features)      : 27 tests passing
helios-tools (--features mcp)    : 106 tests passing (+1 vs base for
                                   with_mcp collision test)
helios-cli (--all-features)      : 46 tests passing (+2 for mcp
                                   add/remove cycle)

Total workspace (cargo test --workspace):
  666 passing (+25 vs the 641 baseline).
  1 pre-existing failure unrelated to this pass:
    helios-eval::scorecard_metadata::alpha_template_contains_all_metadata_field_names
    — requires `.planning/scorecards/alpha-template.md` from the .planning
      submodule, which is empty in this worktree. Confirmed by running the
      same test on the pre-change tree: same failure, same cause. No MCP
      code path reaches helios-eval; the failure is environmental.
```

## 5. Quality gates

- `cargo fmt --check -p helios-mcp -p helios-tools -p helios-cli`: clean.
- `cargo clippy -p helios-mcp -p helios-tools -p helios-cli --all-features -- -D warnings`:
  clean on Helios crates. Two unused-import warnings are emitted by
  upstream lunaris; not in scope.
- `cargo test -p helios-mcp --all-features`: 27 passing.
- `cargo test --workspace`: 666 passing / 1 pre-existing unrelated failure.
- `cargo check --workspace`: clean.

## 6. Invariant adherence

| # | Invariant | Status |
|---|-----------|--------|
| 1 | Namespacing `mcp__<server>__<tool>` | MET — `namespace_tool` is the single writer; unit test pins. |
| 2 | Builtin shadowing prevented | MET — `ToolRegistry::with_mcp` WARNs + drops; unit test pins. |
| 3 | Max-result-size 256 KiB → disk | MET (with deviation) — written to `std::env::temp_dir()/helios/mcp-results/<call_id>.json`; `ToolEvent::Progress` emitted + truncated inline payload carries `truncated:true, path, total_bytes, returned_bytes, content`. Deviation: the task spec named a `ToolEvent::ResultTruncated` variant which does not exist in `helios_core::tool::ToolEvent` (variants: Started/Progress/Output/Finished). Scope boundary forbids editing core, so the Progress + JSON-sentinel form is the safest-consistent interpretation. |
| 4 | Timeouts + retries + cancellation | MET — `tokio::time::timeout` + `CancellationToken` biased select + up to 3 exponential-backoff retries on transient rmcp errors (base 100 ms). |
| 5 | OAuth 2.1 | **DEFERRED** — stub returns `McpError::OAuthRequired` (exit 22). Clean path via rmcp's `AuthorizationManager` + `OAuthState`; see DEFERRED.md §1. Task spec said "device-code flow" — MCP 2025-03-26 mandates authorization_code, so the forward fix is authorization_code + PKCE. |
| 6 | Hot-swap on `tools/list_changed` | PARTIAL — `McpRegistry` primitives (replace_server, snapshot-stability) are complete and tested. Subscription to the rmcp notification and the callback into `replace_server` is deferred. DEFERRED.md §3. |
| 7 | Default `is_concurrency_safe = false` | MET — `McpTool` returns the config flag which defaults `false`. |
| 8 | Graceful shutdown on Drop (5 s deadline) | MET — `McpClient::shutdown` calls `RunningService::cancel` under a 5 s `tokio::time::timeout`, drops the transport (`kill_on_drop`) on timeout; `Drop` impl spawns a fire-and-forget under the same deadline when a tokio runtime is current. |

## 7. Scope boundaries honored

- **Not modified:** `helios-core`, `helios-engine`, `helios-memory`,
  `helios-provider`, `helios-sandbox`, `helios-eval`, `helios-tui`.
- **Modified:** `helios-tools` (Cargo.toml + registry.rs — `mcp`
  feature + `with_mcp` method), `helios-cli` (new `mcp` subcommand
  module, `Settings.mcp_servers`, new `Mcp` command variant).
- **Not touched:** `.planning/` (submodule).

## 8. Deferred upstream asks

See `DEFERRED.md` at the worktree root. Summary:

1. OAuth 2.1 authorization-code + PKCE via `rmcp::transport::auth`.
2. Custom HTTP header forwarding — needs workspace reqwest bump to 0.13
   OR direct `reqwest 0.13` dep in helios-mcp.
3. `notifications/tools/list_changed` subscription wiring.
4. rmcp in-memory integration tests + wiremock HTTP tests + Python
   stdio subprocess integration test.
5. Thread `McpError` → `HeliosError` directly so exit codes 21 / 22
   propagate without manual `ModelError` wrapping in the CLI dispatch.
6. CLI-level `--mcp-timeout-ms` override + `list` output enrichment.

## 9. Commits landed

1. `feat(mcp): add helios-mcp crate and wire into ToolRegistry` — crate
   skeleton, client, transport, registry, tool, error, config, ToolRegistry
   `with_mcp` feature gate. 23 unit + 1 cross-crate test.
2. `feat(cli): add helios mcp {list,add,remove,test} + [mcp_servers]
   settings` — CLI subcommand tree, settings loader array-concat,
   cargo wiring, DEFERRED.md. +2 tests.

Both commits use the Helios project commit message convention with
`author: Tin Dang` footer. No `--no-verify` used.
