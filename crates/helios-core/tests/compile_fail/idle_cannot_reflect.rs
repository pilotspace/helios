//! Fixture: `reflect()` is only defined on `Session<Verifying>`. Calling it
//! on a fresh `Session<Idle>` must fail with "method not found".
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
    // ERROR: method `reflect` not found on `Session<state::Idle>`
    let _ = s.reflect();
}
