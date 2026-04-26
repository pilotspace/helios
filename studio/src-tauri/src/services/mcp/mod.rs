//! MCP (Model Context Protocol) integration services.
//!
//! - [`types`]: ConnectionState state machine, McpServerStatusPayload.

pub mod types;

pub use types::{ConnectionState, McpServerStatusPayload, McpStateError};
