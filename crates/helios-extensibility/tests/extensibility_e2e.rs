//! End-to-end integration suite for the extensibility surface (Phase 16 T8).
//!
//! Exercises skill loading, slash command resolution, agent registry, hook
//! firing, output-style cascade, plugin lifecycle, and settings cascade
//! through realistic filesystem fixtures.
//!
//! # Test matrix
//!
//! | # | Scenario                                       | Key assertion                         |
//! |---|------------------------------------------------|---------------------------------------|
//! | 1 | Skill discovery cascade                        | project skill overrides user skill    |
//! | 2 | Slash command load + resolve                   | `/explain` command parsed from `.md`  |
//! | 3 | Agent registry roundtrip                       | project agent wins on name collision  |
//! | 4 | Hook dispatch end-to-end (`#[cfg(unix)]`)      | Block + reason returned by dispatcher |
//! | 5 | Output style cascade                           | project style overrides user style    |
//! | 6 | Plugin install + uninstall lifecycle           | wiremock tarball → disable → uninstall|
//! | 7 | Settings cascade end-to-end                    | user→project→local merge order        |

use std::fs;
use std::path::Path;

use tempfile::TempDir;

// ─── Fixture builder ──────────────────────────────────────────────────────────

/// Two-tier helios directory fixture.
///
/// Mirrors the real layout:
/// ```text
/// user_root/           ← ~/.helios
///   skills/
///   commands/
///   agents/
///   output-styles/
///   settings.toml
/// project_root/        ← <project>/.helios
///   skills/
///   commands/
///   agents/
///   output-styles/
///   hooks.json
///   settings.toml
///   settings.local.toml
/// ```
struct HeliosFixture {
    /// Temp dir whose path IS the user `.helios` root.
    user: TempDir,
    /// Temp dir whose path IS the project `.helios` root.
    project: TempDir,
}

impl HeliosFixture {
    fn new() -> Self {
        let user = TempDir::new().expect("user tmpdir");
        let project = TempDir::new().expect("project tmpdir");

        // Create canonical subdirectories.
        for subdir in &["skills", "commands", "agents", "output-styles"] {
            fs::create_dir_all(user.path().join(subdir)).expect("user subdir");
            fs::create_dir_all(project.path().join(subdir)).expect("project subdir");
        }

        Self { user, project }
    }

    fn user(&self) -> &Path {
        self.user.path()
    }

    fn project(&self) -> &Path {
        self.project.path()
    }

    // ── Skill helpers ─────────────────────────────────────────────────────────

    fn write_user_skill(&self, name: &str, description: &str) {
        write_skill_md(self.user().join("skills").join(name), name, description);
    }

    fn write_project_skill(&self, name: &str, description: &str) {
        write_skill_md(self.project().join("skills").join(name), name, description);
    }

    // ── Slash command helpers ─────────────────────────────────────────────────

    fn write_user_command(&self, filename: &str, content: &str) {
        fs::write(self.user().join("commands").join(filename), content)
            .expect("write command file");
    }

    fn write_project_command(&self, filename: &str, content: &str) {
        fs::write(self.project().join("commands").join(filename), content)
            .expect("write command file");
    }

    // ── Agent helpers ─────────────────────────────────────────────────────────

    fn write_user_agent(&self, filename: &str, content: &str) {
        fs::write(self.user().join("agents").join(filename), content).expect("write user agent");
    }

    fn write_project_agent(&self, filename: &str, content: &str) {
        fs::write(self.project().join("agents").join(filename), content)
            .expect("write project agent");
    }

    // ── Output-style helpers ──────────────────────────────────────────────────

    fn write_user_style(&self, filename: &str, content: &str) {
        fs::write(self.user().join("output-styles").join(filename), content)
            .expect("write user style");
    }

    fn write_project_style(&self, filename: &str, content: &str) {
        fs::write(self.project().join("output-styles").join(filename), content)
            .expect("write project style");
    }

    // ── Hook helpers ──────────────────────────────────────────────────────────

    fn write_project_hooks_json(&self, content: &str) {
        fs::write(self.project().join("hooks.json"), content).expect("write hooks.json");
    }

    // ── Settings helpers ──────────────────────────────────────────────────────

    fn write_user_settings(&self, content: &str) {
        fs::write(self.user().join("settings.toml"), content).expect("write user settings");
    }

    fn write_project_settings(&self, content: &str) {
        fs::write(self.project().join("settings.toml"), content).expect("write project settings");
    }

    fn write_local_overrides(&self, content: &str) {
        fs::write(self.project().join("settings.local.toml"), content)
            .expect("write local overrides");
    }
}

