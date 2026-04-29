# Phase 16: Extensibility Surface [v1.0-beta]

**Status:** PLANNED
**Milestone:** v1.0 Helios Studio (beta)
**Requirements:** EXT-01..EXT-12, SUB-01..SUB-06
**Depends on:** Phase 14a (.helios/ scaffold), Phase 10 (subagent UI pills)
**Sources:** blueprint §11 (Extensibility), §12 (Subagent Runtime)

---

## 1. Overview

Three deliverables:
1. **`crates/helios-skill/`** — SKILL.md file loader + frontmatter parser + model-invoked dispatcher
2. **`crates/helios-extensibility/`** — slash commands, named agents, hooks (cmd handler), plugins, output styles, marketplace adapter
3. **Subagent runtime** — `SubagentBrief`/`SubagentSummary` in helios-core, concurrency caps, recipe scoping, cancellation propagation

### Wave structure

```
Wave 1: Task 1 (helios-core SubagentBrief/Summary types) — foundation
Wave 2: Task 2 (helios-skill crate) + Task 3 (helios-extensibility scaffold) — parallel
Wave 3: Task 4 (hook dispatcher) + Task 5 (subagent runtime in engine) — parallel
Wave 4: Task 6 (plugin + marketplace + output styles) + Task 7 (frontend: skills chip + cmdk wiring) — parallel
Wave 5: Task 8 (integration test suite) — requires all above
```

---

## 2. Crate Designs

### helios-skill

```rust
// crates/helios-skill/src/lib.rs
pub struct SkillLoader {
    search_paths: Vec<PathBuf>,  // user (~/.helios/skills/) then project
}

pub struct SkillManifest {
    pub name: String,
    pub description: String,
    pub triggers: Vec<String>,
    pub model: Option<String>,
    pub system_prompt: String,  // markdown body
    pub dir: PathBuf,           // skill directory for {{skill.dir}} interpolation
}

impl SkillLoader {
    pub fn new(user_skills: PathBuf, project_skills: PathBuf) -> Self;
    pub fn load_all(&self) -> HeliosResult<Vec<SkillManifest>>;
    pub fn find(&self, name: &str) -> Option<SkillManifest>;
    pub fn activate(&self, name: &str, session_id: SessionId) -> HeliosResult<SkillEpisode>;
}
```

SKILL.md frontmatter schema (YAML):
```yaml
name: my-skill
description: One-liner shown in cmdk
triggers: ["keyword1", "keyword2"]
model: claude-opus-4-7  # optional override
```
Body = system-prompt prefix injected into the Plan phase.

### helios-extensibility

```rust
// crates/helios-extensibility/src/lib.rs
pub struct ExtensibilityLoader {
    pub commands: SlashCommandLoader,
    pub agents: AgentLoader,
    pub hooks: HookRegistry,
    pub plugins: PluginManager,
    pub output_styles: OutputStyleLoader,
}

// SlashCommand: frontmatter name/description/args/model + body = user message template
// NamedAgent: frontmatter name/description/model/system_prompt/default_recipes
// Hook: hooks.json matching claude-code shape
// Plugin: plugin.toml declaring bundled skills/commands/agents/hooks/output-styles
// OutputStyle: markdown formatting profile applied to assistant responses
```

### SubagentBrief / SubagentSummary (helios-core)

```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubagentBrief {
    pub name: String,
    pub task: String,
    pub inputs: serde_json::Value,
    pub allowed_recipes: Vec<RecipeKind>,
    pub allowed_tools: Option<Vec<String>>,
    pub cancel_token: Option<CancellationToken>,
    pub concurrency_slot: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubagentSummary {
    pub name: String,
    pub outcome: SubagentOutcome,
    pub artifacts: Vec<ArtifactId>,
    pub key_facts: Vec<String>,
    pub episode_refs: Vec<EpisodeId>,
    pub elapsed_ms: u64,
}

pub enum SubagentOutcome { Completed, Cancelled, Failed(String) }
```

---

## 3. Task Breakdown

### Task 1: SubagentBrief + SubagentSummary in helios-core

**Files:** `crates/helios-core/src/subagent.rs`, `crates/helios-core/src/lib.rs`
**TDD tests (≥ 6):**
1. `test_subagent_brief_serde_roundtrip`
2. `test_subagent_summary_serde_roundtrip`
3. `test_subagent_outcome_cancelled`
4. `test_subagent_brief_cancel_token_optional`
5. `test_concurrency_slot_default`
6. `test_recipe_kind_variants`

**Commit:** `feat(core): add SubagentBrief and SubagentSummary types`

---

### Task 2: helios-skill crate

**Files:**
- `crates/helios-skill/Cargo.toml` — deps: helios-core, serde, toml, gray-matter/serde_yaml, walkdir, thiserror
- `crates/helios-skill/src/lib.rs`
- `crates/helios-skill/src/loader.rs` — SkillLoader impl
- `crates/helios-skill/src/manifest.rs` — SkillManifest + SKILL.md parsing
- `crates/helios-skill/src/error.rs`

