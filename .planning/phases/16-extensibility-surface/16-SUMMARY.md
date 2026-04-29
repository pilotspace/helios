---
phase: 16-extensibility-surface
plan: full
status: complete
commits:
  - 0df01fe feat(core): add SubagentBrief, SubagentSummary, RecipeKind types
  - b3dba8b feat(skill): helios-skill crate — SKILL.md loader and manifest parser
  - 1654626 feat(extensibility): helios-extensibility crate — commands, agents, hooks, output styles
  - e6b8d5d refactor(extensibility): use canonical HookEvent instead of duplicate HookTrigger
  - 81d0db4 feat(extensibility): plugin manager + marketplace adapter
  - 350ca02 feat(studio): skills chip + extensibility IPC wiring (Phase 16 Task 7)
  - 7461113 feat(studio): add SkillActivated StudioEvent + event-stream wiring (Phase 16)
  - aa2decb feat(extensibility,engine): hook command dispatcher (Phase 16 T4)
  - 193040a feat(engine): subagent runtime with concurrency caps (Phase 16 T5)
  - ab81310 test(extensibility): end-to-end integration suite (Phase 16 T8)
---

# Phase 16 Summary: Extensibility Surface

## What was built

### Task 1: SubagentBrief + SubagentSummary in helios-core (0df01fe)

Added the subagent orchestration type surface to `helios-core` as a pure domain
addition with no breaking changes:

- `SubagentBrief` — input contract for child agent dispatch: task, inputs
  (`serde_json::Value`), allowed_recipes, allowed_tools, optional
  `CancellationToken` (skipped in serde — process-local), concurrency_slot.
- `SubagentSummary` — output contract on termination: outcome, artifact IDs,
  key_facts for memory consolidation, episode_refs, elapsed_ms.
- `SubagentOutcome` — `Completed | Cancelled | Failed(String)`.
- `RecipeKind` — five-variant enum (`EpisodicLog`, `ConversationDigest`,
  `ArtifactHistory`, `ProjectKnowledge`, `HeliosScratchpad`) for recipe
  allow-listing in nested agent invocations.
- `ArtifactId` — new UUID-v7-backed ID newtype added to `helios-core::id`,
  required by `SubagentSummary::artifacts`.

All types are re-exported from `helios-core::lib`. Six TDD tests cover brief
serde roundtrip, summary serde roundtrip, `Failed` outcome message preservation,
`cancel_token` serde skip, `RecipeKind` all-variants roundtrip, and
`elapsed_ms` boundary values.

**Files:** `crates/helios-core/src/subagent.rs` (+300 lines), `crates/helios-core/src/id.rs`, `crates/helios-core/src/lib.rs`

---

### Task 2: helios-skill crate (b3dba8b)

New workspace crate `crates/helios-skill` implementing the SKILL.md loader and
manifest parser:

- `SkillManifest` — parsed representation of a SKILL.md file with `name`,
  `description`, `triggers`, optional `model` override, `system_prompt` with
  `{{skill.dir}}` already interpolated, and `dir` PathBuf.
- `parse_skill_md(skill_dir)` — splits `---` frontmatter, parses YAML via
  `serde_yaml_neo 0.11`, validates required fields, interpolates `{{skill.dir}}`.
- `SkillLoader::new(user_path, project_path?)` — scans both paths, applies
  project-overrides-user semantics on name collision, skips malformed SKILL.md
  files with a `tracing::warn` rather than failing the whole load.
- `SkillLoader::find(name)` — convenience lookup by exact name.
- `SkillError` / `SkillResult` — self-contained error taxonomy (`Io`,
  `MissingFrontmatter`, `InvalidYaml`, `MissingField`).

Dependency note: `serde_yaml_neo = "0.11.0"` used in place of the archived
`serde_yaml 0.9`; `walkdir = "2.5.0"` for directory walking. Both added to
`[workspace.dependencies]`.

**Files:** `crates/helios-skill/` (new crate, 7 files, +689 lines)

---

