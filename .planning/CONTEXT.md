# Helios Context

The shared vocabulary for Helios v1.0 (engine + Studio). This document is the single source of truth for terms used in `PROJECT.md`, `Helios_blueprint_v1.0_unified.md`, code, and conversation. When a doc, commit message, or chat uses one of these words, this is what it means. Aliases listed under `_Avoid_` are not allowed in new docs or code.

Single context for now. Promote to `CONTEXT-MAP.md` if/when bounded contexts split (likely candidates: Memory, Artifact, Extensibility once each grows past one crate boundary).

## Language

### Workspace & lifecycle

**Project**:
A user-chosen folder on disk that is the unit of scope for sessions, settings, memory, skills, and artifacts; identified by its absolute path and contains a `.helios/` directory.
_Avoid_: workspace, repo, app, root.

**Conversation**:
A user-facing chat thread; the lineage of one or more **Sessions** that share a `ConversationId` and a single **Scratchpad**.
_Avoid_: thread, chat, dialog, transcript.

**Session**:
One runtime execution of `helios-core::Session<S>` typestate, owning its own tokio task, event channel, plan tree, and `SessionId`; a Conversation can fork or resume into a new Session, but a Session never spans Conversations.
_Avoid_: run, execution, agent run, instance.

**Scratchpad**:
The per-Conversation AI notebook (`HeliosScratchpad` recipe) — a 4 KB, always-pinned, HLC-versioned markdown document persisted both at `<project>/.helios/scratchpads/<conversation-id>.md` and in Moon, shared across every Session of its Conversation.
_Avoid_: notebook, notes, scratch, memo, working memory.

### The loop

**Loop**:
The four-phase agent runtime: **Plan → Act → Verify → Reflect**. Mandatory in Studio mode (no `--skip-verify`); the substrate every Helios feature stands on.
_Avoid_: pipeline, flow, cycle, agent loop.

**Plan / Act / Verify / Reflect**:
The four phase names. Use exactly these words. Each phase has a typed input/output contract (see blueprint §5).
_Avoid_: research/code/test/review, think/do/check/learn.

**PlanNode**:
One step in a Plan tree; the unit dispatched into Act.
_Avoid_: step, task, action.

**Verifier**:
A `Send + Sync + 'static` trait impl run by the Verify phase; produces `VerifyReport`. Default impl is `TestRunnerVerifier`.
_Avoid_: validator, checker, test runner (the type — but "tests" is fine).

### Memory

**Memory**:
The Helios memory system as a whole — the API (Lunaris), the substrate (Moon), and the recipes layered on top.
_Avoid_: store, db, cache, history.

**Lunaris**:
The bi-temporal memory facade (sibling crate) that Helios consumes via `helios-memory::LunarisPort`. Owns `Episode`, `Recall`, `Consolidator`, recipes.
_Avoid_: memory layer, memory db.

**Moon**:
The Redis-compatible MVCC key/value substrate (sibling crate) that Lunaris uses for storage. Helios never talks to Moon directly.
_Avoid_: storage, redis, kv.

**Episode**:
The atomic unit of memory in Lunaris: HLC-stamped, MVCC-versioned, scoped to a Session and (transitively) a Conversation and Project.
_Avoid_: event (event = engine bus event, different thing), entry, record.

**Recipe**:
A typed write/recall pattern over Lunaris. Helios v1.0 designs 11 (see blueprint §7) and ships 5: HeliosScratchpad, EpisodicLog, ConversationDigest, ArtifactHistory, ProjectKnowledge.
_Avoid_: pattern, template, kind.

**HLC**:
Hybrid Logical Clock — the timestamp every Episode and MVCC value is keyed by. Enables "as-of" recall.
_Avoid_: timestamp, version (when used loosely), clock.

### Engine runtime

**EngineEvent**:
A typed message published to the engine's `tokio::sync::broadcast` bus. Single source of truth for tool calls, model tokens, plan/verify/reflect signals, hook firings, memory writes.
_Avoid_: message, notification, signal (when generic).

**StudioEvent**:
The projected, frontend-shaped subset of `EngineEvent` delivered to the UI over Tauri `Channel<T>`. Distinct type — never an alias.
_Avoid_: UI event, tauri event.

**Sandbox**:
The execution-isolation primitive (`microsandbox` in v1.0; `LocalPtySandbox` macOS dev fallback). Every Bash and Verifier execution runs inside one. No exceptions.
_Avoid_: container, vm, runner.

**StreamWatchdog**:
The 45 s idle-timeout guard on every active model stream; emits `:ping` keepalive every 15 s; raises `StreamStalled` on miss.
_Avoid_: timeout, watcher, monitor.

### Provider & Model

**Provider**:
A vendor of LLM inference (e.g., Anthropic, OpenAI, Gemini, Ollama, vLLM, OpenAI-compat). One Provider serves many Models.
_Avoid_: vendor, backend, host.