**TDD tests (≥ 10):**
1. `test_skill_loader_empty_dir_returns_empty`
2. `test_skill_loader_loads_valid_skill_md`
3. `test_skill_loader_project_overrides_user_on_name_collision`
4. `test_skill_manifest_parses_frontmatter`
5. `test_skill_manifest_body_is_system_prompt`
6. `test_skill_manifest_skill_dir_interpolation`
7. `test_skill_loader_find_by_name`
8. `test_skill_loader_find_returns_none_for_unknown`
9. `test_skill_manifest_triggers_list`
10. `test_skill_loader_skips_malformed_frontmatter`

**Commit:** `feat(skill): helios-skill crate — SKILL.md loader and manifest parser`

---

### Task 3: helios-extensibility crate scaffold

**Files:**
- `crates/helios-extensibility/Cargo.toml`
- `crates/helios-extensibility/src/lib.rs`
- `crates/helios-extensibility/src/slash_command.rs` — SlashCommandLoader
- `crates/helios-extensibility/src/agent_loader.rs` — AgentLoader
- `crates/helios-extensibility/src/hook_registry.rs` — HookRegistry (cmd handler only)
- `crates/helios-extensibility/src/output_style.rs` — OutputStyleLoader
- `crates/helios-extensibility/src/error.rs`

Slash command `.md` shape:
```markdown
---
name: review
description: Start a code review session
args: [target_file]
model: claude-sonnet-4-6
---
Please review {{target_file}} for correctness and style.
```

Hook config shape (matches claude-code `hooks.json`):
```json
{
  "PreToolUse": [{ "matcher": "Bash:*", "hooks": [{ "type": "command", "command": "echo pre" }] }],
  "PostToolUse": [...],
  "UserPromptSubmit": [...],
  "SessionStart": [...],
  "Stop": [...]
}
```

**TDD tests (≥ 10):**
1. `test_slash_command_loader_loads_md`
2. `test_slash_command_frontmatter_parse`
3. `test_slash_command_body_template`
4. `test_agent_loader_loads_named_agent`
5. `test_hook_registry_loads_hooks_json`
6. `test_hook_registry_matcher_prefix`
7. `test_hook_registry_matcher_wildcard`
8. `test_output_style_loader_loads_md`
9. `test_settings_cascade_project_overrides_user`
10. `test_settings_cascade_local_can_disable_item`

**Commit:** `feat(extensibility): helios-extensibility crate scaffold — commands, agents, hooks, output styles`

---

### Task 4: Hook command dispatcher

**Files:**
- `crates/helios-extensibility/src/hook_dispatcher.rs`
- `crates/helios-engine/src/hooks.rs` — integrate hook dispatcher

Dispatcher runs hooks on engine events. Command handler:
- Spawn child process (std::process::Command)
- Stdin = JSON event payload (serde_json::to_string)
- Non-zero exit → `HookFailed` engine event with stderr
- Timeout: 30s per hook command

```rust
pub struct HookDispatcher {
    registry: Arc<HookRegistry>,
}

impl HookDispatcher {
    pub async fn dispatch(&self, event: &EngineEvent) -> Vec<HookResult>;
}
```

**TDD tests (≥ 8):**
1. `test_hook_dispatcher_runs_pre_tool_use`
2. `test_hook_dispatcher_passes_json_payload_via_stdin`
3. `test_hook_dispatcher_nonzero_exit_returns_hook_failed`
4. `test_hook_dispatcher_no_match_returns_empty`
5. `test_hook_dispatcher_multiple_hooks_same_event`
6. `test_hook_dispatcher_timeout_kills_process`
7. `test_hook_dispatcher_user_prompt_submit_fires`
8. `test_hook_dispatcher_stop_fires`

**Commit:** `feat(extensibility): hook command dispatcher — PreToolUse/PostToolUse/Stop/etc`

---

### Task 5: Subagent runtime in helios-engine

**Files:**
- `crates/helios-engine/src/subagent.rs` — SubagentRuntime, concurrency caps
- `crates/helios-core/src/subagent.rs` — already has types (Task 1)

```rust
pub struct SubagentRuntime {
    per_session_cap: u32,  // default 4
    global_cap: u32,       // default 16
    active: Arc<Mutex<u32>>,
    queue: Arc<Mutex<VecDeque<SubagentRequest>>>,
}

impl SubagentRuntime {
    pub async fn spawn(&self, brief: SubagentBrief, parent_token: CancellationToken) 
        -> HeliosResult<JoinHandle<SubagentSummary>>;
    pub async fn cancel_all(&self);
}
```

Recipe scoping per subagent type:
- `researcher` → EpisodicLog + ProjectKnowledge
- `verifier` → last VerifyReport
- `code-reviewer` → ArtifactHistory  
- default → parent recipes minus chat history

