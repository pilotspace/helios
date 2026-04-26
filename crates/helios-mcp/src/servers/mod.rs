//! In-process MCP server implementations.
//!
//! Each server in this module wraps a domain port and exposes its operations
//! as namespaced MCP tools over an [`crate::inprocess::InProcessTransportPair`].
//!
//! Currently provided servers:
//! - [`artifact`] — 5-verb artifact CRUD server wrapping [`ArtifactServerBridge`].
//! - [`session`]  — skeleton session server (0 tools; MCP-06 deferred).
//! - [`memory`]   — skeleton memory server (0 tools; MCP-07 deferred).
//!
//! [`ArtifactServerBridge`]: artifact::ArtifactServerBridge

pub mod artifact;
pub mod memory;
pub mod session;
