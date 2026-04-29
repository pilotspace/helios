//! Fixture: `reflect()` consumes `Session<Verifying>` and returns
//! `Session<Reflecting>`. Chaining a second `.reflect()` on the Reflecting
//! value must fail — the method is not defined on Reflecting.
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
    let _ = Session::new_solo(SessionId::new(), spec, PathBuf::from("/"))
        .begin_planning()
        .begin_stream()
        .await_tools()
        .advance_to_verify()
        .reflect()
        .reflect(); // ERROR: method `reflect` not found on `Session<state::Reflecting>`
}
