//! Trybuild compile-fail harness — pins seven illegal `Session<S>` typestate
//! transitions at the engine's public surface per CONTEXT D-32.
//!
//! These fixtures duplicate a few of the helios-core compile-fail suite on
//! purpose: D-32 wants the engine-side consumer of the session typestate to
//! prove, at CI time, that the forbidden transitions it relies on staying
//! forbidden are still rejected by rustc. Engine-side fixtures catch drift
//! that the core-side fixtures would miss if helios-engine ever stubs out
//! its own `Session`-like wrapper.

#[test]
fn typestate_compile_fails() {
    let t = trybuild::TestCases::new();
    t.compile_fail("tests/compile_fail/idle_to_streaming.rs");
    t.compile_fail("tests/compile_fail/streaming_to_idle.rs");
    t.compile_fail("tests/compile_fail/awaiting_tool_without_tool_use.rs");
    t.compile_fail("tests/compile_fail/finished_reuse.rs");
    t.compile_fail("tests/compile_fail/cancelled_to_any.rs");
    t.compile_fail("tests/compile_fail/verify_without_act.rs");
    t.compile_fail("tests/compile_fail/reflect_without_verify.rs");
}
