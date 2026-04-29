//! Settings cascade: user → project → local.
//!
//! # Cascade semantics
//!
//! 1. **User settings** (`~/.helios/settings.toml`) provide the global
//!    baseline.
//! 2. **Project settings** (`.helios/settings.toml`) override any field
//!    that is `Some(_)` at the project level.
//! 3. **Local overrides** (`.helios/settings.local.toml`) can `disable`
//!    specific fields that were set at an earlier layer.
//!
//! The `.local.toml` file is `.gitignore`-listed by convention so that
//! developer-specific disables don't leak into shared project config.

use serde::{Deserialize, Serialize};

/// User-level settings (baseline, lowest precedence).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UserSettings {
    /// The default model for all sessions unless overridden.
    pub default_model: Option<String>,
}

/// Project-level settings (middle precedence; overrides user).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProjectSettings {
    /// The default model for sessions in this project.
    pub default_model: Option<String>,
}

/// Local overrides (highest precedence; can disable fields).
///
/// Stored in `.helios/settings.local.toml` which should be `.gitignore`d.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LocalOverrides {
    /// When `true`, the effective `default_model` is cleared regardless of
    /// what the user or project settings say.
    #[serde(default)]
    pub disable_default_model: bool,
}

/// The effective settings after the full cascade has been applied.
#[derive(Debug, Clone, Default)]
pub struct EffectiveSettings {
    /// The resolved default model, or `None` if disabled or unset.
    pub default_model: Option<String>,
}

/// Apply the three-layer cascade and return the effective settings.
///
/// Priority order (highest wins): local disable → project value → user value.
///
/// # Arguments
///
/// * `user`    — baseline settings from `~/.helios/settings.toml`
/// * `project` — project override from `.helios/settings.toml`
/// * `local`   — developer-local disables from `.helios/settings.local.toml`
pub fn cascade(
    user: UserSettings,
    project: ProjectSettings,
    local: LocalOverrides,
) -> EffectiveSettings {
    // Start from user baseline.
    let mut default_model = user.default_model;

    // Project layer overrides when explicitly set.
    if project.default_model.is_some() {
        default_model = project.default_model;
    }

    // Local layer can disable regardless of earlier layers.
    if local.disable_default_model {
        default_model = None;
    }

    EffectiveSettings { default_model }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cascade_user_baseline() {
        let user = UserSettings {
            default_model: Some("haiku".to_string()),
        };
        let effective = cascade(user, ProjectSettings::default(), LocalOverrides::default());
        assert_eq!(effective.default_model.as_deref(), Some("haiku"));
    }

    #[test]
    fn test_cascade_project_none_does_not_clear_user() {
        let user = UserSettings {
            default_model: Some("haiku".to_string()),
        };
        let project = ProjectSettings {
            default_model: None,
        };
        let effective = cascade(user, project, LocalOverrides::default());
        assert_eq!(effective.default_model.as_deref(), Some("haiku"));
    }

    #[test]
    fn test_cascade_all_unset_returns_none() {
        let effective = cascade(
            UserSettings::default(),
            ProjectSettings::default(),
            LocalOverrides::default(),
        );
        assert!(effective.default_model.is_none());
    }
}