// ─── Shared helper functions ──────────────────────────────────────────────────

fn write_skill_md(skill_dir: impl AsRef<Path>, name: &str, description: &str) {
    let dir = skill_dir.as_ref();
    fs::create_dir_all(dir).expect("create skill dir");
    fs::write(
        dir.join("SKILL.md"),
        format!(
            "---\nname: {name}\ndescription: \"{description}\"\ntriggers: []\n---\nSystem prompt for {name}.\n"
        ),
    )
    .expect("write SKILL.md");
}

// ─── Test 1: Skill discovery cascade ─────────────────────────────────────────

/// Project skill must silently override a user skill of the same name.
#[test]
fn test_skill_discovery_cascade_project_overrides_user() {
    use helios_skill::SkillLoader;

    let fx = HeliosFixture::new();

    // Same name in both scopes — project description must win.
    fx.write_user_skill("refactor", "user: refactoring assistant");
    fx.write_project_skill("refactor", "project: Rust-aware refactor expert");

    // A user-only skill — must survive unaffected.
    fx.write_user_skill("search", "user: search helper");

    let loader = SkillLoader::new(fx.user().join("skills"), Some(fx.project().join("skills")));

    let skills = loader.load_all().expect("load_all");

    // Both skill names present, but project wins the collision.
    assert_eq!(skills.len(), 2, "should load exactly 2 unique skills");

    let refactor = skills
        .iter()
        .find(|s| s.name == "refactor")
        .expect("refactor skill must be present");

    assert_eq!(
        refactor.description, "project: Rust-aware refactor expert",
        "project skill must override user skill on name collision"
    );

    let search = skills
        .iter()
        .find(|s| s.name == "search")
        .expect("search skill must be present");

    assert_eq!(search.description, "user: search helper");
}

// ─── Test 2: Slash command load + resolve ─────────────────────────────────────

/// `/explain` markdown command must parse with all frontmatter fields intact.
#[test]
fn test_slash_command_load_and_resolve() {
    use helios_extensibility::slash_command::SlashCommandLoader;

    let fx = HeliosFixture::new();

    // Write a realistic /explain command.
    fx.write_project_command(
        "explain.md",
        r#"---
name: explain
description: Explain the selected code in plain English
args: [target, level]
model: claude-haiku-4-5
---
Explain the following code at `{{level}}` depth:

```
{{target}}
```

Focus on the *why*, not just the *what*.
"#,
    );

    // Also write a user-level command to ensure they co-load.
    fx.write_user_command(
        "summarize.md",
        r#"---
name: summarize
description: Summarise text concisely
---
Summarise the following: {{input}}
"#,
    );

    // Load from the project commands dir.
    let project_loader = SlashCommandLoader::new(fx.project().join("commands"));
    let project_cmds = project_loader.load_all().expect("project commands");
    assert_eq!(project_cmds.len(), 1);

    let explain = &project_cmds[0];
    assert_eq!(explain.name, "explain");
    assert_eq!(
        explain.description,
        "Explain the selected code in plain English"
    );
    assert_eq!(explain.args, vec!["target", "level"]);
    assert_eq!(explain.model.as_deref(), Some("claude-haiku-4-5"));
    assert!(
        explain.body.contains("Explain the following code"),
        "body should contain the prompt template"
    );

    // Load from user commands dir.
    let user_loader = SlashCommandLoader::new(fx.user().join("commands"));
    let user_cmds = user_loader.load_all().expect("user commands");
    assert_eq!(user_cmds.len(), 1);
    assert_eq!(user_cmds[0].name, "summarize");
}

// ─── Test 3: Agent registry roundtrip ────────────────────────────────────────