### Task 3: helios-extensibility crate scaffold (1654626 + e6b8d5d)

New workspace crate `crates/helios-extensibility` providing the full
extensibility surface:

- `slash_command.rs` — `SlashCommandLoader` scans a directory for `*.md` files
  with YAML frontmatter (`name`, `description`, `args`, `model`) and a body
  prompt template. Malformed files are skipped with a `tracing::warn`.
- `agent_loader.rs` — `AgentLoader` loads named-agent `.md` files with
  frontmatter fields (`name`, `description`, `model`, `system_prompt`,
  `default_recipes`). `system_prompt` falls back to the markdown body when not
  set in frontmatter.
- `hook_registry.rs` — `HookRegistry::load` deserialises `hooks.json` in
  claude-code shape (PascalCase event keys, matcher + hooks arrays). Re-exports
  `helios_core::hook::HookEvent` — no duplicate enum. Matcher semantics:
  `<Namespace>:*` = case-insensitive prefix match; `<Namespace>:<sub>` =
  case-insensitive exact match.
- `output_style.rs` — `OutputStyleLoader` parses output-style `.md` files;
  name falls back to filename stem when frontmatter `name:` is absent.
- `settings.rs` — three-layer cascade: `UserSettings` → `ProjectSettings`
  → `LocalOverrides`. Local overrides use `disable_*` bool flags to clear any
  value set at a higher layer (`.gitignore`-d `.local.toml` convention).

Commit e6b8d5d followed immediately to remove a `HookTrigger` alias that
duplicated `HookEvent`, enforcing the layered-architecture rule that infra
crates consume core types and never re-define them. No behavioral change; 28
tests still pass.

Frontmatter parsing uses `gray_matter 0.3.2`; directory walking uses
`walkdir 2.5.0`.

**Files:** `crates/helios-extensibility/` (new crate, 9 files, +1,175 lines then -26 lines in refactor)

---

### Task 4: Hook command dispatcher (aa2decb)

Added `HookDispatcher` to `helios-extensibility` and integrated it into
`helios-engine` via `CommandHookEngine::from_registry`:

- `HookDispatcher` wraps `Arc<HookRegistry>` and exposes
  `dispatch(event, envelope, tool_name, cancel) -> Vec<HookOutcome>`.
- `sh -c <command>` subprocess spawn with stdin JSON envelope (serde_json payload).
- Last non-blank stdout line parsed as `HookOutcome` (helios-core canonical shape).
- Non-blocking failure semantics: timeout / non-zero exit / spawn error / parse
  error all degrade to empty outcome, never blocking the agent loop.
- D-13 exit-2-on-PreToolUse synthetic veto (`continue_ = Some(false)`).
- `CancellationToken` threaded to every subprocess; `kill_on_drop` guarantees
  child termination on abort.
- Default timeout: 60 s (claude-code parity); overridable via `with_timeout`.

`CommandHookEngine::from_registry` (in `helios-engine/src/hooks/mod.rs`) converts
a `HookRegistry` into the engine's runtime form by iterating all nine canonical
`HookEvent` variants, converting matcher strings to glob patterns, and skipping
non-command handler kinds (Wasm/HTTP deferred to v0.2.0).

Hook firing already wired in `dispatch.rs`: `PreToolUse` (input rewrite +
terminal short-circuit → `HookVetoed`) and `PostToolUse` (fire-and-log,
non-blocking). `SessionStart`, `Stop`, and `UserPromptSubmit` call sites deferred
to Phase 17+.

**Files:** `crates/helios-extensibility/src/hook_dispatcher.rs` (+556 lines), `crates/helios-engine/src/hooks/mod.rs` (+88 lines)

---

### Task 5: Subagent runtime in helios-engine (193040a)

Added `SubagentRuntime` to `crates/helios-engine/src/subagent.rs`:

- `PER_SESSION_CAP = 4`: per-parent-session `Semaphore`, lazily initialised in a
  `std::sync::Mutex<HashMap<SessionId, Arc<Semaphore>>>`. Guard released before
  every `.await` to satisfy `await_holding_lock = "deny"`.
