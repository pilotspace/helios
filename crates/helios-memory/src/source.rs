//! Episode-`source` prefix vocabulary.
//!
//! Seven `helios:<kind>/<sid>/<id>` namespaces per Phase 2 D-01
//! (`02-CONTEXT.md`). Every prefix is a `filter_str` substring Lunaris's
//! SQL-DSL `LIKE` operator understands; downstream adapters (`LunarisPort`,
//! `InMemoryPort`) auto-AND the [`session_scope_filter`] clause at the
//! recall boundary to enforce D-02 session isolation.

use helios_core::id::SessionId;

/// Transcript episodes — assistant + user turns.
pub const TRANSCRIPT: &str = "helios:transcript";
/// Tool-produced file bodies (scratchpad native; written by
/// `lunaris::HeliosScratchpad::write`).
pub const FS: &str = "helios:fs";
/// `helios_core::plan::PlanStep` / plan revisions.
pub const PLAN: &str = "helios:plan";
/// `helios_core::verify::VerifyReport` episodes.
pub const VERIFY: &str = "helios:verify";
/// Consolidator-promoted facts (emitted by the lunaris consolidator worker —
/// helios-memory itself does not produce episodes on this prefix; the lunaris
/// worker hydrates them when a topic message fires).
pub const CONSOLIDATE: &str = "helios:consolidate";
/// `helios_core::event::AgentEvent::Recalled` audit trail — optional; toggle
/// via `LunarisPortConfig::audit_recalls` (D-07; default off).
pub const RECALL: &str = "helios:recall";
/// `helios_core::event::AgentEvent::AsOfRead` audit trail — optional; toggle
/// via `LunarisPortConfig::audit_recalls` (D-07; default off).
pub const ASOF: &str = "helios:asof";

/// All seven registered source-kind prefixes.
///
/// The length is load-bearing: D-01 locks the vocabulary at exactly seven
/// namespaces; extensions require a new phase plan + CONTEXT update.
pub const ALL: [&str; 7] = [TRANSCRIPT, FS, PLAN, VERIFY, CONSOLIDATE, RECALL, ASOF];

/// Build a full `source` string of shape `"helios:<kind>/<sid>/<tail>"`.
///
/// `kind` should be one of the seven `pub const` prefixes in this module
/// (e.g. [`TRANSCRIPT`]); `tail` is the caller-supplied per-event suffix
/// (message id, file path, plan-node id, …).
#[must_use]
pub fn make(kind: &str, sid: &SessionId, tail: &str) -> String {
    format!("{kind}/{sid}/{tail}")
}

/// Build the session-scoped `filter_str` clause used by recall.
///
/// Per D-02: both adapters (`LunarisPort`, `InMemoryPort`) auto-AND this
/// clause at the `recall()` boundary — session scope is an invariant, not a
/// convention.
///
/// Returned form: `source LIKE 'helios:%/<sid>/%'`.
///
/// # Safety
///
/// `SessionId::Display` renders as `sess_<uuid-v7>`; the UUID body is
/// hex-only and the `sess_` prefix contains no SQL-meaningful characters, so
/// the returned literal is single-quote-bounded and cannot be broken out of
/// by any well-formed `SessionId`. The STRIDE register at plan scope
/// (T-02-01-03) accepts this boundary for v1.
#[must_use]
pub fn session_scope_filter(sid: &SessionId) -> String {
    format!("source LIKE 'helios:%/{sid}/%'")
}

#[cfg(test)]
mod tests {
    use super::{
        ALL, ASOF, CONSOLIDATE, FS, PLAN, RECALL, TRANSCRIPT, VERIFY, make, session_scope_filter,
    };
    use helios_core::id::SessionId;

    #[test]
    fn all_seven_prefixes_start_with_helios_colon() {
        assert_eq!(ALL.len(), 7, "D-01 locks SEVEN prefix namespaces");
        for p in ALL {
            assert!(
                p.starts_with("helios:"),
                "prefix '{p}' must start with 'helios:'",
            );
        }
    }

    #[test]
    fn all_prefixes_are_distinct() {
        // Sanity: no accidental duplicate across the seven.
        let mut seen = std::collections::HashSet::new();
        for p in ALL {
            assert!(seen.insert(p), "duplicate prefix in ALL: {p}");
        }
        // And the module-level constants match ALL positionally.
        assert_eq!(
            ALL,
            [TRANSCRIPT, FS, PLAN, VERIFY, CONSOLIDATE, RECALL, ASOF],
        );
    }

    #[test]
    fn make_transcript_has_three_slash_segments() {
        let sid = SessionId::new();
        let s = make(TRANSCRIPT, &sid, "msg-001");
        assert!(s.starts_with("helios:transcript/"), "got: {s}");
        assert!(s.ends_with("/msg-001"), "got: {s}");
        // "helios:transcript" + "/" + sid + "/" + "msg-001" → exactly 2 slashes
        // after the leading "helios:" colon (we count full slashes in the path).
        assert_eq!(
            s.matches('/').count(),
            2,
            "three segments = two slashes: {s}",
        );
    }

    #[test]
    fn session_scope_filter_starts_with_source_like() {
        let sid = SessionId::new();
        let f = session_scope_filter(&sid);
        assert!(f.starts_with("source LIKE 'helios:%/"), "got: {f}");
        assert!(f.ends_with("/%'"), "got: {f}");
    }

    #[test]
    fn session_scope_filter_escapes_sid_literally() {
        // SessionId Display includes the `sess_`-prefixed form; confirm the
        // formatter doesn't double-escape quotes or break the LIKE literal.
        let sid = SessionId::new();
        let f = session_scope_filter(&sid);
        assert!(
            f.contains(&format!("/{sid}/")),
            "sid '{sid}' must appear verbatim in filter: {f}",
        );
        assert_eq!(
            f.matches('\'').count(),
            2,
            "exactly two single quotes bound the LIKE literal: {f}",
        );
    }
}
