//! Fixture: `Session<Idle>` has no `begin_stream` — Idle must go through
//! Planning first. Locks D-32 "illegal Idle→Streaming skip" at engine surface.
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
    let s = Session::new_solo(SessionId::new(), spec, PathBuf::from("/"));
    // ERROR: method `begin_stream` not found on `Session<state::Idle>`
    let _ = s.begin_stream();
}
