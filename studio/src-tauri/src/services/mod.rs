//! Backend service modules for Helios Studio.
//!
//! - [`agent`]: Agent services (checkpoints, permissions, cost tracking, spend cap).
//! - [`keychain`]: OS-native secure credential storage wrapper.
//! - [`mcp`]: MCP connection state machine and server status types.
//! - [`memory`]: Project-scoped memory service with bi-temporal entries.
//! - [`model_config`]: BYOK provider configuration store with model catalogs.
//! - [`project`]: Project CRUD service with in-memory store (Phase 12).

pub mod agent;
pub mod export;
pub mod keychain;
pub mod mcp;
pub mod memory;
pub mod model_config;
pub mod project;
pub mod resilience;
pub mod updater;
