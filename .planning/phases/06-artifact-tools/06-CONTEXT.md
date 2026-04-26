# Phase 6: Artifact Tools - Context

**Gathered:** 2026-04-25
**Status:** Ready for planning
**Mode:** Auto-generated (autonomous)

<domain>
## Phase Boundary

Register 5 artifact CRUD tools (ArtifactCreate, ArtifactUpdate, ArtifactGet, ArtifactList, ArtifactDiff) as first-class Helios tools in the ToolRegistry. Each tool is backed by an in-memory MVCC store (Lunaris-shaped contract for future drop-in replacement). Tools are dispatched through the standard tool pipeline and produce structured results for the agent loop.

</domain>

<decisions>
## Implementation Decisions

### Crate Structure
- New crate: `helios-tools-artifact` at `crates/helios-tools-artifact/`
- Joins the workspace, layer: tools (same tier as helios-tools)
- Depends on: helios-core (types, traits), helios-tools (ToolRegistry, Tool trait)
- Does NOT depend on helios-engine (tools are registered into engine from outside)

### Artifact Storage (In-Memory MVCC)
- `ArtifactStore` struct with `HashMap<ArtifactId, Vec<ArtifactVersion>>`
- Each version: `{ version_id, content, kind, title, created_by: Agent | User, created_at: HlcStamp, metadata }`
- MVCC: versions are append-only, never mutated
- Lunaris-shaped interface: `store(artifact)`, `recall(artifact_id, at: Option<HlcStamp>)`, `list(filter)`
- Real Lunaris wiring deferred to Phase 9 (Memory Surface)

### Tool Specifications
- **ArtifactCreate**: Input `{kind, title, content}` → creates artifact + first version → returns `{artifact_id, version_id, renderer}` (not full content)
  - `isConcurrencySafe: false`, `interruptBehavior: block`
  - Kind determines renderer: code, markdown, html, react, svg, mermaid, python, json, csv
- **ArtifactUpdate**: Input `{artifact_id, content, description?}` → creates new MVCC version → returns `{version_id, version_number}`
- **ArtifactGet**: Input `{artifact_id, at?: HlcStamp}` → returns full content at version (latest if no timestamp)
- **ArtifactList**: Input `{session_id?, limit?}` → returns bounded summaries (~4KB each) with metadata
- **ArtifactDiff**: Input `{artifact_id, from_version, to_version}` → computes structured hunks → returns `{hunks: Vec<DiffHunk>}`

### ToolRegistry Integration
- All 5 tools implement the `Tool` trait from helios-tools
- Registered via `ToolRegistry::register()` in the engine's tool setup
- JSON Schema input validation via serde + jsonschema
- Tools are `Send + Sync + 'static` (shared across concurrent sessions)

### Diff Algorithm
- Use `similar` crate for line-level diff computation
- `DiffHunk`: `{ op: Insert | Delete | Equal, old_start, old_count, new_start, new_count, content }`
- Structured output suitable for per-hunk accept/reject UI in Phase 8

### Claude's Discretion
- Exact ArtifactStore internal data structure beyond HashMap
- HlcStamp generation strategy for versions
- JSON Schema validation library choice
- Whether to use a trait for ArtifactStore (for future Lunaris swap)

</decisions>

<code_context>
## Existing Code Insights

### Reusable Assets
- `crates/helios-tools/` — Tool trait, ToolRegistry, ToolResult, builtin tools (Bash, Read, Write, etc.)
- `crates/helios-core/src/id.rs` — id_type! macro for ArtifactId, VersionId newtypes
- `crates/helios-core/src/event.rs` — AgentEvent for tool dispatch events
- `crates/helios-engine/src/dispatch.rs` — tool dispatch pipeline

### Integration Points
- ToolRegistry in helios-engine AgentContext — register artifact tools alongside builtins
- ArtifactManager stub in studio/src-tauri/src/app_state.rs — replace with real ArtifactStore
- StudioEvent::ArtifactCreated / ArtifactUpdated — already defined, need to emit from tools

</code_context>

<specifics>
## Specific Ideas

- Use `similar` crate for diff (well-maintained, supports line/word/char granularity)
- ArtifactStore behind a trait (`ArtifactPort`) for clean Lunaris swap later
- Version numbering: monotonic u32 per artifact (1, 2, 3...) alongside HlcStamp

</specifics>

<deferred>
## Deferred Ideas

- Lunaris MVCC backend (Phase 9)
- Artifact streaming for large content (v1.1)
- Binary artifact support (images, PDFs) — v1.1

</deferred>