/// User and project agents both load; project agent wins on name collision.
#[test]
fn test_agent_registry_roundtrip_project_wins() {
    use helios_extensibility::agent_loader::AgentLoader;

    let fx = HeliosFixture::new();

    // Shared name — project version must win.
    fx.write_user_agent(
        "coder.md",
        "---\nname: coder\ndescription: Generic code expert (user)\n---\nYou are a generic coder.",
    );
    fx.write_project_agent(
        "coder.md",
        "---\nname: coder\ndescription: Rust systems expert (project)\nmodel: claude-opus-4-7\n---\nYou are a Rust expert.",
    );

    // User-only agent — must survive.
    fx.write_user_agent(
        "reviewer.md",
        "---\nname: reviewer\ndescription: Code reviewer\n---\nReview code carefully.",
    );

    let user_loader = AgentLoader::new(fx.user().join("agents"));
    let project_loader = AgentLoader::new(fx.project().join("agents"));

    let user_agents = user_loader.load_all().expect("user agents");
    let project_agents = project_loader.load_all().expect("project agents");

    // Merge: project overrides user by name (mirroring SkillLoader semantics).
    let mut merged: std::collections::HashMap<String, _> = user_agents
        .into_iter()
        .map(|a| (a.name.clone(), a))
        .collect();
    for agent in project_agents {
        merged.insert(agent.name.clone(), agent);
    }

    assert_eq!(merged.len(), 2, "coder (merged) + reviewer = 2");

    let coder = merged.get("coder").expect("coder must be present");
    assert_eq!(
        coder.description, "Rust systems expert (project)",
        "project agent must override user agent"
    );
    assert_eq!(
        coder.system_prompt, "You are a Rust expert.",
        "system_prompt from markdown body"
    );
    assert_eq!(coder.model.as_deref(), Some("claude-opus-4-7"));

    let reviewer = merged.get("reviewer").expect("reviewer must be present");
    assert_eq!(reviewer.description, "Code reviewer");

    // find() API also works.
    let found = project_loader.find("coder").expect("find ok");
    assert!(found.is_some());
    assert_eq!(found.unwrap().description, "Rust systems expert (project)");
}

// ─── Test 4: Hook dispatch end-to-end ────────────────────────────────────────

/// `PreToolUse` hook configured in `hooks.json` fires against the dispatcher
/// and returns a `Block` outcome with the expected reason.
///
/// Guarded to Unix because we spawn `sh -c` scripts.
#[cfg(unix)]
#[tokio::test]
async fn test_hook_dispatch_end_to_end_block() {
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::PathBuf;
    use std::sync::Arc;

    use helios_core::hook::{HookDecision, HookEnvelope, HookEvent, HookPayload};
    use helios_core::id::{SessionId, ToolCallId};
    use tokio_util::sync::CancellationToken;

    use helios_extensibility::hook_dispatcher::HookDispatcher;
    use helios_extensibility::hook_registry::HookRegistry;

    let fx = HeliosFixture::new();

    // Write a shell script that emits a Block decision on stdout, exits 0.
    let script_path = fx.project().join("block_hook.sh");
    fs::write(
        &script_path,
        r#"#!/bin/sh
echo '{"decision":"block","reason":"dangerous command detected"}'
exit 0
"#,
    )
    .expect("write hook script");
    fs::set_permissions(&script_path, fs::Permissions::from_mode(0o755))
        .expect("chmod hook script");

    // Declare the hook in hooks.json — PreToolUse fires for any "Bash:*" tool.
    let hooks_json = serde_json::json!({
        "PreToolUse": [{
            "matcher": "Bash:*",
            "hooks": [{
                "type": "command",
                "command": script_path.to_str().unwrap()
            }]
        }]
    });
    fx.write_project_hooks_json(&hooks_json.to_string());

    let registry =
        HookRegistry::load(fx.project().join("hooks.json")).expect("load hooks registry");
    let dispatcher = HookDispatcher::new(Arc::new(registry));

    let envelope = HookEnvelope {
        session_id: SessionId::new(),
        transcript_path: PathBuf::from("/tmp/transcript"),
        cwd: PathBuf::from("/tmp"),
        permission_mode: None,
        agent_id: None,
        agent_type: None,
        event: HookEvent::PreToolUse,
        payload: HookPayload::PreToolUse {
            tool_name: "bash_exec".to_owned(),
            tool_input: serde_json::json!({"cmd": "rm -rf /"}),
            tool_use_id: ToolCallId::new(),
        },
    };

    let outcomes = dispatcher
        .dispatch(
            HookEvent::PreToolUse,
            &envelope,
            Some("bash_exec"),
            CancellationToken::new(),
        )
        .await;

    assert_eq!(outcomes.len(), 1, "exactly one outcome expected");
    let outcome = &outcomes[0];
    assert!(
        outcome.is_terminal(),
        "Block outcome must be terminal: {outcome:?}"
    );
    assert_eq!(
        outcome.decision,
        Some(HookDecision::Block),
        "decision must be Block"
    );
    assert_eq!(
        outcome.reason.as_deref(),
        Some("dangerous command detected"),
        "reason must propagate from the hook script"
    );
}

// ─── Test 5: Output style cascade ────────────────────────────────────────────

