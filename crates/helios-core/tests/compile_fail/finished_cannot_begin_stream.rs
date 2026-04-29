//! Fixture: `Session<state::Finished>` is terminal — `begin_stream()` is not
//! defined on it and must fail with "method not found".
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
    let s: Session<state::Finished> = Session::new_solo(SessionId::new(), spec, PathBuf::from("/"))
        .begin_planning()
        .begin_stream()
        .finish();
    // ERROR: method `begin_stream` not found on `Session<state::Finished>`
    let _ = s.begin_stream();
}
