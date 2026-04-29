//! Fixture: `reflect` is only defined on `Session<Verifying>`. Calling it
//! from `Planning` skips Act+Verify and must fail. D-32.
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
    let s = Session::new_solo(SessionId::new(), spec, PathBuf::from("/")).begin_planning();
    // ERROR: method `reflect` not found on `Session<state::Planning>`
    let _ = s.reflect();
}
