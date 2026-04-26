# Phase 11: MCP Integration - Context

**Gathered:** 2026-04-26
**Status:** Ready for planning
**Mode:** Auto-generated (autonomous)

<domain>
## Phase Boundary

Connect external MCP servers (stdio + Streamable HTTP with OAuth 2.1 PKCE) and expose 3 in-process MCP servers (artifact, session, memory) so any MCP-aware client (Claude Desktop, Cursor, etc.) can interact with Helios artifacts, sessions, and memory. Settings UI for server configuration with connection state machine. Tool name namespacing with deny rules.

This phase adds MCP as a protocol layer. The existing artifact, session, and memory services (Phases 6, 4, 9) become accessible via MCP tool calls. External MCP servers become available as tools in the agent loop.

</domain>

<decisions>
## Implementation Decisions

### MCP Client — External Servers (MCP-01)
- Two transport types: stdio (child process) and Streamable HTTP (remote)
- Exponential backoff reconnect: 5 attempts, 1s → 2s → 4s → 8s → 30s
- Only remote (HTTP) transports reconnect; stdio terminal failure is permanent (process died)
- Client implemented in Rust (studio/src-tauri/src/services/mcp_client.rs)
- Each server gets its own client instance managed by McpManager
- Connection lifecycle: connect → capability negotiation → tool/resource discovery → ready

### OAuth 2.1 PKCE Flow (MCP-02)
- For HTTP MCP servers requiring authentication
- RFC 9728 Protected Resource Metadata discovery
- Dynamic Client Registration (DCR)
- PKCE authorization with code_verifier/code_challenge
- Token exchange and refresh
- Tokens stored in OS keychain via tauri-plugin-keychain (already used for API keys in Phase 5)
- OAuth flow opens system browser, callback via deep link or localhost redirect

### MCP Server Config UI (MCP-03)
- Settings → MCP Servers section
- Add server: name, transport type (stdio/http), command/URL, args/headers
- Per-server status indicator: Connected (green) / Failed (red) / NeedsAuth (amber) / Pending (gray) / Disabled (muted)
- Test connection button with inline result
- Remove server with confirmation
- Config persisted in project settings (not global by default)

### In-Process MCP Servers (MCP-04)
- 3 servers: helios-artifact, helios-session, helios-memory
- Implemented via tokio mpsc InProcessTransportPair (no network overhead)
- Registered in ToolRegistry under namespaced names
- Each server wraps the corresponding existing service (ArtifactPort, SessionManager, MemoryService)

### helios-artifact Server (MCP-05)
- 5 verbs: artifact_list, artifact_get, artifact_create (with approval), artifact_update (with approval), artifact_history
- artifact_create and artifact_update require user approval (DEFAULT tier from Phase 10)
- Wraps ArtifactPort from helios-tools-artifact crate

### Tool Name Namespacing (MCP-09)
- Pattern: `mcp__<server_name>__<tool_name>`
- Deny rule prefix matching: `mcp__server1` blanket-denies all tools from that server
- Capability gating: skip tool/resource/prompt fetch if server doesn't advertise capability
- Namespacing prevents tool name collisions between servers

### Backend Architecture
- New service: `McpManager` in studio/src-tauri/src/services/mcp.rs
- Manages all MCP server connections (external + in-process)
- IPC commands: mcp_list_servers, mcp_add_server, mcp_remove_server, mcp_test_server, mcp_get_tools
- StudioEvent::McpServerStatusChanged for real-time UI updates
- McpServerConfig stored in project settings JSON

### Studio v1 Simplifications
- MCP protocol implementation: use `mcp-sdk` crate if available, otherwise minimal JSON-RPC 2.0 client
- In-process servers: simplified tool registration without full MCP protocol overhead
- OAuth flow: basic PKCE implementation without full DCR (hardcode client_id for known providers)
- Resource and prompt capabilities: tool-only in v1, resources/prompts deferred

### Claude's Discretion
- MCP SDK crate choice (mcp-sdk vs custom JSON-RPC client)
- InProcessTransportPair implementation details (tokio mpsc channel size, backpressure)
- OAuth redirect handling (deep link vs localhost server)
- Server config persistence format (JSON in project dir)
- Connection state machine transition logic
- Tool discovery caching strategy

</decisions>

<code_context>
## Existing Code Insights

### Reusable Assets
- `crates/helios-tools-artifact/src/port.rs` — ArtifactPort trait for helios-artifact server
- `studio/src-tauri/src/services/memory.rs` — MemoryService for helios-memory server
- `studio/src-tauri/src/ipc/session.rs` — Session management for helios-session server
- `studio/src-tauri/src/services/keychain.rs` — OS keychain for OAuth token storage
- `studio/src-tauri/src/services/resilience.rs` — CircuitBreaker pattern for reconnect
- `studio/src-ui/src/components/settings/SettingsOverlay.tsx` — Settings UI integration point
- `studio/src-tauri/src/events/mod.rs` — StudioEvent for McpServerStatusChanged

### Integration Points
- AppState → add McpManager
- SettingsOverlay → add MCP Servers tab
- events/mod.rs → add McpServerStatusChanged variant
- lib.rs → register mcp_* IPC commands

</code_context>

<specifics>
## Specific Ideas

- Use `jsonrpc-core` for JSON-RPC 2.0 message framing
- InProcessTransportPair as two mpsc channels (request/response) wrapped in a Transport trait
- McpServerConfig as a simple JSON array in .helios/mcp-servers.json per project
- Connection state machine as a Rust enum with transition methods
- OAuth PKCE using `oauth2` crate with tauri deep link plugin for callback

</specifics>

<deferred>
## Deferred Ideas

- MCP Resources and Prompts (v1.1 — tool-only in v1)
- Full Dynamic Client Registration for OAuth (v1.1)
- helios-session server verbs: list, get, fork (MCP-06, v1.1)
- helios-memory server verbs: search, timeline (MCP-07, v1.1)
- MCP server marketplace/discovery (v2.0)
- Server-to-server communication (v2.0)

</deferred>