**Model**:
A specific inference target (e.g., `claude-opus-4-7`, `gpt-5`, `gemma-3:27b`); implementation behind `helios-provider::Model` trait.
_Avoid_: llm, ai, engine (when meaning the model).

**TwoTierModel**:
The default routing composite `TwoTierModel<Planner, Executor>` where Planner runs Plan/Reflect and Executor runs Act.
_Avoid_: model pair, dual model.

### Tools, Skills, Agents

**Tool**:
A Rust-defined callable surfaced to the agent (Read, Write, Edit, Grep, Bash, ArtifactCreate, …). Lives in `helios-tools` or in-process MCP servers; invoked by the Executor model in Act.
_Avoid_: function, command (slash command is different), action.

**Skill**:
A markdown extensibility unit (`SKILL.md` + frontmatter, project-level under `.helios/skills/<name>/` or user-level under `~/.helios/skills/<name>/`); model-invoked, claude-code-shaped.
_Avoid_: prompt, persona, recipe (recipe is memory).

**Agent**:
A named persona configured by the user (`<name>.md` in `.helios/agents/`) with its own context window and default model selection; spawnable by `@<name>` mention or `/agent <name>`.
_Avoid_: bot, character, role.

**Subagent**:
A child Session forked off a parent Session for delegated work, with isolated context, scoped Recipes, a typed `SubagentBrief` in and a typed `SubagentSummary` out; spawnable by planner-auto or user-explicit invocation.
_Avoid_: worker, child agent, helper.

**Slash command**:
A user- or project-defined shortcut prefixed by `/` (e.g., `/compact`, `/scratch`); markdown file under `.helios/commands/` or `~/.helios/commands/`.
_Avoid_: command (ambiguous), shortcut.

**Hook**:
A shell command invoked on a typed engine event (`PreToolUse`, `PostToolUse`, `UserPromptSubmit`, `SessionStart`, `Stop`, …) configured in `.helios/hooks/hooks.json`. Command handler only in v1.0; Wasm deferred.
_Avoid_: callback, listener, trigger.

**Plugin**:
A packaged bundle of Skills, Slash commands, Agents, and Hooks distributed as one unit; lives under `.helios/plugins/<name>/plugin.toml`. The marketplace consumes plugins.
_Avoid_: extension, addon.

**Output style**:
A markdown-defined formatting profile applied to assistant responses; lives under `.helios/output-styles/<name>.md`. Claude-code-shaped.
_Avoid_: theme, format, template.

### Artifact

**Artifact**:
A Helios-managed, MVCC-versioned content unit (one of nine kinds: Markdown, Code, DOCX, XLSX, PPTX, PDF, Mermaid, SVG, .ipynb) stored under `<project>/.helios/artifacts/<artifact-id>/` and tracked by a gitoxide repo at `<project>/.helios/artifacts/.git/`.
_Avoid_: file (a file is a generic disk file, not necessarily an artifact), document, output.

**File**:
A generic disk file owned by the user inside their Project — typically source code in the project's main `.git/` repo. A File can become the source for an Artifact, but is not itself an Artifact.
_Avoid_: artifact (when meaning user files).

**VersionRef**:
A reference to one Artifact version, always a gitoxide commit oid (no other shape).
_Avoid_: version, snapshot id, revision.

**ArtifactSnapshot**:
The materialized content + metadata of an Artifact at a `VersionRef`.
_Avoid_: snapshot (alone), version content.

### Settings & sync

**Settings cascade**:
The four-level resolution order, lowest to highest precedence: `~/.helios/settings.json` (user) → `<project>/.helios/settings.toml` (project, git-tracked) → `<project>/.helios/.local.toml` (machine-local, gitignored) → in-Session overrides.
_Avoid_: config layers, precedence chain.

**HELIOS.md**:
The project memory file at `<project>/.helios/HELIOS.md`; always loaded into the Plan-phase prompt prefix; the project's "what to know about this codebase" canon. Claude-code-shaped (CLAUDE.md analog).
_Avoid_: project README (different), notes.

**BYOK**:
Bring-Your-Own-Key. All API keys live in the OS keychain via `tauri-plugin-keychain`; settings hold only keychain references, never plaintext secrets.
_Avoid_: API key (use BYOK when discussing the model).

## Relationships

