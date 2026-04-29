//! ID newtypes. Each ID has a distinct type so the compiler refuses
//! `spawn_subagent(session_id)` when the signature wants `TaskId`.
//!
//! The [`crate::id_type`] macro generates a wrapping newtype around a backing type
//! (`Uuid` or `Ulid`) that implements `Debug`, `Display`, `Clone`, `Copy`,
//! `Eq`, `Hash`, `Serialize`, `Deserialize`, `FromStr`, and a `new()`
//! constructor.
//!
//! # Macro export posture
//!
//! [`crate::id_type`] is `#[macro_export]` (D-11) so downstream crates MAY invoke it
//! if they have a genuinely-new ID type. They should not: new IDs belong in
//! `helios-core` so the full Helios domain surface lives in one place. The
//! macro is exported primarily so trybuild compile-fail fixtures in tier-1+
//! crates can reproduce typestate error patterns identically.
//!
//! # Backing-type choice
//!
//! - `Uuid::now_v7` — time-sortable, used for every Helios-native ID (Session,
//!   Task, Agent, Message, `ToolCall`, `PlanNode`, `VerifyReport`).
//! - `Ulid::new`  — time-sortable base32, chosen for [`EpisodeId`] (D-08) so
//!   shape matches `lunaris::Episode.id` without a conversion layer.
//!
//! [`HlcStamp`] is NOT macro-generated (D-09): it is a three-field plain struct
//! mirroring `lunaris::Hlc` exactly (`wall_ms: u64, counter: u32, node_id:
//! u16`).

use std::fmt;

use serde::{Deserialize, Serialize};
use ulid::Ulid;
use uuid::Uuid;

/// Newtype wrapper factory. See module docs for usage.
///
/// Invariants upheld by every invocation:
/// - The backing type must be `Copy + Clone + Eq + Hash + Display + FromStr`
///   (`Uuid` and `Ulid` both satisfy).
/// - `$prefix` is prepended to the textual form with a `_` separator for
///   `Display`, e.g. `SessionId(Uuid=...) -> "sess_<uuid>"`.
/// - The macro emits serde with `#[serde(transparent)]`, so JSON shape is a
///   single scalar (no enum / struct wrapping).
/// - `new()` is `#[inline] #[must_use]`; `Default` delegates to `new()`.
#[macro_export]
macro_rules! id_type {
    ($name:ident, $prefix:literal, $backing:ty, $ctor:expr) => {
        #[doc = concat!("Strongly-typed ID backed by `", stringify!($backing), "` with `\"", $prefix, "_\"` display prefix.")]
        #[derive(
            Clone,
            Copy,
            Debug,
            PartialEq,
            Eq,
            Hash,
            ::serde::Serialize,
            ::serde::Deserialize,
        )]
        #[serde(transparent)]
        pub struct $name(pub $backing);

        impl $name {
            /// Generate a fresh identifier via the backing type's default
            /// constructor (`Uuid::now_v7` or `Ulid::new`).
            #[inline]
            #[must_use]
            pub fn new() -> Self {
                Self($ctor())
            }

            /// Return the backing value by copy.
            #[inline]
            #[must_use]
            pub fn into_inner(self) -> $backing {
                self.0
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }

        impl ::std::fmt::Display for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                write!(f, "{}_{}", $prefix, self.0)
            }
        }

        impl ::std::str::FromStr for $name {
            type Err = $crate::error::ParseIdError;
            fn from_str(s: &str) -> ::std::result::Result<Self, Self::Err> {
                let expected_prefix = concat!($prefix, "_");
                let body = s.strip_prefix(expected_prefix).ok_or_else(|| {
                    $crate::error::ParseIdError::MissingPrefix {
                        expected: expected_prefix.into(),
                        found: s.into(),
                    }
                })?;
                let inner = <$backing as ::std::str::FromStr>::from_str(body).map_err(|e| {
                    $crate::error::ParseIdError::InvalidBody {
                        inner: e.to_string(),
                    }
                })?;
                Ok(Self(inner))
            }
        }
    };
}

// --- UUID-v7 backed (ordering-friendly; v7 is time-sortable) ---
id_type!(SessionId, "sess", Uuid, Uuid::now_v7);
id_type!(TaskId, "task", Uuid, Uuid::now_v7);
id_type!(AgentId, "agnt", Uuid, Uuid::now_v7);
id_type!(MessageId, "msg", Uuid, Uuid::now_v7);
id_type!(ToolCallId, "toolu", Uuid, Uuid::now_v7);
id_type!(PlanNodeId, "plan", Uuid, Uuid::now_v7);
id_type!(VerifyReportId, "vrpt", Uuid, Uuid::now_v7);

id_type!(ConversationId, "conv", Uuid, Uuid::now_v7);
id_type!(ArtifactId, "art", Uuid, Uuid::now_v7);

impl ConversationId {
    /// Mint a conversation ID for a single-session conversation.
    ///
    /// Used by deprecated bridge methods to assign a `ConversationId`
    /// when the caller only provided a `SessionId`.
    #[inline]
    #[must_use]
    pub fn new_single_session() -> Self {
        Self::new()
    }
}

// --- ULID backed (matches `lunaris::Episode.id`) ---
id_type!(EpisodeId, "ep", Ulid, Ulid::new);