- `GLOBAL_CAP = 16`: single `Arc<Semaphore>` shared across all sessions.
- Both permits are RAII `OwnedSemaphorePermit`; released on return or panic so
  caps are never permanently leaked.
- Cap overflow: caller receives `SubagentQueued` event and the task is queued.

Cancellation: `spawn()` receives a `CancellationToken`; every `.await` point is
wrapped in `tokio::select! { biased; _ = cancel.cancelled() => return Cancelled }`.
Child token derived via `cancel.child_token()` for the model stream call so
parent cancel cascades to model; child cancel is local.

Recipe scoping per subagent type:
- `researcher` → `EpisodicLog` + `ProjectKnowledge`
- `verifier` → last `VerifyReport`
- `code-reviewer` → `ArtifactHistory`
- default → parent recipes minus chat history

Also fixed a pre-existing `helios-memory` compile error: `ulid` was only in
`[dev-dependencies]` but used in library code (`conversation_digest.rs`); moved
to `[dependencies]`.

**Files:** `crates/helios-engine/src/subagent.rs` (+812 lines)

---

### Task 6: Plugin manager + marketplace adapter (81d0db4)

Added `PluginManager` and `MarketplaceAdapter` to `helios-extensibility`:

- `PluginManager::load_all()` — scans `<plugins_root>/<name>/plugin.toml` one
  level deep; deserialises `PluginManifest` (name, version, description, skills,
  commands, agents, hooks, output_styles, disabled); filters out `disabled = true`
  entries; returns `Ok([])` on absent root directory.
- `MarketplaceAdapter` — disabled by default (None registry_url, empty string
  normalised to None); `list_remote()` returns `Ok([])` when disabled, otherwise
  `GET <registry_url>/index.json` with 30-second timeout.
- `install_from_tarball(bytes, sha256, target_dir)` — pure offline helper that
  verifies sha256 before writing any files, extracts `.tar.gz`, parses
  `plugin.toml`, and rolls back `target_dir` on extraction failure.
- `MarketplaceError` (`Sha256Mismatch`, `HttpFetch`, `TarballExtract`,
  `PluginManifestParse`) converts to `ExtensibilityError` via `From`.

New deps: `reqwest` (blocking, rustls-tls), `sha2`, `tar`, `flate2`.

**Files:** `crates/helios-extensibility/src/plugin_manager.rs` (+233 lines), `crates/helios-extensibility/src/marketplace.rs` (+349 lines), `crates/helios-extensibility/tests/plugin_marketplace_suite.rs` (+249 lines)

---

### Task 7: Skills chip + cmdk wiring + SkillActivated event (350ca02 + 7461113)

Frontend extensibility surface wired end-to-end across two commits:

**Rust side (extensibility.rs IPC stubs):**
- `skill_list`, `command_list`, `agent_list` IPC commands with specta-generated
  TypeScript bindings.
- Response types: `SkillManifestResponse`, `UserSlashCommandResponse`,
  `NamedAgentResponse`.
- `SkillActivated { skill_name }` variant added to `StudioEvent` in
  `studio/src-tauri/src/events/mod.rs`.

**Frontend side:**
- `SkillChip.tsx` — renders skill name + Puzzle icon with accent border badge;
  tooltip "Skill active for this turn" on hover; accessible (`role=status`,
  `tabIndex`).
- `MessageBubble.tsx` — renders `SkillChip` in `AssistantBubble` when
  `isLastAssistant && activeSkillName` is set.
- `agent-store.ts` — `activeSkillName: string | null` state + `setActiveSkill()`
  action.
- `SlashMenu.tsx` — on open, fetches `commandList()` from IPC and renders custom
  commands under a "Custom Commands" group merged with built-in `SLASH_COMMANDS`.
- `MentionMenu.tsx` — adds "Agents" category (Bot icon); on selection fetches
  `agentList()` from IPC and renders named agents.