- A **Project** contains 0..N **Conversations**.
- A **Conversation** contains 1..N **Sessions** and exactly one **Scratchpad**.
- A **Session** runs one **Loop** (Plan → Act → Verify → Reflect, possibly many cycles) and owns 0..N **Subagents**.
- A **Subagent** is itself a child **Session** with isolated context.
- The **Loop** emits **EngineEvents** onto the bus; the Memory writer turns each into one or more **Episodes**.
- An **Episode** belongs to exactly one **Session**, transitively to one **Conversation** and one **Project**, and is queryable via 0..N **Recipes**.
- A **Recipe** indexes/projects **Episodes** stored in **Lunaris**, which persists to **Moon**.
- An **Artifact** is owned by one **Project**; its history is N **VersionRefs** in the gitoxide artifact repo.
- A **Tool** is invoked from **Act**; its outcome becomes an **Episode** (`ToolOutcomes` recipe) and may produce an **ArtifactSnapshot**.
- A **Skill** / **Agent** / **Slash command** / **Hook** / **Plugin** / **Output style** are each loaded from the **Settings cascade** (user → project) and registered on Session start.
- A **Provider** offers 1..N **Models**; a **TwoTierModel** composes two **Models** for Plan/Reflect vs Act.
- **EngineEvent** flows engine → bus; **StudioEvent** is projected from EngineEvent and flows backend → UI via Tauri Channel.

## Example dialogue

> **Tin:** "When the user opens session B three days after session A in the same chat, the agent should already know what we decided."
>
> **Helios:** "You mean both Sessions belong to the same **Conversation** — same `ConversationId`, same **Scratchpad** — so when Session B starts, the `LunarisPort` loads that Conversation's Scratchpad into the Plan-phase context. The two Sessions are independent runtimes; the Conversation is what carries the memory."
>
> **Tin:** "Right. And the agent's notes?"
>
> **Helios:** "The Scratchpad is one specific **Recipe** (`HeliosScratchpad`) — the AI's notebook, persisted both to disk and Moon. The other 4 v1.0 recipes (`EpisodicLog`, `ConversationDigest`, `ArtifactHistory`, `ProjectKnowledge`) layer different views over the same Episode stream. The Scratchpad is pinned through every compaction; the others get retrieved on demand."
>
> **Tin:** "And if I ask 'show me what we changed in the pricing page'?"
>
> **Helios:** "That's an **Artifact** lookup. The pricing page is one Artifact with N **VersionRefs** in the gitoxide artifact repo at `.helios/artifacts/.git/`. The `ArtifactHistory` Recipe indexes those versions with semantic descriptions, so the planner can answer 'changed' over a time range with a hybrid recall, then surface the diff per `VersionRef`."

## Flagged ambiguities

- **"Workspace" vs "Project"** — the existing `Helios_blueprint_v1.0.md` (pre-unified) used "workspace" in some places to mean what we now call **Project**. **Resolution:** Project is canonical; "workspace" is reserved for the Cargo workspace and the JS pnpm workspace, which are not user-facing concepts. The unified blueprint (§4) follows this rule.

- **"Session" vs "Conversation"** — code currently has only `SessionId`; `crates/helios-core/src/traits.rs:281` and `crates/helios-core/src/memory.rs:63` key the Scratchpad and memory traits by `session_id`. The unified blueprint (§7) introduces `ConversationId` as a supra-Session primitive that owns the Scratchpad. **Resolution:** the blueprint definition wins going forward; `ConversationId` becomes a first-class id newtype in `helios-core::id`; `ScratchpadPort` re-keys to `conversation_id`; `SessionMeta` gains a `conversation_id: ConversationId` field; existing single-Session usage continues to work because forking is opt-in. v1.0 work item — will require a phase task and migration of `helios-core` traits + `LunarisPort`. ADR worthy (see ADR proposals).

- **"Event" overload** — both bus events (`EngineEvent`) and memory units (`Episode`) get called "events" in casual speech. **Resolution:** never use bare "event" in docs or commit messages; always say `EngineEvent` or `Episode`. `StudioEvent` is the third distinct type and must be named explicitly when discussing the UI boundary.

- **"Recipe" vs "Skill" vs "Agent"** — three different extensibility-shaped concepts. **Resolution:** Recipe = memory primitive (Rust). Skill = markdown extensibility unit (model-invoked). Agent = named persona. They never collapse; each has its own directory under `.helios/`.

- **"Artifact" vs "File"** — an Artifact is Helios-managed (gitoxide MVCC, indexed by `ArtifactHistory`). A File is generic user content in the Project tree. **Resolution:** never use them interchangeably. A user's source code is files; a generated React component the user iterates on through chat is an Artifact. Some flows promote a File to an Artifact (the `ArtifactCreate` tool can ingest a file), but the Artifact then has its own MVCC history independent of the user's `.git/`.

- **"Model" used for both `Model` trait impls and the abstract concept** — code is fine (`Arc<dyn Model>`); prose should say "Model" with capital M when referring to a specific Model (e.g., "the Plan Model is Opus 4.7"), and lowercase "model" only when generic.

- **Hook vs Verifier** — both run automatically. **Resolution:** Verifier is a mandatory Loop phase impl producing a typed `VerifyReport`; Hook is an event-triggered shell command with no return contract beyond exit code + stdout/stderr. Hooks cannot replace Verifiers.
