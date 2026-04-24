//! Library-surface namespace for MCP subcommand handlers.
//!
//! The actual implementations live at [`crate::cli::mcp`]; this module
//! re-exports them so the `helios_cli::mcp::*` path mirrors the rest of
//! the CLI's module shape. Subcommand dispatch is wired via
//! `helios_cli::cli::mcp::run_action`.

pub use crate::cli::mcp::run_action;
