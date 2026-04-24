//! Compile-fail suite for `Session<S>` typestate. Every fixture pins an
//! invariant that must remain a compile error even as rustc evolves. Paired
//! `.stderr` snapshots ensure silent diagnostic drift breaks CI loudly
//! (RESEARCH.md §7.5, §7.6; ROADMAP.md Phase 1 SC-3).
//!
//! Six `compile_fail` fixtures plus one positive control:
//! - `finished_cannot_begin_stream.rs` — terminal `Finished` has no outgoing
//!   edges.
//! - `idle_cannot_reflect.rs` — `reflect()` is only defined on `Verifying`.
//! - `verifying_cannot_reflect_twice.rs` — `reflect()` is not idempotent.
//! - `cancelled_is_terminal.rs` — terminal `Cancelled` has no outgoing edges.
//! - `id_newtype_mismatch.rs` — distinct ID newtypes do not unify.
//! - `seal_escape.rs` — external crates cannot implement `SessionState`.
//! - `session_clone_preserved.rs` — positive control (MUST compile).

#[test]
fn typestate_compile_fail() {
    let t = trybuild::TestCases::new();
    t.compile_fail("tests/compile_fail/finished_cannot_begin_stream.rs");
    t.compile_fail("tests/compile_fail/idle_cannot_reflect.rs");
    t.compile_fail("tests/compile_fail/verifying_cannot_reflect_twice.rs");
    t.compile_fail("tests/compile_fail/cancelled_is_terminal.rs");
    t.compile_fail("tests/compile_fail/id_newtype_mismatch.rs");
    t.compile_fail("tests/compile_fail/seal_escape.rs");
    t.compile_fail("tests/compile_fail/idle_cannot_begin_compact.rs");
    t.pass("tests/compile_fail/session_clone_preserved.rs");
}
