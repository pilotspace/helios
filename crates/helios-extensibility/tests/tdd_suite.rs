//! TDD suite — 10 RED tests for `helios-extensibility`.
//!
//! All tests are written BEFORE implementation per the project's red/green
//! TDD discipline. They assert the public API contract; implementation
//! must make them green without changing the test bodies.

use std::fs;

use helios_extensibility::{
    agent_loader::AgentLoader,
    hook_registry::{HookConfig, HookEntry, HookRegistry, HookTrigger},
    output_style::OutputStyleLoader,
    settings::{LocalOverrides, ProjectSettings, UserSettings},
    slash_command::SlashCommandLoader,
};
use tempfile::TempDir;

// ─── helpers ─────────────────────────────────────────────────────────────────

fn write(dir: &TempDir, name: &str, content: &str) {
    let path = dir.path().join(name);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(&path, content).unwrap();
}

// ─── 1. test_slash_command_loader_loads_md ───────────────────────────────────

/// The loader must discover every `*.md` file inside the provided directory
/// and return one [`SlashCommand`] per file.
#[test]
fn test_slash_command_loader_loads_md() {
    let dir = TempDir::new().unwrap();
    write(
        &dir,
        "review.md",
        "---\nname: review\ndescription: Code review\nargs: [target_file]\n---\nPlease review.",
    );
    write(
        &dir,
        "explain.md",
        "---\nname: explain\ndescription: Explain code\n---\nExplain this.",
    );

    let loader = SlashCommandLoader::new(dir.path());
    let commands = loader.load_all().unwrap();
    assert_eq!(commands.len(), 2, "expected two slash commands");
}

// ─── 2. test_slash_command_frontmatter_parse ─────────────────────────────────

/// Frontmatter fields `name`, `description`, `args`, and `model` must all be
/// parsed correctly.
#[test]
fn test_slash_command_frontmatter_parse() {
    let dir = TempDir::new().unwrap();
    write(
        &dir,
        "review.md",
        "---\nname: review\ndescription: Code review session\nargs: [target_file]\nmodel: claude-sonnet-4-6\n---\nReview body.",
    );

    let loader = SlashCommandLoader::new(dir.path());
    let commands = loader.load_all().unwrap();
    let cmd = &commands[0];

    assert_eq!(cmd.name, "review");
    assert_eq!(cmd.description, "Code review session");
    assert_eq!(cmd.args, vec!["target_file"]);
    assert_eq!(cmd.model.as_deref(), Some("claude-sonnet-4-6"));
}

// ─── 3. test_slash_command_body_template ─────────────────────────────────────

/// The markdown body (after `---`) is stored verbatim as the prompt template.
#[test]
fn test_slash_command_body_template() {
    let dir = TempDir::new().unwrap();
    write(
        &dir,
        "review.md",
        "---\nname: review\ndescription: Code review\n---\nPlease review {{target_file}} for correctness.",
    );

    let loader = SlashCommandLoader::new(dir.path());
    let commands = loader.load_all().unwrap();
    assert!(
        commands[0].body.contains("{{target_file}}"),
        "body template must be preserved verbatim"
    );
}

// ─── 4. test_agent_loader_loads_named_agent ──────────────────────────────────

/// Named agent `.md` files must be parsed into `NamedAgent` with all
/// frontmatter fields populated.
#[test]
fn test_agent_loader_loads_named_agent() {
    let dir = TempDir::new().unwrap();
    write(
        &dir,
        "researcher.md",
        "---\nname: researcher\ndescription: Deep research agent\nmodel: claude-opus-4-7\nsystem_prompt: You are a thorough researcher.\n---\n",
    );

    let loader = AgentLoader::new(dir.path());
    let agents = loader.load_all().unwrap();
    assert_eq!(agents.len(), 1);
    let agent = &agents[0];
    assert_eq!(agent.name, "researcher");
    assert_eq!(agent.model.as_deref(), Some("claude-opus-4-7"));
    assert!(agent.system_prompt.contains("thorough researcher"));
}

// ─── 5. test_hook_registry_loads_hooks_json ──────────────────────────────────

