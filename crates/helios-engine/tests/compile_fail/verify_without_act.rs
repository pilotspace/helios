//! Fixture: `advance_to_verify` is only defined on `Session<AwaitingTool>`.
//! Calling it from `Planning` skips the Act phase and must fail. D-32.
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
    // ERROR: method `advance_to_verify` not found on `Session<state::Planning>`
    let _ = s.advance_to_verify();
}
