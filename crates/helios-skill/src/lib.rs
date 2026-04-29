//! `helios-skill` — SKILL.md file loader and manifest parser.
//!
//! This crate provides:
//! - [`SkillManifest`] — the parsed representation of a single `SKILL.md` file.
//! - [`SkillLoader`] — discovers skills from user and project search paths,
//!   applying project-overrides-user semantics on name collision.
//! - [`SkillError`] / [`SkillResult`] — error hierarchy for all skill operations.
//!
//! # SKILL.md format
//!
//! ```markdown
//! ---
//! name: my-skill
//! description: One-liner shown in the command palette
//! triggers: [keyword1, keyword2]
//! model: claude-opus-4-7   # optional; overrides the session default
//! ---
//! System-prompt body. Files live at {{skill.dir}}/src.
//! ```
//!
//! `{{skill.dir}}` in the body is replaced at parse time with the absolute
//! path of the skill directory.
//!
//! # Directory layout
//!
//! ```text
//! <base>/
//!   my-skill/
//!     SKILL.md
//!   another-skill/
//!     SKILL.md
//! ```
//!
//! Typical paths:
//! - User skills: `~/.helios/skills/`
//! - Project skills: `<project>/.helios/skills/`

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod error;
pub mod loader;
pub mod manifest;

pub use error::{SkillError, SkillResult};
pub use loader::SkillLoader;
pub use manifest::{SkillManifest, parse_skill_md};
