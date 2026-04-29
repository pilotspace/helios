//! Metadata declarations for the `/compact` and `/unpack` built-in slash
//! commands.
//!
//! # What lives here
//!
//! **Static metadata only** — name, description, argument spec.  No I/O, no
//! memory port, no recipe calls.  This file may be compiled in any build
//! configuration without pulling `helios-memory` as a dependency.
//!
//! # What lives in `helios-memory`
//!
//! The handler implementations (`CompactCommandHandler`, `UnpackCommandHandler`)
//! that call `ConversationDigestRecipe::digest` / `unpack_to_turns` are in
//! `helios-memory::recipes::compact_command`.  The engine wires metadata to
//! handlers at bootstrap.
//!
//! # `/compact` command
//!
//! Summarises the current conversation into a `ConversationDigest` episode.
//! Accepts an optional `turn_window` argument (default: 20).  Returns the
//! digest episode id on success.
//!
//! Usage: `/compact [turn_window]`
//!
//! # `/unpack` command
//!
//! Reverses a digest episode back into its source turns.  Requires the
//! `episode_id` of the digest episode.  Returns the source episodes in
//! chronological order.
//!
//! Usage: `/unpack <episode_id>`

use super::BuiltinSlashCommandMeta;

/// Metadata for the `/compact` built-in slash command.
pub const COMPACT_META: BuiltinSlashCommandMeta = BuiltinSlashCommandMeta {
    name: "compact",
    description: "Compact the current conversation into a digest episode. \
                  Accepts an optional turn_window argument (default: 20).",
    args: &["turn_window?"],
};

/// Metadata for the `/unpack` built-in slash command.
pub const UNPACK_META: BuiltinSlashCommandMeta = BuiltinSlashCommandMeta {
    name: "unpack",
    description: "Unpack a digest episode back into its source turns. \
                  Requires the episode_id of the digest episode.",
    args: &["episode_id"],
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_compact_meta_fields() {
        assert_eq!(COMPACT_META.name, "compact");
        assert!(!COMPACT_META.description.is_empty());
        assert_eq!(COMPACT_META.args, &["turn_window?"]);
    }

    #[test]
    fn test_unpack_meta_fields() {
        assert_eq!(UNPACK_META.name, "unpack");
        assert!(!UNPACK_META.description.is_empty());
        assert_eq!(UNPACK_META.args, &["episode_id"]);
    }

    #[test]
    fn test_unpack_requires_episode_id_arg() {
        // /unpack requires exactly one non-optional arg.
        assert_eq!(UNPACK_META.args.len(), 1);
        let arg = UNPACK_META.args[0];
        // Must not end in '?' — it is mandatory.
        assert!(
            !arg.ends_with('?'),
            "episode_id must be a required arg (no trailing '?')"
        );
    }
}