Cap overflow: queues with `SubagentQueued` event.

**TDD tests (≥ 8):**
1. `test_subagent_runtime_spawns_child_session`
2. `test_subagent_runtime_per_session_cap`
3. `test_subagent_runtime_global_cap`
4. `test_subagent_runtime_cap_overflow_queues`
5. `test_subagent_runtime_queued_event_emitted`
6. `test_subagent_runtime_parent_cancel_cancels_children`
7. `test_subagent_runtime_recipe_scoping_researcher`
8. `test_subagent_runtime_recipe_scoping_default`

**Commit:** `feat(engine): subagent runtime — concurrency caps, recipe scoping, cancellation`

---

### Task 6: Plugin manager + marketplace adapter + output styles

**Files:**
- `crates/helios-extensibility/src/plugin_manager.rs`
- `crates/helios-extensibility/src/marketplace.rs`

Plugin: `plugin.toml` declares `skills/`, `commands/`, `agents/`, `hooks/`, `output-styles/` subdirs.
Loader registers each member through the per-kind loaders. One disable switch per plugin.

Marketplace:
- Remote JSON registry (HTTP GET)
- sha256 signature verification
- Install into `~/.helios/plugins/<name>/`
- Registry URL disabled by default; user-configurable

**TDD tests (≥ 7):**
1. `test_plugin_manager_loads_plugin_toml`
2. `test_plugin_manager_registers_bundled_skills`
3. `test_plugin_manager_disable_switch`
4. `test_marketplace_adapter_list_remote`
5. `test_marketplace_sha256_verification_rejects_tampered`
6. `test_marketplace_install_to_user_dir`
7. `test_marketplace_registry_disabled_by_default`

**Commit:** `feat(extensibility): plugin manager + marketplace adapter`

---

### Task 7: Frontend — skills chip, cmdk wiring, subagent UI updates

**Files:**
- `studio/src-ui/src/components/chat/SkillChip.tsx` — activation chip shown in message thread
- `studio/src-ui/src/ipc/bindings.ts` — add skill/extensibility IPC commands
- `studio/src-tauri/src/ipc/extensibility.rs` — IPC commands for skill listing

Wiring:
- Slash menu (CHAT-02, already built) loads slash commands from IPC
- `@<agent-name>` mention (CHAT-03, already built) resolves named agents from IPC
- SkillChip appears in message thread when skill activated (Skill Episode event)

**TDD tests (≥ 5):**
1. `test_skill_chip_renders_name`
2. `test_skill_chip_shows_version`
3. `test_slash_menu_loads_commands_from_ipc`
4. `test_agent_mention_resolves_named_agent`
5. `test_skill_activation_shows_chip`

**Commit:** `feat(studio): skills chip + cmdk extensibility wiring`

---

### Task 8: Integration test suite

**Files:**
- `crates/helios-skill/tests/integration.rs`
- `crates/helios-extensibility/tests/integration.rs`

**Tests (≥ 7):**
1. `test_full_skill_load_activate_dispatch`
2. `test_slash_command_render_template`
3. `test_named_agent_spawn_via_mention`
4. `test_hook_fires_on_tool_use`
5. `test_plugin_install_registers_all_members`
6. `test_subagent_isolation_from_parent_context`
7. `test_concurrency_cap_queueing_end_to_end`

**Commit:** `test(extensibility): integration test suite — skill/command/agent/hook/plugin e2e`

---

## 4. Success Criteria Mapping

| SC | Requirement | Task(s) |
|----|-------------|---------|
| SC1: helios-skill loads SKILL.md, project overrides user, model-invoked | EXT-01..03 | T2 |
| SC2: helios-extensibility loads commands/agents/hooks/plugins/output-styles; cascade works | EXT-04..10, EXT-12 | T3 |
| SC3: Marketplace adapter: list, sha256 fetch, install; disabled by default | EXT-11 | T6 |
| SC4: SubagentBrief/Summary; planner-auto + explicit; concurrency caps; queuing | SUB-01..04 | T1, T5 |
| SC5: Recipe scoping per subagent type; parent kill-switch cancels children | SUB-05..06 | T5 |
| SC6: ≥ 25 tests pass | EXT-01..12, SUB-01..06 | T2-T8 |

---

## 5. Threat Model

| Risk | Mitigation |
|------|-----------|
| Hook command injection via crafted tool name | Matcher is prefix-match only; command string is from trusted .helios/hooks.json (user-controlled); stdin is JSON, not shell-interpolated |
| Marketplace supply chain attack | sha256 signature verification before install; registry disabled by default |
| Subagent context leak to parent | SubagentBrief is typed; child session has its own isolated MemoryPort scope |
| Concurrent subagent spawns overwhelming resources | Per-session (4) and global (16) hard caps with queue overflow |
| Plugin disabling bypass | `#![allow(unused)]` guard on disabled plugins; disable flag checked before any loader registration |
