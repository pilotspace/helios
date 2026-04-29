//! Fixture (W3): the only legal inbound edge into `Session<Compacting>` is
//! `Session<Streaming>::begin_compact`. Calling `begin_compact` on any other
//! state (here: `Idle`) must fail to compile so the reactive-compaction
//! typestate contract stays airtight.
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
    // ERROR: method `begin_compact` not found on `Session<state::Idle>`
    let _ = s.begin_compact();
}