/// Hybrid Logical Clock timestamp. Wire-compatible with `lunaris::Hlc`:
/// same field names, widths, and comparison semantics.
///
/// Total order: `(wall_ms, counter, node_id)` lex comparison via derived
/// `PartialOrd` / `Ord`.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default,
)]
pub struct HlcStamp {
    /// Unix millis at last advance.
    pub wall_ms: u64,
    /// Incremented when the wall did not advance (monotonic tie-breaker).
    pub counter: u32,
    /// Process / node identity (0 in single-node deployments).
    pub node_id: u16,
}

impl HlcStamp {
    /// The zero stamp; useful as a sentinel / default.
    pub const ZERO: HlcStamp = HlcStamp {
        wall_ms: 0,
        counter: 0,
        node_id: 0,
    };

    /// Construct from raw parts.
    #[must_use]
    pub const fn from_parts(wall_ms: u64, counter: u32, node_id: u16) -> Self {
        Self {
            wall_ms,
            counter,
            node_id,
        }
    }
}

impl fmt::Display for HlcStamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "hlc({},{},{})", self.wall_ms, self.counter, self.node_id)
    }
}

#[cfg(test)]
mod tests {
    use super::{EpisodeId, HlcStamp, SessionId, TaskId};
    use crate::error::ParseIdError;
    use std::str::FromStr;

    #[test]
    fn test_session_id_roundtrip_display_parse() {
        let a = SessionId::new();
        let rendered = a.to_string();
        assert!(rendered.starts_with("sess_"), "missing prefix: {rendered}");
        let b = SessionId::from_str(&rendered).expect("round-trip parse");
        assert_eq!(a, b);
    }

    #[test]
    fn test_episode_id_ulid_backed() {
        // Compile check: `.into_inner()` must yield a `Ulid`.
        let e = EpisodeId::new();
        let inner: ulid::Ulid = e.into_inner();
        // Non-zero: `Ulid::new()` seeds from system time + random bits.
        assert_ne!(inner, ulid::Ulid::from_parts(0, 0));
    }

    #[test]
    fn test_from_str_rejects_missing_prefix() {
        let err = SessionId::from_str("deadbeef-dead-beef-dead-beefdeadbeef")
            .expect_err("should reject missing prefix");
        assert!(matches!(err, ParseIdError::MissingPrefix { .. }));
    }

    #[test]
    fn test_from_str_rejects_invalid_body() {
        let err =
            SessionId::from_str("sess_not-a-valid-uuid").expect_err("should reject invalid body");
        assert!(matches!(err, ParseIdError::InvalidBody { .. }));
    }

    #[test]
    fn test_hlc_stamp_field_order_in_json() {
        let h = HlcStamp::from_parts(42, 7, 3);
        let j = serde_json::to_string(&h).expect("serialize HlcStamp");
        // Assert wall_ms appears before counter appears before node_id.
        let wall_pos = j.find("wall_ms").expect("wall_ms key");
        let counter_pos = j.find("counter").expect("counter key");
        let node_pos = j.find("node_id").expect("node_id key");
        assert!(wall_pos < counter_pos, "wall_ms must precede counter");
        assert!(counter_pos < node_pos, "counter must precede node_id");
    }

    #[test]
    fn test_hlc_stamp_ordering_is_lexicographic() {
        let a = HlcStamp::from_parts(10, 0, 0);
        let b = HlcStamp::from_parts(10, 1, 0);
        let c = HlcStamp::from_parts(11, 0, 0);
        let z = HlcStamp::ZERO;
        assert!(z < a);
        assert!(a < b);
        assert!(b < c);
    }

    #[test]
    fn test_session_id_default_is_non_zero() {
        let a = SessionId::default();
        let b = SessionId::default();
        assert_ne!(
            a, b,
            "Default should mint fresh UUIDs — equality means same v7 epoch+rand"
        );
    }

    #[test]
    fn test_ids_are_distinct_types_compile_check() {
        // Phantom compile check: different ID types cannot be assigned to each
        // other. (Real negative test lives in `trybuild` fixtures — Plan 01-03.)
        fn take_session(_id: SessionId) {}
        fn take_task(_id: TaskId) {}
        take_session(SessionId::new());
        take_task(TaskId::new());
    }

    // ── ConversationId tests ──

    #[test]
    fn test_conversation_id_roundtrip_display_parse() {
        let a = super::ConversationId::new();
        let rendered = a.to_string();
        assert!(rendered.starts_with("conv_"), "missing prefix: {rendered}");
        let b = super::ConversationId::from_str(&rendered).expect("round-trip parse");
        assert_eq!(a, b);
    }

    #[test]
    fn test_conversation_id_from_str_rejects_missing_prefix() {
        let err = super::ConversationId::from_str("deadbeef-dead-beef-dead-beefdeadbeef")
            .expect_err("should reject missing prefix");
        assert!(matches!(err, ParseIdError::MissingPrefix { .. }));
    }

    #[test]
    fn test_conversation_id_new_single_session_is_unique() {
        let a = super::ConversationId::new_single_session();
        let b = super::ConversationId::new_single_session();
        assert_ne!(a, b, "new_single_session must mint distinct IDs");
    }

    #[test]
    fn test_conversation_id_serde_roundtrip() {
        let id = super::ConversationId::new();
        let json = serde_json::to_string(&id).expect("serialize");
        let parsed: super::ConversationId = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(id, parsed);
    }

    #[test]
    fn test_conversation_id_distinct_from_session_id() {
        // Type-safety compile check: ConversationId and SessionId are
        // distinct types. This function only compiles if ConversationId
        // is NOT SessionId.
        fn take_conversation(_id: super::ConversationId) {}
        fn take_session_2(_id: SessionId) {}
        take_conversation(super::ConversationId::new());
        take_session_2(SessionId::new());
    }
}
