//! Extensibility surface for Helios: slash commands, named agents, hook
//! registry, output styles, and settings cascade.
//!
//! # Layer contract
//! This crate sits at the *infrastructure* layer — it performs file I/O and
//! directory scanning. It depends on `helios-core` for shared domain types
//! (`HookEvent`) but introduces no engine-layer deps.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod agent_loader;
pub mod builtins;
pub mod error;
pub mod hook_dispatcher;
pub mod hook_registry;
pub mod marketplace;
pub mod output_style;
pub mod plugin_manager;
pub mod settings;
pub mod slash_command;

pub use error::ExtensibilityError;

/// A convenience result alias for this crate.
pub type Result<T> = std::result::Result<T, ExtensibilityError>;

/// Top-level facade that owns all extensibility sub-loaders.
///
/// Construct with [`ExtensibilityLoader::new`] providing the user-level
/// and project-level `.helios/` root paths.
pub struct ExtensibilityLoader {
    /// Slash command loader.
    pub commands: slash_command::SlashCommandLoader,
    /// Named agent loader.
    pub agents: agent_loader::AgentLoader,
    /// Hook registry (command-handler only in v1).
    pub hooks: hook_registry::HookRegistry,
    /// Output style loader.
    pub output_styles: output_style::OutputStyleLoader,
}
