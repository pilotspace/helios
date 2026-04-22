//! Fixture: the `id_type!` macro produces distinct newtypes per ID. Passing
//! a `TaskId` where `SessionId` is required must fail with "mismatched
//! types" — the whole point of the newtype wrapper.
use helios_core::id::{SessionId, TaskId};

fn take_session(_: SessionId) {}

fn main() {
    // ERROR: mismatched types (expected `SessionId`, found `TaskId`)
    take_session(TaskId::new());
}
