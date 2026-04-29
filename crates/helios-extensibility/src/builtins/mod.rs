//! Built-in slash command metadata registry.
//!
//! # Design
//!
//! Built-in slash commands are statically defined in code rather than loaded
//! from `.md` files.  This module exposes:
//!
//! - [`BuiltinSlashCommandMeta`] — pure static metadata (name, description,
//!   argument spec) with **no handler** and **no I/O** deps.  Safe to
//!   enumerate at any tier without pulling memory or engine deps.
//! - [`all_builtins`] — returns a `&'static [BuiltinSlashCommandMeta]` slice
//!   covering every built-in command registered in this crate.
//!
//! # Handler separation
//!
//! The handler implementations (which call `ConversationDigestRecipe`) live in
//! `helios-memory::recipes::compact_command` to respect the crate tier
//! ordering:
//!
//! | Tier | Crate                | Role                          |
//! |------|----------------------|-------------------------------|
//! | 1    | `helios-memory`      | Handler impls + recipe calls  |
//! | —    | `helios-extensibility` | Metadata registry + loader  |
//!
//! `helios-extensibility` must NOT depend on `helios-memory` (same/higher
//! tier).  Wiring handlers to metadata is the engine's responsibility at
//! bootstrap time.
//!
//! # Argument convention
//!
//! - `args` lists the positional argument names in declaration order.
//! - A trailing `?` suffix on a name marks an optional argument (convention
//!   only — not enforced by this crate; the handler enforces it).

pub mod compact;

/// Static metadata for a single built-in slash command.
///
/// Built-in commands are distinguished from file-loaded [`crate::slash_command::SlashCommand`]s
/// by their `source`, which is always [`BuiltinSource::Builtin`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuiltinSlashCommandMeta {
    /// Command name as typed by the user (no leading `/`).
    pub name: &'static str,
    /// Short description shown in the command palette.
    pub description: &'static str,
    /// Positional argument names in declaration order.  A trailing `?` marks
    /// an optional argument by convention.
    pub args: &'static [&'static str],
}

/// Return all registered built-in slash commands.
///
/// Callers (typically the engine bootstrap) use this to merge the builtin
/// registry with file-loaded commands from [`crate::slash_command::SlashCommandLoader`].
///
/// # Example
///
/// ```rust
/// use helios_extensibility::builtins::all_builtins;
/// let builtins = all_builtins();
/// assert!(builtins.iter().any(|b| b.name == "compact"));
/// assert!(builtins.iter().any(|b| b.name == "unpack"));
/// ```
#[must_use]
pub fn all_builtins() -> &'static [BuiltinSlashCommandMeta] {
    &[compact::COMPACT_META, compact::UNPACK_META]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_all_builtins_contains_compact_and_unpack() {
        let builtins = all_builtins();
        assert!(
            builtins.iter().any(|b| b.name == "compact"),
            "compact must be registered"
        );
        assert!(
            builtins.iter().any(|b| b.name == "unpack"),
            "unpack must be registered"
        );
    }

    #[test]
    fn test_all_builtins_are_non_empty() {
        let builtins = all_builtins();
        assert!(!builtins.is_empty(), "builtin registry must not be empty");
        for b in builtins {
            assert!(!b.name.is_empty(), "builtin name must not be empty");
            assert!(
                !b.description.is_empty(),
                "builtin description must not be empty"
            );
        }
    }

    #[test]
    fn test_builtin_names_are_unique() {
        let builtins = all_builtins();
        let mut seen = std::collections::HashSet::new();
        for b in builtins {
            assert!(seen.insert(b.name), "duplicate builtin name: {}", b.name);
        }
    }
}
