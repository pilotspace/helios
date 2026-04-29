//! Fixture: `Session<state::Cancelled>` is terminal — no outgoing methods.
//! Calling `.finish()` on a cancelled session must fail.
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
    let c = Session::new_solo(SessionId::new(), spec, PathBuf::from("/"))
        .begin_planning()
        .begin_stream()
        .cancel();
    // ERROR: method `finish` not found on `Session<state::Cancelled>`
    let _ = c.finish();
}
