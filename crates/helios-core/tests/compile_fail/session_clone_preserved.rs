//! Positive control: `Session<Streaming>` is `Clone`. The trybuild harness
//! flags this fixture `.pass()` so a regression that makes the session
//! non-Clone shows up as a compile-error in a fixture that used to compile.
use helios_core::id::SessionId;
use helios_core::model::{ModelSpec, Provider};
use helios_core::session::{Session, state};
use std::path::PathBuf;

fn main() {
    let spec = ModelSpec::Single {
        provider: Provider::Mock,
        name: "m".into(),
        version: None,
    };
    let s1: Session<state::Streaming> = Session::new_solo(SessionId::new(), spec, PathBuf::from("/"))
        .begin_planning()
        .begin_stream();
    let s2 = s1.clone();
    assert_eq!(s1.id(), s2.id());
}