/// Project output style overrides a user style with the same name.
/// AgentLoader / OutputStyleLoader take a single dir — we compose the cascade
/// manually (same pattern as test 3). API gap noted in commit body.
#[test]
fn test_output_style_cascade_project_overrides_user() {
    use helios_extensibility::output_style::OutputStyleLoader;

    let fx = HeliosFixture::new();

    // Same name in both scopes.
    fx.write_user_style(
        "concise.md",
        "---\nname: concise\ndescription: User concise style\n---\nBe brief (user).",
    );
    fx.write_project_style(
        "concise.md",
        "---\nname: concise\ndescription: Project concise style\n---\nBe extremely terse (project).",
    );

    // User-only style — must survive.
    fx.write_user_style("verbose.md", "Be very detailed in every response.");

    let user_loader = OutputStyleLoader::new(fx.user().join("output-styles"));
    let project_loader = OutputStyleLoader::new(fx.project().join("output-styles"));

    let user_styles = user_loader.load_all().expect("user styles");
    let project_styles = project_loader.load_all().expect("project styles");

    // Compose the cascade: user baseline, project overrides.
    let mut merged: std::collections::HashMap<String, _> = user_styles
        .into_iter()
        .map(|s| (s.name.clone(), s))
        .collect();
    for style in project_styles {
        merged.insert(style.name.clone(), style);
    }

    assert_eq!(merged.len(), 2, "concise (merged) + verbose = 2");

    let concise = merged
        .get("concise")
        .expect("concise style must be present");
    assert_eq!(
        concise.description, "Project concise style",
        "project style must override user style"
    );
    assert_eq!(
        concise.prompt, "Be extremely terse (project).",
        "project prompt body must win"
    );

    let verbose = merged
        .get("verbose")
        .expect("verbose style must be present");
    assert_eq!(verbose.prompt, "Be very detailed in every response.");
}

// ─── Test 6: Plugin install + uninstall lifecycle ─────────────────────────────

/// Full plugin lifecycle:
/// 1. Serve a tarball from a wiremock server.
/// 2. Download + verify + extract via `MarketplaceAdapter::install`.
/// 3. `load_all()` lists it.
/// 4. Disable by rewriting `plugin.toml` with `disabled = true`.
/// 5. `load_all()` excludes the disabled plugin; `is_disabled()` returns true.
/// 6. Uninstall (remove dir); `load_all()` returns empty.
///
/// `reqwest::blocking` inside a `#[tokio::test]` would panic, so the
/// `MarketplaceAdapter::install` call is wrapped in `spawn_blocking`.
#[tokio::test]
async fn test_plugin_lifecycle_install_disable_uninstall() {
    use flate2::Compression;
    use flate2::write::GzEncoder;
    use sha2::{Digest, Sha256};
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use helios_extensibility::marketplace::{MarketplaceAdapter, PluginEntry};
    use helios_extensibility::plugin_manager::PluginManager;

    // ── Build a valid in-memory tarball ───────────────────────────────────────
    let plugin_toml = r#"name = "wiremock-plugin"
version = "1.2.3"
description = "Integration test plugin"
"#;

    let mut tar_buf = Vec::new();
    {
        let enc = GzEncoder::new(&mut tar_buf, Compression::fast());
        let mut ar = tar::Builder::new(enc);
        let bytes = plugin_toml.as_bytes();
        let mut header = tar::Header::new_gnu();
        header.set_path("plugin.toml").expect("set path");
        header.set_size(bytes.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        ar.append(&header, bytes).expect("append plugin.toml");
        ar.into_inner()
            .expect("tar finish")
            .finish()
            .expect("gz finish");
    }

    let mut hasher = Sha256::new();
    hasher.update(&tar_buf);
    let sha256_hex = format!("{:x}", hasher.finalize());

    // ── Start wiremock server ─────────────────────────────────────────────────
    let mock_server = MockServer::start().await;

    // Serve index.json.
    let entry = PluginEntry {
        name: "wiremock-plugin".to_string(),
        version: "1.2.3".to_string(),
        description: "Integration test plugin".to_string(),
        tarball_url: format!("{}/plugins/wiremock-plugin.tar.gz", mock_server.uri()),
        sha256: sha256_hex.clone(),
    };
    Mock::given(method("GET"))
        .and(path("/index.json"))
        .respond_with(ResponseTemplate::new(200).set_body_json(vec![&entry]))
        .mount(&mock_server)
        .await;

    // Serve the tarball.
    Mock::given(method("GET"))
        .and(path("/plugins/wiremock-plugin.tar.gz"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(tar_buf.clone()))
        .mount(&mock_server)
        .await;

    // ── Step 1: list_remote returns the entry ─────────────────────────────────
    let registry_url = mock_server.uri();
    let adapter = MarketplaceAdapter::new(Some(registry_url.clone()));
    assert!(adapter.is_enabled());

    let entries = tokio::task::spawn_blocking({
        let adapter = MarketplaceAdapter::new(Some(registry_url.clone()));
        move || adapter.list_remote()
    })
    .await
    .expect("spawn_blocking join")
    .expect("list_remote");

    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].name, "wiremock-plugin");

    // ── Step 2: install into a temp plugins root ──────────────────────────────
    let plugins_root = TempDir::new().expect("plugins root");
    let plugin_dir = plugins_root.path().join("wiremock-plugin");

    let manifest = tokio::task::spawn_blocking({
        let adapter = MarketplaceAdapter::new(Some(registry_url.clone()));
        let entry_clone = entry.clone();
        let target = plugin_dir.clone();
        move || adapter.install(&entry_clone, &target)
    })
    .await
    .expect("spawn_blocking join")
    .expect("install");

    assert_eq!(manifest.name, "wiremock-plugin");
    assert_eq!(manifest.version, "1.2.3");
    assert!(plugin_dir.join("plugin.toml").exists());

    // ── Step 3: PluginManager lists it ───────────────────────────────────────
    let manager = PluginManager::new(plugins_root.path());
    let loaded = manager.load_all().expect("load_all after install");
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].name, "wiremock-plugin");

    // ── Step 4: Disable by rewriting plugin.toml ─────────────────────────────
    fs::write(
        plugin_dir.join("plugin.toml"),
        r#"name = "wiremock-plugin"
version = "1.2.3"
description = "Integration test plugin"
disabled = true
"#,
    )
    .expect("write disabled plugin.toml");

    let loaded_after_disable = manager.load_all().expect("load_all after disable");
    assert!(
        loaded_after_disable.is_empty(),
        "disabled plugin must be excluded from load_all"
    );
    assert!(
        manager.is_disabled("wiremock-plugin"),
        "is_disabled must return true for disabled plugin"
    );

    // ── Step 5: Uninstall (remove dir) ────────────────────────────────────────
    fs::remove_dir_all(&plugin_dir).expect("remove plugin dir");

    let loaded_after_uninstall = manager.load_all().expect("load_all after uninstall");
    assert!(
        loaded_after_uninstall.is_empty(),
        "plugin must be gone after uninstall"
    );
    assert!(
        !manager.is_disabled("wiremock-plugin"),
        "is_disabled returns false for non-existent plugin"
    );
}