- `use-event-stream.ts` — `case "skill_activated"` calls `setActiveSkill()`;
  `case "phase_start"` (plan phase) clears the chip for a new turn.

**Files:** `studio/src-tauri/src/ipc/extensibility.rs` (+172 lines), `studio/src-ui/src/components/chat/SkillChip.tsx` (+85 lines), and 8 other files modified.

---

### Task 8: Integration test suite (ab81310)

Added `crates/helios-extensibility/tests/extensibility_e2e.rs` with 7 end-to-end
tests covering the full extensibility surface via filesystem fixtures:

1. `test_skill_discovery_cascade` — project SKILL.md overrides user SKILL.md on
   name collision via `SkillLoader`.
2. `test_slash_command_load_and_resolve` — `/explain` .md with frontmatter fully
   parsed.
3. `test_agent_registry_roundtrip` — two loaders merged by caller; project agent
   wins on name collision; `find()` API verified.
4. `test_hook_dispatch_end_to_end` (`#[cfg(unix)]`) — `hooks.json` PreToolUse
   entry pointing at a fixture shell script; dispatcher returns `Block` outcome
   with expected reason string.
5. `test_output_style_cascade` — two `OutputStyleLoader` instances merged by
   caller; project style wins; prompt body correct.
6. `test_plugin_lifecycle` (wiremock) — tarball served via `wiremock::MockServer`,
   downloaded + sha256-verified + extracted; `PluginManager` lists it; disable
   via rewritten `plugin.toml`; full uninstall via `remove_dir_all`.
7. `test_settings_cascade` — all three TOML layers (user / project / local)
   round-tripped through file I/O; cascade assertions for each layer.

Also adds `helios-skill` and `wiremock` as dev-dependencies to
`helios-extensibility/Cargo.toml`.

**Files:** `crates/helios-extensibility/tests/extensibility_e2e.rs` (+678 lines)

---

## Verification

| Crate / Suite | Tests | Status |
|---|---|---|
| `helios-core` subagent types | 6 | pass |
| `helios-skill` (unit) | 15 | pass |
| `helios-extensibility` (unit + tdd_suite) | 28 | pass (pre-T6) |
| `helios-extensibility` (plugin_marketplace_suite) | 7 + 4 inline = 45 total | pass |
| `helios-extensibility` (extensibility_e2e) | 7 | pass |
| `helios-engine` subagent runtime | 10 | pass |
| Studio (skill-chip-and-extensibility) | 6 | pass |
| `cargo clippy --workspace -- -D warnings` | — | clean |
| `cargo fmt --check` | — | clean |

Total new tests added this phase: **≥ 77** (exceeds SC6 requirement of ≥ 25).

---

## Deviations

**API gaps surfaced in T8 (deferred to v0.2.0):**

- `AgentLoader` and `OutputStyleLoader` have no native cascade constructor unlike
  `SkillLoader::new(user, Some(project))`. The e2e tests compose the cascade
  manually via two loaders and a HashMap merge. A follow-up PR should add
  `AgentLoader::with_cascade` / `OutputStyleLoader::with_cascade` matching the
  `SkillLoader` pattern.
- `PluginManager` has no native `uninstall()` method — uninstall is
  `fs::remove_dir_all` at call sites. Acceptable for v1; noted for v1.1.

**Hook firing completeness:**
- `PreToolUse` and `PostToolUse` are wired in `helios-engine/src/dispatch.rs`.
- `SessionStart`, `Stop`, and `UserPromptSubmit` call sites are documented
  TODO comments in `dispatch.rs` and `run.rs`; wiring deferred to Phase 17+
  when the full session lifecycle lands.

**Subagent runtime execution body:**
- The v1 execution body in `SubagentRuntime::spawn` performs a minimal model
  stream call and writes a single tagged `AgentEvent::UserPrompt` episode.
  Full Plan → Act → Verify → Reflect loop delegation to a child `Session<S>`
  instance is deferred to Phase 18 (full eval harness).
