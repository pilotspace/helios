//! Cloud sync for `~/.helios/` — git init, debounced commit, push, and
//! HLC-based conflict resolution.
//!
//! # Sub-modules
//!
//! - [`repo`] — git repo initialisation, debounced commit loop, and push-via-CLI.
//! - [`conflict`] — pull + HLC LWW conflict resolver + conflict-branch tagging.

pub mod conflict;
pub mod repo;