// ─── Test 7: Settings cascade ────────────────────────────────────────────────

/// Full three-layer settings cascade:
/// 1. User settings provides a baseline model.
/// 2. Project settings overrides with a different model.
/// 3. Local overrides clears the model entirely.
///
/// Each layer is round-tripped through TOML file I/O (realistic filesystem use).
#[test]
fn test_settings_cascade_user_project_local() {
    use helios_extensibility::settings::{LocalOverrides, ProjectSettings, UserSettings, cascade};

    let fx = HeliosFixture::new();

    // Layer 1: user baseline.
    fx.write_user_settings(r#"default_model = "claude-haiku-4-5""#);
    // Layer 2: project override.
    fx.write_project_settings(r#"default_model = "claude-opus-4-7""#);
    // Layer 3: local — disables the model.
    fx.write_local_overrides(r#"disable_default_model = true"#);

    // ── Scenario A: user only ─────────────────────────────────────────────────
    let user_raw = fs::read_to_string(fx.user().join("settings.toml")).expect("user settings");
    let user: UserSettings = toml::from_str(&user_raw).expect("parse user settings");
    let effective_a = cascade(
        user.clone(),
        ProjectSettings::default(),
        LocalOverrides::default(),
    );
    assert_eq!(
        effective_a.default_model.as_deref(),
        Some("claude-haiku-4-5"),
        "user-only cascade should yield haiku"
    );

    // ── Scenario B: user + project ────────────────────────────────────────────
    let project_raw =
        fs::read_to_string(fx.project().join("settings.toml")).expect("project settings");
    let project: ProjectSettings = toml::from_str(&project_raw).expect("parse project settings");
    let effective_b = cascade(user.clone(), project.clone(), LocalOverrides::default());
    assert_eq!(
        effective_b.default_model.as_deref(),
        Some("claude-opus-4-7"),
        "project override must win over user baseline"
    );

    // ── Scenario C: user + project + local disable ────────────────────────────
    let local_raw =
        fs::read_to_string(fx.project().join("settings.local.toml")).expect("local overrides");
    let local: LocalOverrides = toml::from_str(&local_raw).expect("parse local overrides");
    let effective_c = cascade(user, project, local);
    assert!(
        effective_c.default_model.is_none(),
        "local disable must clear the model regardless of earlier layers"
    );
}
