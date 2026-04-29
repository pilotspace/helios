//! Fixture: `Session<Streaming>` has no backwards `begin_planning` — Streaming
//! can go to AwaitingTool / Finished / Cancelled / Compacting only. D-32.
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
        .begin_stream();
    // ERROR: method `begin_planning` not found on `Session<state::Streaming>`
    let _ = s.begin_planning();
}
