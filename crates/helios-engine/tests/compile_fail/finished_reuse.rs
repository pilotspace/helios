//! Fixture: `Session<Finished>` is terminal — no outgoing transitions, so
//! `begin_planning` cannot be called on it. D-32.
use helios_core::id::SessionId;
use helios_core::model::{ModelSpec, Provider};
use helios_core::session::Session;
use std::path::PathBuf;

fn main() {
    let spec = ModelSpec::Single {
        provider: Provider::Mock,
        name: "m".into(),
        version: None,
    };
    let s = Session::new_solo(SessionId::new(), spec, PathBuf::from("/"))
        .begin_planning()
        .begin_stream()
        .finish();
    // ERROR: method `begin_planning` not found on `Session<state::Finished>`
    let _ = s.begin_planning();
}
