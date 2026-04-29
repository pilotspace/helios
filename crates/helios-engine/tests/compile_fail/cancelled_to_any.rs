//! Fixture: `Session<Cancelled>` is terminal — no resume / finish / any other
//! transition is allowed. D-32.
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
        .cancel();
    // ERROR: method `resume` not found on `Session<state::Cancelled>`
    let _ = s.resume();
}
