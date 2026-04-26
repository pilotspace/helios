//! MCP (Model Context Protocol) integration services.
//!
//! - [`types`]: ConnectionState state machine, McpServerStatusPayload.
//! - [`manager`]: McpManager — connection lifecycle, reconnect, tool enumeration.

pub mod manager;
pub mod types;

pub use manager::McpManager;
pub use types::{ConnectionState, McpServerStatusPayload, McpStateError};