/// `hooks.json` in claude-code shape must deserialise into a `HookRegistry`
/// with at least the `PreToolUse` bucket populated.
#[test]
fn test_hook_registry_loads_hooks_json() {
    let dir = TempDir::new().unwrap();
    write(
        &dir,
        "hooks.json",
        r#"{
  "PreToolUse": [{"matcher": "Bash:*", "hooks": [{"type": "command", "command": "echo pre"}]}],
  "PostToolUse": []
}"#,
    );

    let registry = HookRegistry::load(dir.path().join("hooks.json")).unwrap();
    let pre = registry.hooks_for(HookTrigger::PreToolUse);
    assert_eq!(pre.len(), 1);
    assert_eq!(pre[0].matcher, "Bash:*");
}

// ─── 6. test_hook_registry_matcher_prefix_match ──────────────────────────────

/// `Bash:*` must match a tool name `bash_run` (prefix match on the namespace
/// segment before `:`).
#[test]
fn test_hook_registry_matcher_prefix_match() {
    let entry = HookConfig {
        matcher: "Bash:*".to_string(),
        hooks: vec![HookEntry {
            kind: "command".to_string(),
            command: "echo pre".to_string(),
        }],
    };

    assert!(
        entry.matches_tool("bash_run"),
        "Bash:* should prefix-match bash_run"
    );
    assert!(
        entry.matches_tool("bash"),
        "Bash:* should match bare 'bash'"
    );
}

// ─── 7. test_hook_registry_matcher_exact_match ───────────────────────────────

/// `Write:exact` must NOT match `write_file` — wildcard `*` is required for
/// prefix matching beyond the exact tool name.
#[test]
fn test_hook_registry_matcher_exact_match() {
    let entry = HookConfig {
        matcher: "Write:exact".to_string(),
        hooks: vec![HookEntry {
            kind: "command".to_string(),
            command: "echo write".to_string(),
        }],
    };

    // The sub-specifier "exact" after the colon matches literally.
    assert!(
        !entry.matches_tool("write_file"),
        "Write:exact should NOT match write_file"
    );
    assert!(
        entry.matches_tool("Write:exact"),
        "Write:exact should match the literal string Write:exact"
    );
}

// ─── 8. test_output_style_loader_loads_md ────────────────────────────────────

/// Output-style `.md` files must be loaded with name derived from the filename
/// and body as the style prompt.
#[test]
fn test_output_style_loader_loads_md() {
    let dir = TempDir::new().unwrap();
    write(
        &dir,
        "concise.md",
        "---\nname: concise\ndescription: Terse responses\n---\nAlways be concise.",
    );

    let loader = OutputStyleLoader::new(dir.path());
    let styles = loader.load_all().unwrap();
    assert_eq!(styles.len(), 1);
    assert_eq!(styles[0].name, "concise");
    assert!(styles[0].prompt.contains("concise"));
}

// ─── 9. test_settings_cascade_project_overrides_user ─────────────────────────

/// When user settings and project settings both define a value, project wins.
#[test]
fn test_settings_cascade_project_overrides_user() {
    let user = UserSettings {
        default_model: Some("claude-haiku-4-5".to_string()),
    };
    let project = ProjectSettings {
        default_model: Some("claude-opus-4-7".to_string()),
    };
    let local = LocalOverrides::default();

    let effective = helios_extensibility::settings::cascade(user, project, local);
    assert_eq!(
        effective.default_model.as_deref(),
        Some("claude-opus-4-7"),
        "project setting must override user setting"
    );
}

// ─── 10. test_settings_cascade_local_can_disable_item ────────────────────────

/// Items marked `disabled: true` in `.local.toml` must be excluded from the
/// effective settings.
#[test]
fn test_settings_cascade_local_can_disable_item() {
    let user = UserSettings {
        default_model: Some("claude-sonnet-4-6".to_string()),
    };
    let project = ProjectSettings {
        default_model: None,
    };
    let local = LocalOverrides {
        disable_default_model: true,
    };

    let effective = helios_extensibility::settings::cascade(user, project, local);
    assert!(
        effective.default_model.is_none(),
        "local override disable_default_model should clear the model"
    );
}
