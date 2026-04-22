//! Fixture: `SessionState` is sealed via a crate-private `sealed::Sealed`
//! super-trait. External crates cannot name `sealed::Sealed`, so
//! implementing `SessionState` outside `helios-core` must fail. rustc's
//! exact diagnostic wording can vary (E0277 unsatisfied `Sealed` bound vs.
//! E0119 conflicting blanket impl); the `.stderr` snapshot captures
//! whichever wording rustc currently emits.
use helios_core::session::SessionState;

struct CustomMarker;

// ERROR: `SessionState` cannot be implemented outside `helios-core` (sealed).
impl SessionState for CustomMarker {}

fn main() {}
