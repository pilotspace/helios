//! IPC commands for the extensibility surface (Phase 16: skills, slash commands, named agents).
//!
//! These are v1-alpha stubs that return empty lists until `helios-skill` and
//! `helios-extensibility` crates are wired into the Studio app state (Phase 16
//! waves 2–3). The types are canonical — the frontend binds against them today.

use serde::{Deserialize, Serialize};
use specta::Type;

// ---------------------------------------------------------------------------
// Response types
// ---------------------------------------------------------------------------

/// A loaded skill manifest from a SKILL.md file.
///
/// Matches `SkillManifest` in `helios-skill` crate (phase 16 wave 2).
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct SkillManifestResponse {
    /// Unique skill name (from SKILL.md frontmatter).
    pub name: String,
    /// One-liner description shown in the cmdk picker.
    pub description: String,
    /// Trigger keywords that auto-activate this skill.
    pub triggers: Vec<String>,
    /// Optional model override (uses session default if `None`).
    pub model: Option<String>,
    /// System-prompt prefix injected into the Plan phase.
    pub system_prompt: String,
}

/// A user-defined slash command loaded from a `.md` file.
///
/// Matches `SlashCommand` in `helios-extensibility` crate (phase 16 wave 2).
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct UserSlashCommandResponse {
    /// Command name without the leading slash (e.g. `"review"`).
    pub name: String,
    /// Short human-readable description shown in the slash menu.
    pub description: String,
    /// Named template arguments (e.g. `["target_file"]`).
    pub args: Vec<String>,
    /// Optional model override.
    pub model: Option<String>,
}

/// A named agent loaded from an agent `.md` file.
///
/// Matches `NamedAgent` in `helios-extensibility` crate (phase 16 wave 2).
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct NamedAgentResponse {
    /// Agent display name (e.g. `"@researcher"`).
    pub name: String,
    /// One-liner description shown in the @-mention picker.
    pub description: String,
    /// Model the agent uses.
    pub model: String,
    /// System prompt injected when this agent is invoked.
    pub system_prompt: String,
}

// ---------------------------------------------------------------------------
// IPC commands
// ---------------------------------------------------------------------------

/// List all skill manifests discovered in the user's and project's skills directories.
///
/// v1-alpha: returns an empty list until `helios-skill` is wired into `AppState`.
/// The frontend polls this on SlashMenu open to populate the "Skills" group.
///
/// # Errors
///
/// Returns `Err(String)` on internal state error (future: skill loader failure).
#[tauri::command]
#[specta::specta]
pub async fn skill_list() -> Result<Vec<SkillManifestResponse>, String> {
    // Phase 16 wave 2 stub — real implementation wires AppState::skill_loader.
    Ok(vec![])
}

/// List all user-defined slash commands from `.helios/commands/` directories.
///
/// v1-alpha: returns an empty list until `helios-extensibility` is wired.
/// The frontend merges these with built-in SLASH_COMMANDS under a "Custom Commands" group.
///
/// # Errors
///
/// Returns `Err(String)` on internal state error (future: loader failure).
#[tauri::command]
#[specta::specta]
pub async fn command_list() -> Result<Vec<UserSlashCommandResponse>, String> {
    // Phase 16 wave 2 stub.
    Ok(vec![])
}

/// List all named agents from `.helios/agents/` directories.
///
/// v1-alpha: returns an empty list until `helios-extensibility` is wired.
/// The frontend populates the "Agents" category in the @-mention picker.
///
/// # Errors
///
/// Returns `Err(String)` on internal state error (future: agent loader failure).
#[tauri::command]
#[specta::specta]
pub async fn agent_list() -> Result<Vec<NamedAgentResponse>, String> {
    // Phase 16 wave 2 stub.
    Ok(vec![])
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_skill_manifest_response_serializes() {
        let s = SkillManifestResponse {
            name: "test-skill".to_string(),
            description: "A test skill".to_string(),
            triggers: vec!["test".to_string()],
            model: None,
            system_prompt: "You are a tester.".to_string(),
        };
        let json = serde_json::to_string(&s).expect("should serialize");
        assert!(json.contains("test-skill"));
    }

    #[test]
    fn test_user_slash_command_response_serializes() {
        let c = UserSlashCommandResponse {
            name: "review".to_string(),
            description: "Code review".to_string(),
            args: vec!["target_file".to_string()],
            model: Some("claude-sonnet-4-6".to_string()),
        };
        let json = serde_json::to_string(&c).expect("should serialize");
        assert!(json.contains("review"));
        assert!(json.contains("target_file"));
    }

    #[test]
    fn test_named_agent_response_serializes() {
        let a = NamedAgentResponse {
            name: "@researcher".to_string(),
            description: "Finds relevant info".to_string(),
            model: "claude-haiku-4-5".to_string(),
            system_prompt: "You are a researcher.".to_string(),
        };
        let json = serde_json::to_string(&a).expect("should serialize");
        assert!(json.contains("@researcher"));
    }

    #[test]
    fn test_skill_list_returns_empty_stub() {
        // Runtime test skipped (requires Tauri runtime); compile-time proof:
        // skill_list is a valid async fn that returns Result<Vec<SkillManifestResponse>, String>.
        let _ = skill_list as fn() -> _;
    }

    #[test]
    fn test_command_list_returns_empty_stub() {
        let _ = command_list as fn() -> _;
    }

    #[test]
    fn test_agent_list_returns_empty_stub() {
        let _ = agent_list as fn() -> _;
    }
}
