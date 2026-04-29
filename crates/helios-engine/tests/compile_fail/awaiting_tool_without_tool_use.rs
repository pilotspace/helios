//! Fixture: `Session<AwaitingTool>` cannot reflect directly — must go through
//! Verifying first. Locks D-32 "AwaitingTool→Reflecting skip".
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
        .await_tools();
    // ERROR: method `reflect` not found on `Session<state::AwaitingTool>`
    let _ = s.reflect();
}
